import { useCallback, useEffect, useMemo } from 'react';
import { Chip, Paper, Stack, Typography } from '@mui/material';
import { useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import type { RenderRobot } from '../../render/MapRenderer';
import FleetMap from './FleetMap';
import InitialPosePanel, { type RobotRow } from './InitialPosePanel';
import {
  displayPose,
  poseSource,
  robotsSelectors,
  seedPoseCleared,
  seedPoseSet,
} from './fleetSlice';
import { connectFleetSocket, FLEET_WS_URL } from './fleetSocket';
import type { ConnectionStatus, Pose } from './fleetTypes';

const CONN_COLOR: Record<ConnectionStatus, 'success' | 'warning' | 'default'> = {
  connected: 'success',
  connecting: 'warning',
  disconnected: 'default',
};

/**
 * 관제 뷰 (ui_spec §3.2) — Slice 0: Fleet WS 실시간 로봇 위치 + 초기 위치 지정.
 */
export default function FleetView() {
  const { t } = useTranslation('fleet');
  const dispatch = useAppDispatch();
  const robots = useAppSelector(robotsSelectors.selectAll);
  const connectionStatus = useAppSelector((s) => s.fleet.connectionStatus);
  const simTimeMs = useAppSelector((s) => s.fleet.simTimeMs);
  // `/fleet?robot=<id>` — 기준정보 인스턴스 패널 "운영" 딥링크의 착지
  // (TASK-153 ②; #091 등재 당시 죽은 파라미터였다).
  const [searchParams] = useSearchParams();
  const focusRobotId = searchParams.get('robot');

  // WS 구독 — 마운트 시 연결, 언마운트 시 정리.
  useEffect(() => connectFleetSocket(dispatch, FLEET_WS_URL), [dispatch]);

  // 공유 파생 리스트 — 로봇당 displayPose/poseSource 를 1회만 계산(이중 매핑·drift 방지).
  const rows = useMemo<RobotRow[]>(
    () => robots.map((robot) => ({ robotId: robot.robotId, source: poseSource(robot), pose: displayPose(robot) })),
    [robots],
  );

  // 렌더 대상 — 표시 위치가 있는 로봇만 (source !== 'unknown' 이 'live'|'seed' 로 좁혀짐).
  const renderRobots = useMemo<RenderRobot[]>(
    () =>
      rows.flatMap((row) =>
        row.pose && row.source !== 'unknown'
          ? [{ robotId: row.robotId, x: row.pose.x, y: row.pose.y, theta: row.pose.theta, source: row.source }]
          : [],
      ),
    [rows],
  );

  // useCallback — InitialPosePanel 의 memo 된 SeedPoseForm 이 5Hz 리렌더에 딸려 리렌더되지 않도록 핸들러 참조 고정.
  const handleSeed = useCallback((robotId: string, pose: Pose) => dispatch(seedPoseSet({ robotId, pose })), [dispatch]);
  const handleClearSeed = useCallback((robotId: string) => dispatch(seedPoseCleared({ robotId })), [dispatch]);

  return (
    <Stack sx={{ height: '100%', p: 2, boxSizing: 'border-box' }} spacing={1.5}>
      {/* 상태 바 (ui_spec §2.2 StatusBar 축약) */}
      <Stack direction="row" spacing={2} alignItems="center">
        <Typography variant="h6">{t('title')}</Typography>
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
      </Stack>

      {/* 맵 + 사이드 패널 */}
      <Stack direction="row" spacing={1.5} sx={{ flex: 1, minHeight: 0 }}>
        <Paper variant="outlined" sx={{ flex: 1, minWidth: 0, overflow: 'hidden' }}>
          <FleetMap robots={renderRobots} />
        </Paper>
        <Paper variant="outlined" sx={{ width: 320, p: 2, overflow: 'hidden' }}>
          <InitialPosePanel
            rows={rows}
            onSeed={handleSeed}
            onClearSeed={handleClearSeed}
            focusRobotId={focusRobotId}
          />
        </Paper>
      </Stack>
    </Stack>
  );
}
