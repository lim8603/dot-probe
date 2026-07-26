import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Accordion,
  AccordionDetails,
  AccordionSummary,
  Chip,
  MenuItem,
  Paper,
  Select,
  Stack,
  Typography,
} from '@mui/material';
import { ExpandMore as ExpandMoreIcon } from '@mui/icons-material';
import { useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { currentAuthToken } from '../../api/client';
import type { RobotMarker } from '../layout/LayoutCanvas';
import FleetMap from './FleetMap';
import InitialPosePanel, { type RobotRow } from './InitialPosePanel';
import OperationsPanel from './OperationsPanel';
import {
  alarmsAcknowledged,
  displayPose,
  feedFilterChanged,
  filterRoster,
  filterTimeline,
  matchRobot,
  poseSource,
  robotSelected,
  robotsSelectors,
  statusFilterToggled,
  seedPoseCleared,
  seedPoseSet,
  timelineCleared,
  type FeedFilter,
} from './fleetSlice';
import { connectFleetSocket, FLEET_WS_URL } from './fleetSocket';
import { useLiveSolutions } from './useLiveSolutions';
import type { ConnectionStatus, Pose } from './fleetTypes';

const CONN_COLOR: Record<ConnectionStatus, 'success' | 'warning' | 'default'> = {
  connected: 'success',
  connecting: 'warning',
  disconnected: 'default',
};

/**
 * 관제 뷰 (ui_spec §3.2) — 라이브 셀렉터 + 실시간 맵 + 운영 현황 패널.
 *
 * 맵과 패널은 **같은 WS 프레임**을 읽는다: 로봇은 두 곳 모두에서 현재 상태로,
 * 이벤트는 패널에서만 시간축으로. 프레임을 두 번 파싱하거나 상태를 두 벌 두면
 * 맵의 로봇 색과 로스터의 상태 칩이 어긋나는 순간이 생긴다.
 */
export default function FleetView() {
  const { t } = useTranslation('fleet');
  const dispatch = useAppDispatch();
  const robots = useAppSelector(robotsSelectors.selectAll);
  const connectionStatus = useAppSelector((s) => s.fleet.connectionStatus);
  const simTimeMs = useAppSelector((s) => s.fleet.simTimeMs);
  const timeline = useAppSelector((s) => s.fleet.timeline);
  const missions = useAppSelector((s) => s.fleet.missions);
  const unreadAlarms = useAppSelector((s) => s.fleet.unreadAlarms);
  const feedFilter = useAppSelector((s) => s.fleet.feedFilter);
  const statusFilter = useAppSelector((s) => s.fleet.statusFilter);
  const selectedRobotId = useAppSelector((s) => s.fleet.selectedRobotId);

  // `/fleet?robot=<id|serial>` — 기준정보 인스턴스 패널 "운영" 딥링크의 착지
  // (TASK-153 ②). 기준정보는 serial 로 부르고 관제 내부 링크는 runtime id 라
  // 둘 다 받는다(B3).
  const [searchParams] = useSearchParams();
  const focusKey = searchParams.get('robot');

  const { lives } = useLiveSolutions();
  // 운영자가 고른 라이브. 아무것도 고르지 않았거나 고른 라이브가 목록에서
  // 사라지면 첫 항목으로 떨어진다 — 관제는 로그인 후 기본 뷰라(BR-CLI-01)
  // 매번 고르게 만들 자리가 아니다. 파생값이라 effect 로 동기화하지 않는다.
  const [pickedId, setPickedId] = useState<string | null>(null);
  const live = lives.find((l) => l.id === pickedId) ?? lives[0] ?? null;
  const liveId = live?.id ?? '';

  // WS 구독 — **관제할 라이브가 있을 때만** 연결한다.
  //
  // 라이브 셀렉터가 "해당 관제 서버 연결"을 정한다(ui_spec §3.2.0). 그런데 WS
  // 주소는 아직 고정 상수라, 라이브가 없어도 연결이 살아 있으면 화면이 서로
  // 다른 말을 한다 — "가동 중인 라이브가 없습니다" 옆에 "연결됨 · 로봇 2대".
  // 라이브별 관제 서버 주소는 계약에 아직 없으므로(단일 관제 서버 가정),
  // 지금은 최소한 **관제 대상이 없으면 연결하지 않는다**로 모순을 없앤다.
  //
  // 토큰은 값이 아니라 **공급자**로 넘긴다(#112): 소켓은 만료 시 스스로
  // 재발급·재연결하는데, 연결 시점의 토큰을 붙잡아 두면 그 재연결이 이미
  // 폐기된 토큰으로 다시 거절당한다.
  useEffect(() => {
    if (!live) return undefined;
    return connectFleetSocket(dispatch, FLEET_WS_URL, currentAuthToken);
  }, [dispatch, live]);

  // 딥링크 대상은 도착한 프레임에서 해석한다 — 로봇이 아직 안 왔으면 null.
  const focusRobot = useMemo(() => matchRobot(robots, focusKey), [robots, focusKey]);
  useEffect(() => {
    if (focusRobot) dispatch(robotSelected(focusRobot.robotId));
  }, [focusRobot, dispatch]);

  // 공유 파생 리스트 — 로봇당 displayPose/poseSource 를 1회만 계산(이중 매핑·drift 방지).
  const rows = useMemo<RobotRow[]>(
    () => robots.map((robot) => ({ robotId: robot.robotId, source: poseSource(robot), pose: displayPose(robot) })),
    [robots],
  );

  // 맵 마커 — 표시 위치가 있는 로봇만 (source !== 'unknown' 이 'live'|'seed' 로 좁혀짐).
  const markers = useMemo<RobotMarker[]>(
    () =>
      robots.flatMap((robot) => {
        const pose = displayPose(robot);
        const source = poseSource(robot);
        if (!pose || source === 'unknown') return [];
        return [
          {
            robotId: robot.robotId,
            label: robot.serialNumber ?? robot.robotId.slice(0, 8),
            x: pose.x,
            y: pose.y,
            theta: pose.theta,
            source,
            status: robot.status,
          },
        ];
      }),
    [robots],
  );

  // 팝업이 쓰는 전체 상태 — 마커는 표시에 필요한 것만 담으므로 배터리·모드가 없다.
  const selectedRobot = useMemo(
    () => robots.find((r) => r.robotId === selectedRobotId) ?? null,
    [robots, selectedRobotId],
  );

  const visibleEvents = useMemo(
    () => filterTimeline(timeline, feedFilter, statusFilter),
    [timeline, feedFilter, statusFilter],
  );
  const visibleRobots = useMemo(() => filterRoster(robots, statusFilter), [robots, statusFilter]);

  // useCallback — InitialPosePanel 의 memo 된 SeedPoseForm 이 5Hz 리렌더에 딸려 리렌더되지 않도록 핸들러 참조 고정.
  const handleSeed = useCallback((robotId: string, pose: Pose) => dispatch(seedPoseSet({ robotId, pose })), [dispatch]);
  const handleClearSeed = useCallback((robotId: string) => dispatch(seedPoseCleared({ robotId })), [dispatch]);
  const handleSelectRobot = useCallback(
    (robotId: string | null) => dispatch(robotSelected(robotId)),
    [dispatch],
  );
  const handleStatusFilter = useCallback(
    (value: string) => dispatch(statusFilterToggled(value)),
    [dispatch],
  );
  const handleFilter = useCallback(
    (filter: FeedFilter) => dispatch(feedFilterChanged(filter)),
    [dispatch],
  );

  return (
    <Stack sx={{ height: '100%', p: 2, boxSizing: 'border-box' }} spacing={1.5}>
      {/* 라이브 셀렉터 바 (ui_spec §3.2.0) + 연결 상태 */}
      <Stack direction="row" spacing={2} alignItems="center">
        <Typography variant="h6">{t('title')}</Typography>
        <Select
          size="small"
          displayEmpty
          value={liveId}
          onChange={(e) => setPickedId(e.target.value === '' ? null : e.target.value)}
          inputProps={{ 'aria-label': t('live.pick') }}
          sx={{ minWidth: 200 }}
        >
          {lives.length === 0 && (
            <MenuItem value="" disabled>
              {t('live.none')}
            </MenuItem>
          )}
          {lives.map((item) => (
            <MenuItem key={item.id} value={item.id}>
              {item.name}
            </MenuItem>
          ))}
        </Select>
        {/* 연결 상태·로봇 수·sim_time 은 **관제 중일 때만** 뜻이 있다.
            대상이 없는데 "연결됨 · 로봇 2대"가 남아 있으면 화면이 스스로를
            반박한다. */}
        {live && (
          <>
            <Chip
              label={t(`connection.${connectionStatus}`, { ns: 'common' })}
              color={CONN_COLOR[connectionStatus]}
              size="small"
            />
            <Typography variant="body2" color="text.secondary">
              {t('robotCount', { n: robots.length })}
            </Typography>
            <Typography variant="body2" color="text.secondary">
              sim_time: {simTimeMs !== null ? `${(simTimeMs / 1000).toFixed(1)}s` : '—'}
            </Typography>
            <Typography variant="caption" color="text.secondary" sx={{ ml: 'auto' }}>
              {FLEET_WS_URL}
            </Typography>
          </>
        )}
      </Stack>

      {/* 맵 + 운영 현황 패널 */}
      <Stack direction="row" spacing={1.5} sx={{ flex: 1, minHeight: 0 }}>
        <Paper variant="outlined" sx={{ flex: 1, minWidth: 0, overflow: 'hidden' }}>
          <FleetMap
            solutionId={live?.id ?? null}
            mapId={live?.mapId ?? null}
            robots={markers}
            selectedRobotId={selectedRobotId}
            selectedRobot={selectedRobot}
            onSelectRobot={handleSelectRobot}
          />
        </Paper>
        <Paper variant="outlined" sx={{ width: 340, flex: 'none', overflow: 'hidden' }}>
          <OperationsPanel
            filter={feedFilter}
            onFilterChange={handleFilter}
            statusFilter={statusFilter}
            onStatusFilterToggle={handleStatusFilter}
            events={visibleEvents}
            allEvents={timeline}
            robots={visibleRobots}
            allRobots={robots}
            missions={missions}
            unreadAlarms={unreadAlarms}
            selectedRobotId={selectedRobotId}
            onSelectRobot={handleSelectRobot}
            onAcknowledge={() => dispatch(alarmsAcknowledged())}
            onClear={() => dispatch(timelineCleared())}
          />
        </Paper>
      </Stack>

      {/* 초기 위치 지정 — 측위 미수렴 로봇에만 쓰는 보조 작업이라 접어 둔다.
          로스터가 상시 목록을 맡은 뒤로는 이 패널이 기본 화면을 차지할 이유가
          없다(같은 로봇 목록이 두 벌로 보인다). */}
      <Accordion disableGutters variant="outlined" sx={{ flexShrink: 0 }}>
        <AccordionSummary expandIcon={<ExpandMoreIcon />}>
          <Typography variant="subtitle2">{t('seed.title')}</Typography>
        </AccordionSummary>
        <AccordionDetails>
          <InitialPosePanel
            rows={rows}
            onSeed={handleSeed}
            onClearSeed={handleClearSeed}
            focusRobotId={focusRobot?.robotId ?? null}
          />
        </AccordionDetails>
      </Accordion>
    </Stack>
  );
}
