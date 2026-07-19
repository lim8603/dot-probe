import { memo, useState } from 'react';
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
import { useTranslation } from 'react-i18next';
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
  /**
   * `/fleet?robot=` 딥링크 대상 (TASK-153 ② — 기준정보 "운영" 링크의 착지).
   * 일치하는 행을 강조하고, 아직 목록에 없으면 시드 폼에 프리필한다.
   */
  focusRobotId?: string | null;
}

const SOURCE_COLOR: Record<PoseSource, 'success' | 'warning' | 'default'> = {
  live: 'success',
  seed: 'warning',
  unknown: 'default',
};

function parseNumber(value: string): number | null {
  if (value.trim() === '') return null;
  const n = Number(value);
  return Number.isFinite(n) ? n : null;
}

interface SeedPoseFormProps {
  onSeed: (robotId: string, pose: Pose) => void;
  /** 마운트 시 로봇 ID 프리필(딥링크 착지용). 이후 입력은 자유. */
  initialRobotId?: string;
}

/**
 * 시드 입력 폼.
 *
 * `memo` 로 감싸고 5Hz 로 바뀌는 rows prop 을 받지 않아, 실시간 로봇 갱신에 의한
 * 부모 리렌더와 분리된다. (리렌더 스톰이 한글 IME 조합 입력을 유실시키는 문제 방지 —
 * onSeed 는 부모에서 useCallback 으로 안정화되어야 memo 가 유효하다.)
 */
const SeedPoseForm = memo(function SeedPoseForm({ onSeed, initialRobotId }: SeedPoseFormProps) {
  const { t } = useTranslation('fleet');
  const [robotId, setRobotId] = useState(initialRobotId ?? '');
  const [x, setX] = useState('0');
  const [y, setY] = useState('0');
  const [theta, setTheta] = useState('0');

  const px = parseNumber(x);
  const py = parseNumber(y);
  const pt = parseNumber(theta);
  const canSubmit = robotId.trim() !== '' && px !== null && py !== null && pt !== null;

  const submit = () => {
    if (px === null || py === null || pt === null || robotId.trim() === '') return;
    onSeed(robotId.trim(), { x: px, y: py, theta: pt });
  };

  return (
    <Stack spacing={1.5}>
      <TextField
        label={t('seed.robotId')}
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
        {t('seed.submit')}
      </Button>
    </Stack>
  );
});

/**
 * 초기 위치 지정 패널 (관제 뷰 사이드 패널).
 *
 * 로봇 위치를 알 수 없을 때(측위 미수렴) 운영자가 수동으로 pose 시드를 지정한다.
 * 실측(WS)이 오면 표시가 자동으로 실측으로 전환되므로, 시드는 임시 추정치다.
 */
export default function InitialPosePanel({
  rows,
  onSeed,
  onClearSeed,
  focusRobotId,
}: InitialPosePanelProps) {
  const { t } = useTranslation('fleet');
  // 딥링크 대상이 아직 로봇 목록에 없으면(런타임 미접속) 시드 폼에 프리필해
  // "이 로봇의 초기 위치를 지정하러 왔다"는 여정이 끊기지 않게 한다.
  const focusInList = Boolean(focusRobotId && rows.some((row) => row.robotId === focusRobotId));
  return (
    <Stack spacing={2} sx={{ height: '100%', overflow: 'auto' }}>
      <Box>
        <Typography variant="h6" gutterBottom>
          {t('seed.title')}
        </Typography>
        <Typography variant="caption" color="text.secondary">
          {t('seed.description')}
        </Typography>
      </Box>

      {/* key = 딥링크 대상이 바뀌면(쿼리만 변한 재진입 포함) 폼을 재마운트해
          구 로봇 ID 프리필이 잔류하지 않게 한다(#101 Sage). */}
      <SeedPoseForm
        key={focusRobotId ?? 'no-focus'}
        onSeed={onSeed}
        initialRobotId={!focusInList && focusRobotId ? focusRobotId : undefined}
      />

      <Divider />

      <Box>
        <Typography variant="subtitle2" gutterBottom>
          {t('robots.header', { n: rows.length })}
        </Typography>
        <List dense disablePadding>
          {rows.map((row) => (
            <ListItem
              key={row.robotId}
              disableGutters
              sx={
                row.robotId === focusRobotId
                  ? { bgcolor: 'action.selected', borderRadius: 1, px: 0.5 }
                  : undefined
              }
              secondaryAction={
                row.source === 'seed' ? (
                  <Button size="small" onClick={() => onClearSeed(row.robotId)}>
                    {t('seed.clear')}
                  </Button>
                ) : undefined
              }
            >
              <Chip
                label={t(`source.${row.source}`)}
                color={SOURCE_COLOR[row.source]}
                size="small"
                sx={{ mr: 1 }}
              />
              <ListItemText
                primary={row.robotId.slice(0, 8)}
                secondary={
                  row.pose
                    ? `x=${row.pose.x.toFixed(2)}  y=${row.pose.y.toFixed(2)}  θ=${row.pose.theta.toFixed(2)}`
                    : t('robots.unknownPose')
                }
                slotProps={{ primary: { variant: 'body2' }, secondary: { variant: 'caption' } }}
              />
            </ListItem>
          ))}
          {rows.length === 0 && (
            <Typography variant="caption" color="text.secondary">
              {t('robots.empty')}
            </Typography>
          )}
        </List>
      </Box>
    </Stack>
  );
}
