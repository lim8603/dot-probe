import { useCallback, useMemo, useState, type ReactNode } from 'react';
import {
  Badge,
  Box,
  Button,
  Chip,
  IconButton,
  Menu,
  MenuItem,
  Stack,
  Tooltip,
  Typography,
} from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import {
  Add as AddIcon,
  AltRoute as MissionIcon,
  Cancel as CriticalIcon,
  ChevronLeft as ExpandIcon,
  ChevronRight as CollapseIcon,
  DoneAll as MarkReadIcon,
  History as HistoryIcon,
  Info as InfoIcon,
  ListAlt as OrderIcon,
  MoreHoriz as MoreIcon,
  SmartToy as RobotIcon,
  Warning as WarningIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import { fs } from '../../theme/tokens';
import { localClock } from './fleetRewind';
import { downloadCsv, toCsv } from './fleetExport';
import {
  alarmGradeRank,
  missionIsActive,
  orderIsAssigned,
  orderIsOpen,
  robotLabel,
  severityOf,
  type FeedFilter,
  type Severity,
} from './fleetSlice';
import type { OpsSeverityCounts } from './fleetOpsHistory';
import type { AlarmLive, FleetEvent, MissionLive, OrderLive, Robot, RobotStatus } from './fleetTypes';
import { STATUS_TONE, alarmGradeMark, modeIsTrustworthy, modeMark, type ModeMark } from './robotStatus';

/** 칩 순서 — ui_spec §3.2.2 (전체 · 주문 · 임무 · 로봇 · 알람). */
const FILTERS: FeedFilter[] = ['all', 'order', 'mission', 'robot', 'alarm'];

/**
 * 컨트롤 바 주 액션은 **칩마다 다르다**(시안 `CONTROL_LABEL`).
 * 전체를 보는 중에 "임무 추가"가 떠 있으면 지금 목록과 액션이 어긋난다.
 */
// `as const` — i18n 키 타입이 리터럴로 좁혀져야 `t()` 가 받는다.
const PRIMARY_ACTION = {
  all: { key: 'control.addItem', icon: 'add' },
  order: { key: 'control.addOrder', icon: 'add' },
  mission: { key: 'control.addMission', icon: 'add' },
  robot: { key: 'control.registerRobot', icon: 'add' },
  alarm: { key: 'control.markAllRead', icon: 'check' },
} as const satisfies Record<FeedFilter, { key: string; icon: 'add' | 'check' }>;

/**
 * 더 보기(⋯) 메뉴에 담을 수 있는 것 — **실행 경로가 있는 것만**이다.
 *
 * 시안은 탭마다 3개를 채웠지만 관제에서 fleet 으로 가는 길은 `/ws`·`/rewind`
 * **읽기 둘뿐**이고 명령은 전부 gRPC 라 브라우저가 닿지 못한다(#122 실사).
 * 주문 일괄 배정·우선순위 재정렬·로봇 일괄 정지·충전 도크 복귀는 계약 자체가
 * 없고, 임무 일괄 취소는 gRPC 에만 있다. 누르면 아무 일도 안 나는 항목은
 * 메뉴를 장식으로 만들기 때문에 담지 않는다.
 */
const MENU_LABEL = {
  markAllRead: 'control.markAllRead',
  exportVisible: 'control.exportVisible',
  clearFeed: 'control.clearFeed',
} as const;

type MenuKey = keyof typeof MENU_LABEL;

/** 통계 행 한 칸 — 숫자이자 필터다(시안: "통계 행 = 필터"). */
interface Stat {
  key: string;
  label: string;
  value: number;
  /** `chip` = 그 레인으로 이동 / `status` = 2차 필터 토글 / null = 표시만. */
  action: { kind: 'chip'; to: FeedFilter } | { kind: 'status'; value: string } | null;
  tone?: 'default' | 'primary' | 'success' | 'warning' | 'error' | 'muted';
}

export interface OperationsPanelProps {
  filter: FeedFilter;
  onFilterChange: (filter: FeedFilter) => void;
  /** 통계 칸으로 좁힌 2차 필터(로봇=상태, 알람=심각도, 임무=진행). */
  statusFilter: string | null;
  onStatusFilterToggle: (value: string) => void;
  /** 선택된 칩 + 2차 필터가 통과시킨 이벤트(최신순). */
  events: FleetEvent[];
  /** 전체 타임라인 — 통계 행이 레인별 건수를 셀 때 쓴다. */
  allEvents: FleetEvent[];
  /** 2차 필터가 통과시킨 로봇. */
  robots: Robot[];
  /** 전체 로봇 — 통계 행의 상태 분포용. */
  allRobots: Robot[];
  missions: MissionLive[];
  /** 주문 (TASK-066 ①) — 주문 탭 stats 의 원천. */
  orders: OrderLive[];
  /**
   * 상시 활성 알람 (B20 · ADR-054) — 알람 탭 「활성」 필터의 원천. 심각/경고/정보
   * 셋은 일시적 타임라인 이벤트를 심각도로 거르지만, 「활성」은 이 상시 집합
   * (해소될 때까지 서 있는 로봇 fault)을 그대로 든다 — "지금 무엇이 켜져 있나".
   */
  activeAlarms: AlarmLive[];
  /**
   * 오늘(달력일) 심각/경고/정보 카운트 — 서버 `/timeline/summary` 원천
   * (ADR-056 S2). 있으면 칩이 이걸 쓴다(세션 내내 누적 안 함·자정 리셋).
   * `null` = 못 받음/인덱싱 미구성/되감기 중 → `allEvents`(200-cap) 파생으로
   * 폴백. `active`(상시 집합)는 이 값과 무관하게 늘 라이브다.
   */
  severityCounts?: OpsSeverityCounts | null;
  /**
   * 오늘 목록 「더 보기」 (ADR-056 S2b) — 서버에서 더 오래된 오늘 이벤트를 당긴다.
   * `undefined`(되감기 등)면 버튼을 숨긴다. `moreAvailable` 이 false 면 다 당긴 것.
   */
  onLoadMore?: () => void;
  moreAvailable?: boolean;
  moreLoading?: boolean;
  /** 표시 시점(sim ms) — 활성 알람의 경과 시간 계산(라이브=최신, 되감기=재생 시각). */
  nowMs: number | null;
  unreadAlarms: number;
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
  onAcknowledge: () => void;
  onClear: () => void;
  /**
   * [+ 주문 추가] — 전체·주문 탭의 주 액션이 SW 업데이트 주문 다이얼로그를 연다
   * (이월 B11, TASK-064 ④-d). 없으면 그 버튼은 비활성으로 남는다.
   */
  onAddOrder?: () => void;
  /** 접힘 상태 — 맵에 자리를 내주는 표준 관용구(#122 Master 지시, 미니맵 A6 와 같은 방식). */
  collapsed: boolean;
  onToggleCollapse: () => void;
  /**
   * 되감기 재생 시각(`h:mm:ss`) — null 이면 라이브. 패널의 모든 값이 이 시점
   * 것임을 헤더에서 말한다 (B11 슬라이스 2, 시안 §과거 표시).
   */
  rewindAt?: string | null;
  /** 재생 시점 이후에 이미 기록된 이벤트 수 — hidden-ahead 배너의 숫자. */
  hiddenAhead?: number;
  /** sim 시각 → 벽시계(epoch ms). 타임라인의 "언제"를 로컬시간으로 (#119). */
  toWall?: (simMs: number) => number | null;
}

/**
 * 운영 현황 통합 패널 (ui_spec §3.2.2, 시안 `AppShell` 운영현황).
 *
 * 로봇 필터만 **로스터**(현재 상태 목록)로 전환되고 나머지는 타임라인이다 —
 * "로봇은 이벤트가 아니라 상태"라서, 로봇을 시간축에 늘어놓으면 같은 로봇이
 * 수십 줄로 번지고 정작 지금 어떤지는 읽을 수 없다.
 *
 * 칩 하나를 고르면 **세 곳이 함께 바뀐다**: 피드의 내용, 통계 행의 구성, 그리고
 * 컨트롤 바의 주 액션. 셋 중 하나라도 고정이면 화면이 서로 다른 말을 한다.
 */
export default function OperationsPanel({
  filter,
  onFilterChange,
  statusFilter,
  onStatusFilterToggle,
  events,
  allEvents,
  robots,
  allRobots,
  missions,
  orders,
  activeAlarms,
  severityCounts = null,
  onLoadMore,
  moreAvailable = false,
  moreLoading = false,
  nowMs,
  unreadAlarms,
  selectedRobotId,
  onSelectRobot,
  onAcknowledge,
  onClear,
  onAddOrder,
  collapsed,
  onToggleCollapse,
  rewindAt = null,
  hiddenAhead = 0,
  toWall,
}: OperationsPanelProps) {
  const { t } = useTranslation('fleet');

  const isRoster = filter === 'robot';

  // 타임라인 한 줄 메시지의 재료 (#119) — "누가"는 로스터의 serial 로 푼다.
  const robotName = useMemo(() => {
    const names = new Map(allRobots.map((r) => [r.robotId, r.serialNumber]));
    return (robotId: string) => names.get(robotId) ?? null;
  }, [allRobots]);
  const timeOf = useCallback(
    (simMs: number) => {
      const wall = toWall?.(simMs) ?? null;
      return wall !== null ? localClock(wall) : `${(simMs / 1000).toFixed(1)}s`;
    },
    [toWall],
  );

  const stats = useMemo<Stat[]>(() => {
    const lane = (category: FleetEvent['category']) =>
      allEvents.filter((e) => e.category === category).length;
    const byStatus = (status: RobotStatus) => allRobots.filter((r) => r.status === status).length;

    switch (filter) {
      case 'robot':
        return [
          { key: 'Ready', label: t('stats.ready'), value: byStatus('Ready'), action: { kind: 'status', value: 'Ready' } },
          { key: 'Working', label: t('stats.working'), value: byStatus('Working'), action: { kind: 'status', value: 'Working' }, tone: 'primary' },
          { key: 'Charging', label: t('stats.charging'), value: byStatus('Charging'), action: { kind: 'status', value: 'Charging' }, tone: 'warning' },
          { key: 'Fault', label: t('stats.fault'), value: byStatus('Fault'), action: { kind: 'status', value: 'Fault' }, tone: 'error' },
          { key: 'Offline', label: t('stats.offline'), value: byStatus('Offline'), action: { kind: 'status', value: 'Offline' }, tone: 'muted' },
        ];
      case 'alarm': {
        // 심각/경고/정보 셋은 일시적 타임라인 알람 이벤트를 심각도로 센다.
        // 「활성」은 다른 축이다 — 상시 활성 집합(해소까지 서 있는 로봇 fault)의
        // 건수이고, 톤은 그중 최고 등급을 따른다(적 > 황 > 없음).
        const activeTone: Stat['tone'] = activeAlarms.some((a) => alarmGradeMark(a.grade)?.tone === 'error')
          ? 'error'
          : activeAlarms.some((a) => alarmGradeMark(a.grade)?.tone === 'warning')
            ? 'warning'
            : 'muted';
        // 심각/경고/정보는 **오늘(달력일) 알람 이벤트**를 심각도로 센다. 원천은
        // 서버 `/timeline/summary`(ADR-056 S2) — 창이 시간이라 세션 내내 누적하지
        // 않고 자정에 리셋된다. 서버 카운트가 없으면(못 받음·인덱싱 미구성·되감기)
        // `allEvents`(200-cap 최근 버퍼)에서 파생한다. **목록의 서버 페이징(더 보기)
        // 은 S2b** — 그때까지 클릭 목록은 최근 버퍼를 심각도로 거른다. 활성만 상시
        // 집합(지금 켜진 것)이라 이 축과 무관하다.
        const derived = (sev: Severity) =>
          allEvents.filter((e) => e.category === 'Alarm' && severityOf(e) === sev).length;
        const sevCount = (sev: Severity) => severityCounts?.[sev] ?? derived(sev);
        return [
          { key: 'active', label: t('stats.active'), value: activeAlarms.length, action: { kind: 'status', value: 'active' }, tone: activeTone },
          { key: 'critical', label: t('stats.critical'), value: sevCount('critical'), action: { kind: 'status', value: 'critical' }, tone: 'error' },
          { key: 'warning', label: t('stats.warning'), value: sevCount('warning'), action: { kind: 'status', value: 'warning' }, tone: 'warning' },
          { key: 'info', label: t('stats.info'), value: sevCount('info'), action: { kind: 'status', value: 'info' }, tone: 'primary' },
        ];
      }
      case 'mission':
        return [
          { key: 'running', label: t('stats.inProgress'), value: missions.filter(missionIsActive).length, action: null, tone: 'primary' },
          { key: 'queued', label: t('stats.waiting'), value: missions.filter((m) => !missionIsActive(m)).length, action: null, tone: 'muted' },
        ];
      case 'order': {
        // 배정됨 = 임무가 붙은 주문(`Processing`) · 미배정 = 접수만 된 것(`Received`).
        // #121·#122 의 `*` 는 여기서 걷혔다 — 주문 축이 실데이터를 갖는다(TASK-066 ①).
        const open = orders.filter(orderIsOpen);
        return [
          { key: 'assigned', label: t('stats.assigned'), value: open.filter(orderIsAssigned).length, action: null, tone: 'success' },
          { key: 'unassigned', label: t('stats.unassigned'), value: open.filter((o) => !orderIsAssigned(o)).length, action: null, tone: 'error' },
        ];
      }
      default:
        return [
          { key: 'order', label: t('stats.orders'), value: orders.filter(orderIsOpen).length, action: { kind: 'chip', to: 'order' } },
          { key: 'mission', label: t('stats.missions'), value: missions.length, action: { kind: 'chip', to: 'mission' } },
          { key: 'robot', label: t('stats.robots'), value: allRobots.length, action: { kind: 'chip', to: 'robot' } },
          { key: 'alarm', label: t('stats.alarms'), value: lane('Alarm'), action: { kind: 'chip', to: 'alarm' }, tone: 'error' },
        ];
    }
  }, [filter, allEvents, allRobots, missions, orders, activeAlarms, severityCounts, t]);

  const primary = PRIMARY_ACTION[filter];
  // 전체·주문 탭의 주 액션은 SW 업데이트 주문 다이얼로그를 연다 — 콘솔이 주문을
  // 낼 길이 생겼다(Fleet `POST /orders`, TASK-064 ④-d). 알람은 여전히 markAllRead.
  // 임무·로봇 추가는 비활성으로 남아 "여기가 작업 명령의 홈"이라는 배치 결정
  // (#084 §7.1)을 화면에 남긴다 — **다만 이유를 말한다**(규칙 18). 꺼진 버튼은
  // 「곧 되는 것」처럼 읽히고, 이 둘은 그런 자리가 아니다: 임무는 주문이 만드는
  // 것이고(Fleet 이 분해한다 — 사람이 넣을 라우트가 계약에 없다), 로봇 등록은
  // 기준정보가 소유한다.
  const opensOrder = (filter === 'order' || filter === 'all') && onAddOrder !== undefined;
  const primaryEnabled = (filter === 'alarm' && unreadAlarms > 0) || opensOrder;
  const onPrimary = filter === 'alarm' ? onAcknowledge : opensOrder ? onAddOrder : undefined;
  /** 꺼진 이유 — 상태가 아니라 **그 길이 여기에 없다**는 사실이다. */
  const primaryWhy =
    filter === 'mission' ? t('control.addMissionWhy') : filter === 'robot' ? t('control.registerRobotWhy') : null;

  // 더 보기(⋯) 메뉴 — 담는 기준은 `MENU_LABEL` 주석.
  const [menuAnchor, setMenuAnchor] = useState<HTMLElement | null>(null);
  const closeMenu = useCallback(() => setMenuAnchor(null), []);

  const exportVisible = useCallback(() => {
    const csv = isRoster
      ? toCsv(
          // 세 축이 갈렸으므로 내보내기도 갈린다 — 한 칸에 묶어 내보내면 받는
          // 쪽에서 다시 파싱하게 되고, 그게 이 Task 가 고친 접힘이다.
          [
            t('export.serial'),
            t('export.status'),
            t('export.battery'),
            t('export.mode'),
            t('export.runState'),
            t('export.paused'),
            t('export.fault'),
          ],
          robots.map((r) => [
            robotLabel(r),
            r.status ?? '',
            r.battery === null ? '' : String(Math.round(r.battery * 100)),
            r.mode ?? '',
            r.runState ?? '',
            r.paused === undefined ? '' : String(r.paused),
            r.fault ?? '',
          ]),
        )
      : toCsv(
          [t('export.time'), t('export.kind'), t('export.robot'), t('export.detail')],
          events.map((e) => [
            timeOf(e.sim_time_ms),
            t(`event.${e.kind}`, { defaultValue: e.kind }),
            e.robot_id ? (robotName(e.robot_id) ?? e.robot_id.slice(0, 8)) : '',
            e.detail ?? '',
          ]),
        );
    downloadCsv(`probe-${isRoster ? 'roster' : filter}.csv`, csv);
    closeMenu();
  }, [isRoster, robots, events, filter, t, timeOf, robotName, closeMenu]);

  const menuItems = useMemo(() => {
    const items: Array<{ key: MenuKey; onClick: () => void; disabled?: boolean }> = [];
    // 알람 탭에서는 주 버튼이 이미 이 일을 한다 — 같은 화면에 두 개 두지 않는다.
    if (filter !== 'alarm' && unreadAlarms > 0) {
      items.push({ key: 'markAllRead', onClick: () => { onAcknowledge(); closeMenu(); } });
    }
    items.push({
      key: 'exportVisible',
      onClick: exportVisible,
      disabled: (isRoster ? robots.length : events.length) === 0,
    });
    // 로스터는 서버가 매 틱 다시 보내는 현재 상태라 "비울" 대상이 아니다.
    if (!isRoster) {
      items.push({
        key: 'clearFeed',
        onClick: () => { onClear(); closeMenu(); },
        disabled: allEvents.length === 0,
      });
    }
    return items;
  }, [filter, unreadAlarms, isRoster, robots.length, events.length, allEvents.length, onAcknowledge, onClear, exportVisible, closeMenu]);

  // 접힌 패널 — 맵이 자리를 가져간다. 세로 레일이 알람 배지와 되감기 여부를
  // 계속 말하므로, 접어 두었다는 이유로 놓치는 신호가 없다(시안).
  if (collapsed) {
    return (
      <Stack
        component="section"
        aria-label={t('ops.title')}
        alignItems="center"
        sx={{ height: '100%', minHeight: 0, pt: 1.5, pb: 1.75 }}
      >
        <IconButton
          onClick={onToggleCollapse}
          aria-label={t('ops.expand')}
          aria-expanded={false}
          sx={{ width: 26, height: 26, borderRadius: '7px', border: '1px solid', borderColor: 'divider' }}
        >
          <ExpandIcon sx={{ fontSize: 15 }} />
        </IconButton>
        <Stack
          alignItems="center"
          spacing={1.25}
          onClick={onToggleCollapse}
          sx={{ flex: 1, pt: 1.25, cursor: 'pointer' }}
        >
          <Box
            title={rewindAt ? t('ops.rewindAt', { time: rewindAt }) : t('ops.title')}
            sx={{ width: 7, height: 7, borderRadius: '50%', bgcolor: rewindAt ? 'probe.fillWarning' : 'success.main' }}
          />
          {unreadAlarms > 0 && (
            <Box
              data-ops-unread
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                minWidth: 18,
                height: 18,
                px: 0.5,
                borderRadius: '9px',
                bgcolor: 'error.main',
                color: 'error.contrastText',
                fontSize: fs.micro,
                fontWeight: 700,
                fontVariantNumeric: 'tabular-nums',
              }}
            >
              {unreadAlarms}
            </Box>
          )}
          <Typography
            sx={{
              writingMode: 'vertical-rl',
              fontSize: fs.caption,
              fontWeight: 700,
              letterSpacing: '.06em',
              color: 'text.secondary',
            }}
          >
            {t('ops.title')}
          </Typography>
        </Stack>
      </Stack>
    );
  }

  return (
    // 이름 붙은 region — 관제 화면에는 로봇 목록이 초기 위치 패널에도 있어,
    // 이름이 없으면 "어느 목록의 빈 상태인가"를 가릴 수 없다.
    <Stack
      component="section"
      aria-label={t('ops.title')}
      sx={{ height: '100%', minHeight: 0 }}
    >
      {/* 헤드 */}
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        sx={{ px: 2, pt: 1.75, pb: 1.25, flex: 'none' }}
      >
        <Typography sx={{ fontSize: fs.panelTitle, fontWeight: 700 }}>{t('ops.title')}</Typography>
        {/* 라이브일 때는 아무 표기도 하지 않는다 — 하단 상태바가 이미 연결을
            말하고, 관제의 기본 상태를 굳이 이름 붙이면 소음이다(#122 Master
            지시). 되감기일 때만, 지금 보는 값이 언제 것인지 말한다. */}
        {rewindAt && (
          <Stack direction="row" alignItems="center" spacing={0.6}>
            <Box sx={{ width: 6, height: 6, borderRadius: '50%', bgcolor: 'probe.fillWarning' }} />
            <Typography
              data-ops-rewind
              sx={{ fontSize: fs.help, fontWeight: 700, color: 'probe.fillWarning', fontVariantNumeric: 'tabular-nums' }}
            >
              {t('ops.rewindAt', { time: rewindAt })}
            </Typography>
          </Stack>
        )}
        <Box sx={{ flexGrow: 1 }} />
        <IconButton
          onClick={onToggleCollapse}
          aria-label={t('ops.collapse')}
          aria-expanded
          sx={{ width: 26, height: 26, borderRadius: '7px', border: '1px solid', borderColor: 'divider' }}
        >
          <CollapseIcon sx={{ fontSize: 15 }} />
        </IconButton>
      </Stack>

      {/* 필터 칩 */}
      <Stack
        direction="row"
        sx={{ px: 2, pb: 1.5, gap: 0.75, flexWrap: 'wrap', flex: 'none' }}
      >
        {FILTERS.map((key) => {
          const chip = (
            <Chip
              data-chip={key}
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
            <Box key={key}>{chip}</Box>
          );
        })}
      </Stack>

      {/* 통계 행 — 칸마다 필터다(시안: 클릭 가능 + 선택 강조) */}
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: `repeat(${stats.length}, 1fr)`,
          gap: 1,
          px: 2,
          pb: 1.75,
          borderBottom: '1px solid',
          borderColor: 'divider',
          flex: 'none',
        }}
      >
        {stats.map((stat) => (
          <StatBox
            key={stat.key}
            stat={stat}
            dense={stats.length >= 4}
            active={stat.action?.kind === 'status' && statusFilter === stat.action.value}
            onClick={
              stat.action === null
                ? undefined
                : () =>
                    stat.action?.kind === 'chip'
                      ? onFilterChange(stat.action.to)
                      : onStatusFilterToggle(stat.action!.value)
            }
          />
        ))}
      </Box>

      {/* hidden-ahead 배너 (시안) — 되감기 중, 재생 시점 이후 이벤트가 있을 때만.
          피드가 짧아진 이유를 화면이 말하지 않으면 "이벤트가 사라졌다"로 읽힌다. */}
      {rewindAt && hiddenAhead > 0 && (
        <Stack
          data-hidden-ahead
          direction="row"
          alignItems="center"
          spacing={0.75}
          sx={{
            mx: 2,
            mt: 1,
            px: '9px',
            py: '6px',
            borderRadius: '7px',
            border: '1px dashed rgba(245,124,0,.5)',
            bgcolor: 'rgba(245,124,0,.08)',
            color: 'probe.fillWarning',
            fontSize: fs.help,
            fontWeight: 600,
            flex: 'none',
          }}
        >
          <HistoryIcon sx={{ fontSize: 13 }} />
          <span>{t('ops.hiddenAhead', { n: hiddenAhead })}</span>
        </Stack>
      )}

      {/* 피드 — 로봇이면 로스터, 알람 탭의 「활성」이면 상시 활성 알람, 아니면 타임라인 */}
      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', px: 2, py: 1.5 }}>
        {isRoster ? (
          <RobotRoster
            robots={robots}
            selectedRobotId={selectedRobotId}
            onSelectRobot={onSelectRobot}
          />
        ) : filter === 'alarm' && statusFilter === 'active' ? (
          <ActiveAlarmList
            alarms={activeAlarms}
            nowMs={nowMs}
            robotName={robotName}
            selectedRobotId={selectedRobotId}
            onSelectRobot={onSelectRobot}
          />
        ) : (
          <>
            <Timeline events={events} robotName={robotName} timeOf={timeOf} />
            {/* 오늘 목록 「더 보기」 (ADR-056 S2b) — 서버에서 더 오래된 오늘
                이벤트를 당긴다. 다 당기면 사라지고, 그때 카운트=목록이 맞는다. */}
            {onLoadMore && moreAvailable && (
              <Box sx={{ display: 'flex', justifyContent: 'center', pt: 1 }}>
                <Button
                  variant="text"
                  onClick={onLoadMore}
                  disabled={moreLoading}
                  data-ops-load-more
                >
                  {moreLoading ? t('control.loadingMore') : t('control.loadMore')}
                </Button>
              </Box>
            )}
          </>
        )}
      </Box>

      {/* 컨트롤 바 — 주 액션은 칩을 따라간다 */}
      <Stack
        direction="row"
        alignItems="center"
        spacing={1}
        sx={{ px: 2, py: 1.25, borderTop: '1px solid', borderColor: 'divider', flex: 'none' }}
      >
        {/* 꺼진 버튼은 포인터 이벤트를 받지 않으므로 툴팁은 감싼 `span` 이 든다. */}
        {/* 이 버튼은 패널 맨 아래라 아래로 뜨면 창 밖으로 밀린다 — 위로 세운다. */}
        <Tooltip placement="top" title={!primaryEnabled && primaryWhy ? primaryWhy : ''}>
          <Box component="span" sx={{ flex: 1, display: 'flex' }}>
            <Button
              data-primary-action
              fullWidth
              variant="contained"
              disabled={!primaryEnabled}
              onClick={primaryEnabled ? onPrimary : undefined}
              startIcon={primary.icon === 'check' ? <MarkReadIcon /> : <AddIcon />}
              sx={{ height: 34, borderRadius: 2, fontWeight: 700 }}
            >
              {t(primary.key)}
            </Button>
          </Box>
        </Tooltip>
        <IconButton
          onClick={(e) => setMenuAnchor(e.currentTarget)}
          sx={{ width: 34, height: 34, borderRadius: 2, border: '1px solid', borderColor: 'divider' }}
          aria-label={t('control.more')}
          aria-haspopup="menu"
          aria-expanded={menuAnchor !== null}
        >
          <MoreIcon fontSize="small" />
        </IconButton>
        <Menu
          anchorEl={menuAnchor}
          open={menuAnchor !== null}
          onClose={closeMenu}
          anchorOrigin={{ vertical: 'top', horizontal: 'right' }}
          transformOrigin={{ vertical: 'bottom', horizontal: 'right' }}
          slotProps={{ list: { dense: true, 'aria-label': t('control.more') } }}
        >
          {menuItems.map((item) => (
            <MenuItem
              key={item.key}
              data-menu-item={item.key}
              disabled={item.disabled}
              onClick={item.onClick}
              sx={{ fontSize: fs.label }}
            >
              {t(MENU_LABEL[item.key])}
            </MenuItem>
          ))}
        </Menu>
      </Stack>
    </Stack>
  );
}

/** 경과 시간 `m:ss` — nowMs 나 raised_at 이 없거나 음수면 「—」. */
function formatElapsed(nowMs: number | null, raisedAtMs: number): string {
  if (nowMs === null) return '—';
  const secs = Math.floor((nowMs - raisedAtMs) / 1000);
  if (secs < 0) return '—';
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${String(s).padStart(2, '0')}`;
}

/**
 * 상시 활성 알람 목록 (B20 · ADR-054) — 알람 탭 「활성」 필터가 그린다.
 *
 * 심각/경고/정보 셋과 **데이터 원천이 다른 게 요점**이다: 셋은 일시적 타임라인
 * 이벤트를 심각도로 거르고("무슨 일이 있었나"), 이 목록은 `FleetUpdate.alarms`
 * (해소될 때까지 서 있는 로봇 fault)를 든다("지금 무엇이 켜져 있나").
 *
 * ack 없음 — 누르는 「확인」도 지우는 X 도 없다. 알람은 조건이 해소되면 다음
 * 프레임에서 스스로 빠진다. 행 클릭은 그 로봇 선택뿐(맵·로스터가 함께 따라간다).
 */
function ActiveAlarmList({
  alarms,
  nowMs,
  robotName,
  selectedRobotId,
  onSelectRobot,
}: {
  alarms: AlarmLive[];
  nowMs: number | null;
  robotName: (robotId: string) => string | null;
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();

  // 정렬 = 등급 높은 순 → 오래된 순(같은 등급이면 먼저 뜬 것이 위).
  const sorted = useMemo(
    () =>
      [...alarms].sort(
        (a, b) => alarmGradeRank(b.grade) - alarmGradeRank(a.grade) || a.raised_at_ms - b.raised_at_ms,
      ),
    [alarms],
  );

  if (sorted.length === 0) {
    return (
      <EmptyState
        variant="dense"
        title={t('alarm.empty.title')}
        description={t('alarm.empty.description')}
      />
    );
  }

  return (
    <Stack spacing={0.75} role="list" aria-label={t('stats.active')}>
      {sorted.map((alarm, i) => {
        const mark = alarmGradeMark(alarm.grade);
        // 모르는 등급이면 중립으로 — 색은 tone 이, 뜻은 등급 글자가 진다.
        const color = mark ? theme.palette[mark.tone].main : theme.palette.text.disabled;
        // 흑백에서도 다섯 단계가 갈리게 채움/테두리/링(시안): 주의·위험=테두리,
        // 경고·비상=채움, 치명=채움+외곽 링. 색(황/적)은 tone 이 따로 진다.
        const filled = alarm.grade === 'Warning' || alarm.grade === 'Emergency' || alarm.grade === 'Critical';
        const ring = alarm.grade === 'Critical';
        const label = mark ? t(mark.labelKey) : alarm.grade;
        const selected = alarm.source === selectedRobotId;
        const name = robotName(alarm.source) ?? alarm.source.slice(0, 8);
        return (
          <Stack
            key={`${alarm.code}@${alarm.source}@${i}`}
            role="listitem"
            spacing={0.5}
            onClick={() => onSelectRobot(selected ? null : alarm.source)}
            sx={{
              px: 1.25,
              py: 1,
              borderRadius: 2,
              cursor: 'pointer',
              border: '1px solid',
              borderColor: selected ? 'primary.main' : 'divider',
              bgcolor: selected ? alpha(theme.palette.primary.main, 0.1) : alpha(color, 0.06),
              '&:hover': { bgcolor: selected ? undefined : 'action.hover' },
            }}
          >
            {/* 윗줄 = 얼마나 급한가(등급) · 어느 로봇 · 내가 가야 하나(recovery) · 경과 */}
            <Stack direction="row" spacing={0.75} alignItems="center" sx={{ minWidth: 0 }}>
              <Box
                component="span"
                sx={{
                  flex: 'none',
                  px: 0.75,
                  height: 18,
                  display: 'inline-flex',
                  alignItems: 'center',
                  borderRadius: 1,
                  fontSize: fs.badge,
                  fontWeight: 700,
                  color: filled ? theme.palette[mark ? mark.tone : 'error'].contrastText : color,
                  bgcolor: filled ? color : 'transparent',
                  border: filled ? 'none' : `1px solid ${color}`,
                  boxShadow: ring ? `0 0 0 2px ${alpha(color, 0.4)}` : 'none',
                }}
              >
                {label}
              </Box>
              <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 600, minWidth: 0 }}>
                {name}
              </Typography>
              {/* recovery 는 행동을 부르는 칸이라 갈라 그린다(시안):
                  Manual = 테두리 알약(눈에 걸린다) · Auto = 조용한 회색 글자 · None = 없음 */}
              {alarm.recovery === 'Manual' && (
                <Box
                  component="span"
                  sx={{
                    flex: 'none',
                    px: 0.75,
                    height: 18,
                    display: 'inline-flex',
                    alignItems: 'center',
                    borderRadius: 999,
                    fontSize: fs.badge,
                    fontWeight: 600,
                    color: theme.palette.error.main,
                    border: `1px solid ${theme.palette.error.main}`,
                  }}
                >
                  {t('alarm.recovery.Manual')}
                </Box>
              )}
              {alarm.recovery === 'Auto' && (
                <Typography sx={{ flex: 'none', fontSize: fs.help, color: 'probe.textFaint' }}>
                  {t('alarm.recovery.Auto')}
                </Typography>
              )}
              <Typography
                sx={{ ml: 'auto', flex: 'none', fontSize: fs.help, color: 'probe.textFaint', fontVariantNumeric: 'tabular-nums' }}
              >
                {formatElapsed(nowMs, alarm.raised_at_ms)}
              </Typography>
            </Stack>
            {/* 아랫줄 = 사람이 읽는 사유 */}
            <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{alarm.message}</Typography>
          </Stack>
        );
      })}
    </Stack>
  );
}

function StatBox({
  stat,
  dense,
  active,
  onClick,
}: {
  stat: Stat;
  dense: boolean;
  active: boolean;
  onClick?: () => void;
}) {
  const theme = useTheme();
  const color =
    stat.tone === 'error'
      ? theme.palette.error.main
      : stat.tone === 'warning'
        ? theme.palette.warning.dark
        : stat.tone === 'success'
          ? theme.palette.success.main
          : stat.tone === 'primary'
            ? theme.palette.primary.main
            : stat.tone === 'muted'
              ? theme.palette.text.disabled
              : theme.palette.text.primary;

  return (
    <Box
      onClick={onClick}
      role={onClick ? 'button' : undefined}
      aria-pressed={onClick ? active : undefined}
      data-stat={stat.key}
      sx={{
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        gap: 0.25,
        px: 0.25,
        py: 1,
        borderRadius: 2,
        overflow: 'hidden',
        cursor: onClick ? 'pointer' : 'default',
        bgcolor: active ? alpha(theme.palette.primary.main, 0.1) : 'action.hover',
        border: '1px solid',
        borderColor: active ? 'primary.main' : 'transparent',
        '&:hover': onClick ? { bgcolor: alpha(theme.palette.primary.main, 0.08) } : undefined,
      }}
    >
      <Typography
        sx={{ fontSize: dense ? fs.pageTitle : 20, fontWeight: 700, color, fontVariantNumeric: 'tabular-nums', lineHeight: 1.1 }}
      >
        {stat.value}
      </Typography>
      <Typography noWrap sx={{ fontSize: fs.badge, color: 'probe.textFaint', maxWidth: '100%' }}>
        {stat.label}
      </Typography>
    </Box>
  );
}

/** 타임라인 아이콘 — 레인(과 알람이면 심각도)에 따라. */
function laneIcon(event: FleetEvent): { icon: ReactNode; tone: 'error' | 'warning' | 'primary' } {
  if (event.category === 'Alarm') {
    const severity = severityOf(event);
    if (severity === 'critical') return { icon: <CriticalIcon sx={{ fontSize: 13 }} />, tone: 'error' };
    if (severity === 'warning') return { icon: <WarningIcon sx={{ fontSize: 13 }} />, tone: 'warning' };
    return { icon: <InfoIcon sx={{ fontSize: 13 }} />, tone: 'primary' };
  }
  if (event.category === 'Mission') return { icon: <MissionIcon sx={{ fontSize: 13 }} />, tone: 'primary' };
  if (event.category === 'Order') return { icon: <OrderIcon sx={{ fontSize: 13 }} />, tone: 'primary' };
  return { icon: <RobotIcon sx={{ fontSize: 13 }} />, tone: 'primary' };
}

/** UUID 판별 — 화면에 그대로 내보내면 아무 정보가 없는 토큰. */
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function Timeline({
  events,
  robotName,
  timeOf,
}: {
  events: FleetEvent[];
  /** 런타임 robot_id → 화면 이름(serial). 못 풀면 null — UUID 는 내보내지 않는다. */
  robotName: (robotId: string) => string | null;
  /** sim 시각 → 표시 문자열(로컬시간 우선). */
  timeOf: (simMs: number) => string;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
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
    <Box>
      {events.map((event, index) => {
        const { icon, tone } = laneIcon(event);
        const color = theme.palette[tone].main;
        const last = index === events.length - 1;
        // 행 문법 (#119 Master 지시): 1줄 = "무엇 · 누가", 2줄 = 추가정보.
        // UUID 는 SIM-01 인지 02 인지 아무것도 말해 주지 않으므로 이름으로
        // 풀리는 것만 싣고, detail 도 UUID 면(작업/임무 id) 버린다 — 임무
        // 이름·작업 내용·구역·알람 문구처럼 사람이 읽는 값만 남는다.
        const who = event.robot_id ? robotName(event.robot_id) : null;
        const what = t(`event.${event.kind}`, { defaultValue: event.kind });
        const headline = [what, who].filter(Boolean).join(' · ');
        const extra = event.detail && !UUID_RE.test(event.detail) ? event.detail : null;
        return (
          <Stack
            key={`${event.sim_time_ms}-${event.kind}-${index}`}
            direction="row"
            spacing={1.25}
          >
            {/* 레일 — 아이콘 배지 + 이어지는 선 */}
            <Stack alignItems="center" sx={{ flex: 'none' }}>
              <Box
                sx={{
                  width: 24,
                  height: 24,
                  borderRadius: '50%',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  bgcolor: alpha(color, 0.13),
                  color,
                }}
              >
                {icon}
              </Box>
              {!last && <Box sx={{ width: '1px', flex: 1, bgcolor: 'divider', my: 0.5 }} />}
            </Stack>
            <Box sx={{ flex: 1, minWidth: 0, pb: 1.75 }}>
              <Stack direction="row" alignItems="baseline" justifyContent="space-between" spacing={1}>
                <Typography noWrap title={headline} sx={{ fontSize: fs.label, fontWeight: 600 }}>
                  {headline}
                </Typography>
                <Typography
                  sx={{ fontSize: fs.badge, color: 'probe.textFaint', flex: 'none', fontVariantNumeric: 'tabular-nums' }}
                >
                  {timeOf(event.sim_time_ms)}
                </Typography>
              </Stack>
              {extra && (
                // 추가정보는 제목보다 **작고 가늘게** — 다닥 붙으면 두 줄이 한
                // 덩어리로 읽힌다(#119 Master). 위계는 크기·톤이 만든다.
                <Typography
                  noWrap
                  title={extra}
                  sx={{ fontSize: fs.help, fontWeight: 400, color: 'text.secondary', mt: 0.5 }}
                >
                  {extra}
                </Typography>
              )}
            </Box>
          </Stack>
        );
      })}
    </Box>
  );
}

/**
 * 운영 모드 태그 — **뜻은 글이 지고 색은 보조다.** 색약·흑백 출력에서 색만으로
 * 말하면 정보가 사라진다(WCAG 1.4.1). 「알 수 없음」은 색이 없으므로 점선
 * 외곽선이 비색상 단서를 겸한다.
 */
function ModeTag({ mark, color }: { mark: ModeMark; color: string | null }) {
  const { t } = useTranslation('fleet');
  return (
    <Box
      component="span"
      sx={{
        flex: 'none',
        px: 0.625,
        height: 16,
        lineHeight: '16px',
        borderRadius: 0.75,
        fontSize: fs.badge,
        fontWeight: 600,
        whiteSpace: 'nowrap',
        ...(color
          ? { bgcolor: color, color: '#fff' }
          : { border: '1px dashed', borderColor: 'text.disabled', color: 'text.secondary' }),
      }}
    >
      {t(mark.labelKey)}
    </Box>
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
  const theme = useTheme();
  // 둘째 줄 — 로봇이 **스스로 보고한** 실행 상태와 보류 여부. 상태 칩과 다른
  // 축이다: 칩은 관제의 로스터 분류(충전 사이클을 포함한다)이고 이쪽은 로봇의
  // 자기 보고다. `undefined` 는 축 분리 이전 세그먼트라 말할 것이 없다.
  const runStateLabel = (robot: Robot) => {
    if (robot.runState === undefined) return '—';
    const run = t(`runState.${robot.runState}`, { defaultValue: robot.runState });
    return robot.paused === true ? `${run} · ${t('runState.paused')}` : run;
  };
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
    <Box role="listbox" aria-label={t('filter.robot')}>
      {robots.map((robot) => {
        const selected = robot.robotId === selectedRobotId;
        const tone = robot.status ? STATUS_TONE[robot.status] : 'disabled';
        // 모드 표식은 이 프레임이 축 분리 이후일 때만 선다 — 옛 되감기
        // 세그먼트의 `mode` 는 활동이 섞인 값이라 태그에 실으면 거짓말이 된다.
        const mark = modeIsTrustworthy(robot.runState) ? modeMark(robot.mode) : null;
        const markColor = mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);
        const dotColor =
          tone === 'disabled' ? theme.palette.text.disabled : theme.palette[tone].main;
        const battery = robot.battery === null ? null : Math.round(robot.battery * 100);
        const batteryColor =
          battery === null || battery >= 40
            ? theme.palette.success.main
            : battery >= 20
              ? theme.palette.warning.main
              : theme.palette.error.main;
        return (
          <Stack
            key={robot.robotId}
            // 로스터는 "지금 어떤 로봇을 보고 있는가"를 고르는 목록이다 —
            // role/aria-selected 로 선택이 스타일이 아니라 접근성 트리에 남는다.
            role="option"
            aria-selected={selected}
            direction="row"
            spacing={1.25}
            alignItems="center"
            onClick={() => onSelectRobot(selected ? null : robot.robotId)}
            sx={{
              px: 1,
              py: 1.25,
              mb: 0.25,
              borderRadius: 2,
              cursor: 'pointer',
              bgcolor: selected ? alpha(theme.palette.primary.main, 0.1) : 'transparent',
              border: '1px solid',
              borderColor: selected ? 'primary.main' : 'transparent',
              // 좌측 3px 띠 — 훑는 눈이 먼저 받는 자리(시안). 배경이 아니라
              // inset 그림자인 이유는 선택 하이라이트가 배경을 이미 쓰기 때문.
              boxShadow: markColor ? `inset 3px 0 0 0 ${markColor}` : 'none',
              '&:hover': { bgcolor: selected ? undefined : 'action.hover' },
            }}
          >
            <Box sx={{ width: 8, height: 8, borderRadius: '50%', bgcolor: dotColor, flex: 'none' }} />
            <Stack sx={{ flex: 1, minWidth: 0 }}>
              {/* 모드 태그는 상태 칩 옆이 아니라 ID 옆이다 — 모드는 "지금 무엇을
                  하나"가 아니라 "누구 손에 있나"라 정체 쪽 사실이고, 오른쪽에
                  칩·배터리와 몰면 좁은 폭에서 세 표식이 서로를 가린다(시안). */}
              <Stack direction="row" spacing={0.75} alignItems="center" sx={{ minWidth: 0 }}>
                <Typography noWrap sx={{ fontSize: fs.body, fontWeight: 600 }}>
                  {robot.serialNumber ?? robot.robotId.slice(0, 8)}
                </Typography>
                {mark && <ModeTag mark={mark} color={markColor} />}
              </Stack>
              <Typography noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                {runStateLabel(robot)}
              </Typography>
            </Stack>
            <Chip
              label={robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
              color={tone === 'disabled' ? 'default' : tone}
              variant={tone === 'disabled' ? 'outlined' : 'filled'}
              sx={{ flex: 'none', height: 22, fontSize: fs.tag }}
            />
            {battery !== null && (
              <Tooltip title={`${t('battery')} ${battery}%`}>
                <Box
                  sx={{
                    flex: 'none',
                    width: 44,
                    height: 6,
                    borderRadius: 3,
                    bgcolor: 'action.disabledBackground',
                    overflow: 'hidden',
                  }}
                >
                  <Box sx={{ width: `${battery}%`, height: '100%', bgcolor: batteryColor }} />
                </Box>
              </Tooltip>
            )}
          </Stack>
        );
      })}
    </Box>
  );
}
