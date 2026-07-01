import { useEffect, useMemo } from 'react';
import { Chip, Paper, Stack, Typography } from '@mui/material';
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

const CONN_META: Record<ConnectionStatus, { label: string; color: 'success' | 'warning' | 'default' }> = {
  connected: { label: '연결됨', color: 'success' },
  connecting: { label: '연결 중', color: 'warning' },
  disconnected: { label: '끊김', color: 'default' },
};

/**
 * 관제 뷰 (ui_spec §3.2) — Slice 0: Fleet WS 실시간 로봇 위치 + 초기 위치 지정.
 */
export default function FleetView() {
  const dispatch = useAppDispatch();
  const robots = useAppSelector(robotsSelectors.selectAll);
  const connectionStatus = useAppSelector((s) => s.fleet.connectionStatus);
  const simTimeMs = useAppSelector((s) => s.fleet.simTimeMs);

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

  const conn = CONN_META[connectionStatus];
  const handleSeed = (robotId: string, pose: Pose) => dispatch(seedPoseSet({ robotId, pose }));
  const handleClearSeed = (robotId: string) => dispatch(seedPoseCleared({ robotId }));

  return (
    <Stack sx={{ height: '100vh', p: 2, boxSizing: 'border-box' }} spacing={1.5}>
      {/* 상태 바 (ui_spec §2.2 StatusBar 축약) */}
      <Stack direction="row" spacing={2} alignItems="center">
        <Typography variant="h6">관제 뷰</Typography>
        <Chip label={conn.label} color={conn.color} size="small" />
        <Typography variant="body2" color="text.secondary">
          로봇 {robots.length}대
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
          <InitialPosePanel rows={rows} onSeed={handleSeed} onClearSeed={handleClearSeed} />
        </Paper>
      </Stack>
    </Stack>
  );
}
