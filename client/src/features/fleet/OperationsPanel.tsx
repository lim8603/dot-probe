import { useMemo } from 'react';
import {
  Badge,
  Box,
  Button,
  Chip,
  IconButton,
  LinearProgress,
  Stack,
  Tooltip,
  Typography,
} from '@mui/material';
import {
  Add as AddIcon,
  DeleteSweep as ClearIcon,
  DoneAll as MarkReadIcon,
} from '@mui/icons-material';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import type { FeedFilter } from './fleetSlice';
import type { FleetEvent, MissionLive, Robot, RobotStatus } from './fleetTypes';

/** 칩 순서 — ui_spec §3.2.2 (전체 · 오더 · 미션 · 로봇 · 알람). */
const FILTERS: FeedFilter[] = ['all', 'order', 'mission', 'robot', 'alarm'];

const STATUS_COLOR: Record<RobotStatus, 'success' | 'primary' | 'warning' | 'error' | 'default'> = {
  Ready: 'success',
  Working: 'primary',
  Charging: 'warning',
  Fault: 'error',
  Offline: 'default',
};

export interface OperationsPanelProps {
  filter: FeedFilter;
  onFilterChange: (filter: FeedFilter) => void;
  /** 선택된 칩이 통과시킨 이벤트(최신순). */
  events: FleetEvent[];
  /** 전체 타임라인 — 통계 행이 레인별 건수를 셀 때 쓴다. */
  allEvents: FleetEvent[];
  robots: Robot[];
  missions: MissionLive[];
  unreadAlarms: number;
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
  onAcknowledge: () => void;
  onClear: () => void;
}

/** 통계 행 한 칸. */
interface Stat {
  key: string;
  label: string;
  value: number;
}

/**
 * 운영 현황 통합 패널 (ui_spec §3.2.2, 시안 `AppShell` 운영현황).
 *
 * 로봇 필터만 **로스터**(현재 상태 목록)로 전환되고 나머지는 타임라인이다 —
 * "로봇은 이벤트가 아니라 상태"라서, 로봇을 시간축에 늘어놓으면 같은 로봇이
 * 수십 줄로 번지고 정작 지금 어떤지는 읽을 수 없다.
 *
 * 통계 행은 선택한 칩에 따라 재구성된다(같은 자리, 다른 의미). 전체에서는
 * 규모(로봇·미션·알람·이벤트), 로봇에서는 상태 분포를 센다.
 */
export default function OperationsPanel({
  filter,
  onFilterChange,
  events,
  allEvents,
  robots,
  missions,
  unreadAlarms,
  selectedRobotId,
  onSelectRobot,
  onAcknowledge,
  onClear,
}: OperationsPanelProps) {
  const { t } = useTranslation('fleet');
  const isRoster = filter === 'robot';

  const stats = useMemo<Stat[]>(() => {
    const countLane = (category: FleetEvent['category']) =>
      allEvents.filter((e) => e.category === category).length;
    const countStatus = (status: RobotStatus) => robots.filter((r) => r.status === status).length;

    switch (filter) {
      case 'robot':
        return [
          { key: 'ready', label: t('stats.ready'), value: countStatus('Ready') },
          { key: 'working', label: t('stats.working'), value: countStatus('Working') },
          { key: 'charging', label: t('stats.charging'), value: countStatus('Charging') },
          { key: 'fault', label: t('stats.fault'), value: countStatus('Fault') },
          { key: 'offline', label: t('stats.offline'), value: countStatus('Offline') },
        ];
      case 'alarm':
        return [
          { key: 'unread', label: t('stats.unread'), value: unreadAlarms },
          { key: 'alarms', label: t('stats.alarms'), value: countLane('Alarm') },
        ];
      case 'mission':
        return [{ key: 'missions', label: t('stats.missions'), value: missions.length }];
      case 'order':
        return [{ key: 'orders', label: t('stats.orders'), value: countLane('Order') }];
      default:
        return [
          { key: 'robots', label: t('stats.robots'), value: robots.length },
          { key: 'missions', label: t('stats.missions'), value: missions.length },
          { key: 'alarms', label: t('stats.alarms'), value: countLane('Alarm') },
          { key: 'events', label: t('stats.events'), value: allEvents.length },
        ];
    }
  }, [filter, allEvents, robots, missions, unreadAlarms, t]);

  return (
    // 이름 붙은 region — 관제 화면에는 로봇 목록이 여기 말고 초기 위치 패널에도
    // 있어, 이름 없이는 "어느 목록의 빈 상태인가"를 가릴 수 없다.
    <Stack
      component="section"
      aria-label={t('ops.title')}
      sx={{ height: '100%', minHeight: 0 }}
      spacing={1.25}
    >
      {/* 헤드 */}
      <Stack direction="row" alignItems="center" justifyContent="space-between">
        <Typography variant="subtitle1" sx={{ fontWeight: 700 }}>
          {t('ops.title')}
        </Typography>
        <Stack direction="row" alignItems="center" spacing={0.75}>
          <Box
            sx={{
              width: 8,
              height: 8,
              borderRadius: '50%',
              bgcolor: 'success.main',
            }}
          />
          <Typography variant="caption" color="text.secondary">
            {t('ops.live')}
          </Typography>
        </Stack>
      </Stack>

      {/* 필터 칩 */}
      <Stack direction="row" spacing={0.75} sx={{ flexWrap: 'wrap', rowGap: 0.75 }}>
        {FILTERS.map((key) => {
          const chip = (
            <Chip
              key={key}
              size="small"
              label={t(`filter.${key}`)}
              color={filter === key ? 'primary' : 'default'}
              variant={filter === key ? 'filled' : 'outlined'}
              onClick={() => onFilterChange(key)}
            />
          );
          // 미읽음 배지는 알람 칩에만 — 다른 칩에 붙으면 무엇이 몇 건인지 흐려진다.
          return key === 'alarm' && unreadAlarms > 0 ? (
            <Badge key={key} badgeContent={unreadAlarms} color="error" overlap="circular">
              {chip}
            </Badge>
          ) : (
            chip
          );
        })}
      </Stack>

      {/* 통계 행 */}
      <Stack direction="row" spacing={1} sx={{ flexWrap: 'wrap', rowGap: 1 }}>
        {stats.map((stat) => (
          <Box
            key={stat.key}
            sx={{
              flex: '1 1 60px',
              minWidth: 60,
              px: 1,
              py: 0.75,
              borderRadius: 1.5,
              bgcolor: 'action.hover',
              textAlign: 'center',
            }}
          >
            <Typography variant="subtitle2" sx={{ fontWeight: 700, lineHeight: 1.2 }}>
              {stat.value}
            </Typography>
            <Typography variant="caption" color="text.secondary">
              {stat.label}
            </Typography>
          </Box>
        ))}
      </Stack>

      {/* 피드 — 로봇이면 로스터, 아니면 타임라인 */}
      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto' }}>
        {isRoster ? (
          <RobotRoster
            robots={robots}
            selectedRobotId={selectedRobotId}
            onSelectRobot={onSelectRobot}
          />
        ) : (
          <Timeline events={events} />
        )}
      </Box>

      {/* 컨트롤 바 — 컨텍스트 주 액션 + 정리 */}
      <Stack direction="row" spacing={1}>
        <Button
          fullWidth
          size="small"
          variant="contained"
          startIcon={<AddIcon />}
          disabled
          // 오더/미션 생성 다이얼로그는 이 슬라이스에서 컷했다(#109). 버튼을
          // 숨기지 않고 비활성으로 두는 편이 "여기가 작업 명령의 홈"이라는
          // 배치 결정(#084 §7.1)을 화면에 유지한다.
        >
          {filter === 'order' ? t('control.addOrder') : t('control.addMission')}
        </Button>
        <Tooltip title={t('control.markAllRead')}>
          <span>
            <IconButton size="small" onClick={onAcknowledge} disabled={unreadAlarms === 0}>
              <MarkReadIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Tooltip title={t('control.clear')}>
          <span>
            <IconButton size="small" onClick={onClear} disabled={allEvents.length === 0}>
              <ClearIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
      </Stack>
    </Stack>
  );
}

function Timeline({ events }: { events: FleetEvent[] }) {
  const { t } = useTranslation('fleet');
  if (events.length === 0) {
    return (
      <EmptyState
        variant="dense"
        title={t('empty.timelineTitle')}
        description={t('empty.timelineDescription')}
      />
    );
  }
  return (
    <Stack divider={<Box sx={{ borderBottom: '1px solid', borderColor: 'divider' }} />}>
      {events.map((event, index) => (
        <Stack
          // 같은 틱·같은 종류의 이벤트가 둘일 수 있어 인덱스를 섞는다(서버는
          // 이벤트 id 를 프레임에 싣지 않는다 — 타임라인은 표시 전용이다).
          key={`${event.sim_time_ms}-${event.kind}-${index}`}
          direction="row"
          spacing={1}
          sx={{ py: 0.85, px: 0.5, alignItems: 'flex-start' }}
        >
          <Box
            sx={{
              mt: 0.6,
              width: 8,
              height: 8,
              borderRadius: '50%',
              flexShrink: 0,
              bgcolor: event.category === 'Alarm' ? 'error.main' : 'primary.main',
            }}
          />
          <Box sx={{ minWidth: 0, flex: 1 }}>
            <Stack direction="row" justifyContent="space-between" spacing={1}>
              <Typography variant="body2" sx={{ fontWeight: 600 }} noWrap>
                {t(`event.${event.kind}`, { defaultValue: event.kind })}
              </Typography>
              <Typography variant="caption" color="text.secondary" sx={{ flexShrink: 0 }}>
                {(event.sim_time_ms / 1000).toFixed(1)}s
              </Typography>
            </Stack>
            {(event.detail || event.robot_id) && (
              <Typography variant="caption" color="text.secondary" noWrap display="block">
                {[event.robot_id, event.detail].filter(Boolean).join(' · ')}
              </Typography>
            )}
          </Box>
        </Stack>
      ))}
    </Stack>
  );
}

function RobotRoster({
  robots,
  selectedRobotId,
  onSelectRobot,
}: {
  robots: Robot[];
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
}) {
  const { t } = useTranslation('fleet');
  if (robots.length === 0) {
    return (
      <EmptyState
        variant="dense"
        title={t('empty.rosterTitle')}
        description={t('empty.rosterDescription')}
      />
    );
  }
  return (
    <Stack
      role="listbox"
      aria-label={t('filter.robot')}
      divider={<Box sx={{ borderBottom: '1px solid', borderColor: 'divider' }} />}
    >
      {robots.map((robot) => {
        const selected = robot.robotId === selectedRobotId;
        const battery = robot.battery === null ? null : Math.round(robot.battery * 100);
        return (
          <Stack
            key={robot.robotId}
            // 로스터는 "지금 어떤 로봇을 보고 있는가"를 고르는 목록이다 —
            // role/aria-selected 를 달아 두면 선택 상태가 스타일이 아니라
            // 접근성 트리에 남고, 딥링크 해석(B3)을 E2E 가 확인할 수 있다.
            role="option"
            aria-selected={selected}
            direction="row"
            spacing={1}
            alignItems="center"
            onClick={() => onSelectRobot(selected ? null : robot.robotId)}
            sx={{
              py: 0.85,
              px: 0.5,
              cursor: 'pointer',
              borderRadius: 1,
              bgcolor: selected ? 'action.selected' : undefined,
              '&:hover': { bgcolor: 'action.hover' },
            }}
          >
            <Box sx={{ minWidth: 0, flex: 1 }}>
              <Typography variant="body2" sx={{ fontWeight: 600 }} noWrap>
                {robot.serialNumber ?? robot.robotId.slice(0, 8)}
              </Typography>
              {battery !== null && (
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75, mt: 0.4 }}>
                  <LinearProgress
                    variant="determinate"
                    value={battery}
                    color={battery < 20 ? 'warning' : 'primary'}
                    sx={{ flex: 1, height: 4, borderRadius: 2 }}
                    aria-label={t('battery')}
                  />
                  <Typography variant="caption" color="text.secondary">
                    {battery}%
                  </Typography>
                </Box>
              )}
            </Box>
            <Chip
              size="small"
              label={robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
              color={robot.status ? STATUS_COLOR[robot.status] : 'default'}
              variant={robot.status === 'Offline' || !robot.status ? 'outlined' : 'filled'}
            />
          </Stack>
        );
      })}
    </Stack>
  );
}
