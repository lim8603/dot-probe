import { useState } from 'react';
import {
  Box,
  Button,
  Chip,
  Divider,
  List,
  ListItem,
  ListItemText,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import type { Pose, PoseSource } from './fleetTypes';

/** 패널에 표시할 로봇 1행 — 표시 위치와 그 출처. */
export interface RobotRow {
  robotId: string;
  source: PoseSource;
  pose: Pose | null;
}

interface InitialPosePanelProps {
  rows: RobotRow[];
  onSeed: (robotId: string, pose: Pose) => void;
  onClearSeed: (robotId: string) => void;
}

const SOURCE_META: Record<PoseSource, { label: string; color: 'success' | 'warning' | 'default' }> = {
  live: { label: '실측', color: 'success' },
  seed: { label: '시드', color: 'warning' },
  unknown: { label: '미상', color: 'default' },
};

function parseNumber(value: string): number | null {
  if (value.trim() === '') return null;
  const n = Number(value);
  return Number.isFinite(n) ? n : null;
}

/**
 * 초기 위치 지정 패널 (관제 뷰 사이드 패널).
 *
 * 로봇 위치를 알 수 없을 때(측위 미수렴) 운영자가 수동으로 pose 시드를 지정한다.
 * 실측(WS)이 오면 표시가 자동으로 실측으로 전환되므로, 시드는 임시 추정치다.
 */
export default function InitialPosePanel({ rows, onSeed, onClearSeed }: InitialPosePanelProps) {
  const [robotId, setRobotId] = useState('');
  const [x, setX] = useState('0');
  const [y, setY] = useState('0');
  const [theta, setTheta] = useState('0');

  const px = parseNumber(x);
  const py = parseNumber(y);
  const pt = parseNumber(theta);
  const canSubmit = robotId.trim() !== '' && px !== null && py !== null && pt !== null;

  const submit = () => {
    if (!canSubmit) return;
    onSeed(robotId.trim(), { x: px, y: py, theta: pt });
  };

  return (
    <Stack spacing={2} sx={{ height: '100%', overflow: 'auto' }}>
      <Box>
        <Typography variant="h6" gutterBottom>
          초기 위치 지정
        </Typography>
        <Typography variant="caption" color="text.secondary">
          위치 미상 로봇에 임시 pose 를 지정합니다. 실측이 도착하면 자동으로 실측이 우선됩니다.
        </Typography>
      </Box>

      <Stack spacing={1.5}>
        <TextField
          label="로봇 ID"
          size="small"
          value={robotId}
          onChange={(e) => setRobotId(e.target.value)}
          fullWidth
        />
        <Stack direction="row" spacing={1}>
          <TextField label="x (m)" size="small" value={x} onChange={(e) => setX(e.target.value)} />
          <TextField label="y (m)" size="small" value={y} onChange={(e) => setY(e.target.value)} />
          <TextField
            label="θ (rad)"
            size="small"
            value={theta}
            onChange={(e) => setTheta(e.target.value)}
          />
        </Stack>
        <Button variant="contained" onClick={submit} disabled={!canSubmit}>
          초기 위치 지정
        </Button>
      </Stack>

      <Divider />

      <Box>
        <Typography variant="subtitle2" gutterBottom>
          로봇 ({rows.length})
        </Typography>
        <List dense disablePadding>
          {rows.map((row) => {
            const meta = SOURCE_META[row.source];
            return (
              <ListItem
                key={row.robotId}
                disableGutters
                secondaryAction={
                  row.source === 'seed' ? (
                    <Button size="small" onClick={() => onClearSeed(row.robotId)}>
                      시드 지우기
                    </Button>
                  ) : undefined
                }
              >
                <Chip label={meta.label} color={meta.color} size="small" sx={{ mr: 1 }} />
                <ListItemText
                  primary={row.robotId.slice(0, 8)}
                  secondary={
                    row.pose
                      ? `x=${row.pose.x.toFixed(2)}  y=${row.pose.y.toFixed(2)}  θ=${row.pose.theta.toFixed(2)}`
                      : '위치 미상'
                  }
                  slotProps={{ primary: { variant: 'body2' }, secondary: { variant: 'caption' } }}
                />
              </ListItem>
            );
          })}
          {rows.length === 0 && (
            <Typography variant="caption" color="text.secondary">
              수신된 로봇이 없습니다.
            </Typography>
          )}
        </List>
      </Box>
    </Stack>
  );
}
