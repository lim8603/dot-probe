import { memo, useCallback, useMemo, useState, type ReactNode } from 'react';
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
  Inventory2 as PackageIcon,
  ListAlt as OrderIcon,
  MoreHoriz as MoreIcon,
  Schedule as ClockIcon,
  SmartToy as RobotIcon,
  SyncProblem as CrashLoopIcon,
  Warning as WarningIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import { formatDateTime } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';
import { REWIND_ACCENT, localClock } from './fleetRewind';
import { downloadCsv, toCsv } from './fleetExport';
import {
  alarmGradeRank,
  eventRowKeys,
  missionIsActive,
  orderWaitsForRobot,
  orderIsOpen,
  robotLabel,
  severityOf,
  severityOfGrade,
  type FeedFilter,
  type Severity,
} from './fleetSlice';
import { recordedWallMs } from './fleetOpsHistory';
import type { AlarmLive, FleetEvent, MissionLive, OrderLive, Robot, RobotStatus } from './fleetTypes';
import { STATUS_TONE, alarmGradeMark, modeIsTrustworthy, modeMark, type ModeMark } from './robotStatus';
import { groupAlarmQueues } from './alarmQueues';
import AlarmQueueRow, { AlarmGradeChip } from './AlarmQueueRow';
import { useUserName } from '../auth/userNames';
import { alarmSubject, eventDetail, eventHeadline, formatElapsed, standingAlarmSentence, stopActor } from './alarmText';
import { HeldList, type HeldListProps } from './HeldMissions';
import OrderList from './OrderList';
import { heldCause } from './heldText';
import { cancelRefusedWhy, cancelWaitsRobots } from './orderRow';
import { inAssignmentOrder, priorityLevel, type PriorityLevel } from './orderPriority';
import { UNREADABLE_ORDERS_CODE, type HeldMission, type PayloadFound, type SettleOutcome, type UnreadableOrder } from './heldApi';
import PayloadChip from './PayloadChip';
import { payloadMark, robotPayload } from './payloadMemory';
import RosterChip from './RosterChip';
import { isSelfChecking } from './selfCheck';
import { DOOR_LEFT_OPEN_CODE } from './doors';
import { crashLoopCount, type CrashLoopRead } from './crashLoops';
import { FOCUS_RING, activateOnKey, buttonProps, moveFocusInList } from '../../components/keyboard';

/** Chip order: all, orders, missions, robots, alarms. */
const FILTERS: FeedFilter[] = ['all', 'order', 'mission', 'robot', 'alarm'];

/**
 * The control bar's primary action **differs per chip**; an "add mission" button while viewing
 * everything would not match the list.
 */
// `as const` narrows the i18n keys to literals so `t()` accepts them.
const PRIMARY_ACTION = {
  all: { key: 'control.addOrder', icon: 'add' },
  order: { key: 'control.addOrder', icon: 'add' },
  mission: { key: 'control.addMission', icon: 'add' },
  robot: { key: 'control.registerRobot', icon: 'add' },
  alarm: { key: 'control.markAllRead', icon: 'check' },
} as const satisfies Record<FeedFilter, { key: string; icon: 'add' | 'check' }>;

/**
 * What the more (⋯) menu may hold: **only actions with an execution path**.
 *
 * Bulk order assignment, bulk robot stop and return-to-dock have no contract, and
 * there is no mission cancel: work whose robot may carry the payload ends by being settled, one
 * held mission at a time. Items that do nothing when pressed would turn the menu into decoration,
 * so they are left out.
 */
const MENU_LABEL = {
  markAllRead: 'control.markAllRead',
  exportVisible: 'control.exportVisible',
  clearFeed: 'control.clearFeed',
} as const;

type MenuKey = keyof typeof MENU_LABEL;

/** One stat cell: a number that is also a filter. */
interface Stat {
  key: string;
  label: string;
  value: number;
  /** `chip` = jump to that lane, `status` = toggle the secondary filter, null = display only. */
  action: { kind: 'chip'; to: FeedFilter } | { kind: 'status'; value: string } | null;
  tone?: 'default' | 'primary' | 'success' | 'warning' | 'error' | 'muted';
}

export interface OperationsPanelProps {
  filter: FeedFilter;
  onFilterChange: (filter: FeedFilter) => void;
  /** Secondary filter from the stat cells (robots = status, alarms = severity, missions = progress). */
  statusFilter: string | null;
  onStatusFilterToggle: (value: string) => void;
  /** Events passing the selected chip and secondary filter, newest first. */
  events: FleetEvent[];
  /** The whole timeline, for per-lane counts in the stat row. */
  allEvents: FleetEvent[];
  /** Robots passing the secondary filter. */
  robots: Robot[];
  /** All robots, for the status distribution in the stat row. */
  allRobots: Robot[];
  missions: MissionLive[];
  /** Orders, the source of the order tab's stats and of the lists its cells open. */
  orders: OrderLive[];
  /** Changes a waiting order's priority; absent for a role that may not. */
  onChangePriority?: (order: OrderLive, priority: PriorityLevel) => Promise<void>;
  /**
   * Standing active alarms (ADR-054), the source of the alarm tab's "active" filter. Critical,
   * warning and info filter transient timeline events by severity, while "active" shows this standing
   * set (robot faults that stay until resolved): what is on right now.
   */
  activeAlarms: AlarmLive[];
  /**
   * "Show more" for today's list (ADR-056): pulls older events of today from the server. Hidden when
   * `undefined` (during rewind, for example); `moreAvailable` false means everything is pulled.
   */
  onLoadMore?: () => void;
  moreAvailable?: boolean;
  moreLoading?: boolean;
  /** Why the last page could not be read; said above the button, which tries again. */
  moreError?: string | null;
  /** Display time in sim ms for active alarm elapsed times (live = latest, rewind = playhead). */
  nowMs: number | null;
  unreadAlarms: number;
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
  /** An alarm row about a door picks the door on the map, where its popup clears it (ADR-102). */
  onSelectDoor?: (doorId: string) => void;
  onAcknowledge: () => void;
  /** Empties the feed; absent during rewind, whose feed is the recording's. */
  onClear?: () => void;
  /**
   * "Add order": the primary action of the all and order tabs opens the order dialog. Without it
   * that button stays disabled.
   */
  onAddOrder?: () => void;
  /** Why adding an order is refused right now (the fleet server is stopping); null = allowed. */
  addOrderBlocked?: string | null;
  /** False while no stream feeds the panel: its counts are unknown and show as a dash, not as zero. */
  countsKnown?: boolean;
  /** Collapsed state, which yields the space to the map. */
  collapsed: boolean;
  onToggleCollapse: () => void;
  /**
   * Rewind playhead label (`h:mm:ss`); null when live. The header states that every value in the
   * panel belongs to that moment.
   */
  rewindAt?: string | null;
  /** Events already recorded after the playhead; the number in the hidden-ahead banner. */
  hiddenAhead?: number;
  /** Converts sim time to wall-clock epoch ms, so the timeline shows local time. */
  toWall?: (simMs: number) => number | null;
  /** The fleet's wall clock; null before its first frame. */
  wallNowMs?: number | null;
  /**
   * Missions held because their robot may carry the payload (TASK-169), the source of the order
   * tab's "held" filter. `null` hides it: during rewind, where the list is not recorded.
   */
  held?: HeldMission[] | null;
  /** Has the mission of an order held for a person. */
  onHoldMission?: (order: OrderLive, missionId: string) => Promise<void>;
  onResumeHeld?: (missionId: string, found: PayloadFound | null) => Promise<void>;
  onSettleHeld?: (missionId: string, outcome: SettleOutcome, place: string | null) => Promise<void>;
  onRedirectHeld?: (missionId: string, place: string) => Promise<void>;
  onEnterPayloadId?: HeldListProps['onEnterPayloadId'];
  /**
   * Orders this fleet version cannot read, which wait on a person like held missions and are
   * counted and listed with them. `null` = not received, or hidden as `held` is.
   */
  unreadable?: UnreadableOrder[] | null;
  onSettleUnreadable?: (orderId: string, outcome: SettleOutcome, place: string | null) => Promise<void>;
  /** Live solution, whose ports the settle dialog suggests for "elsewhere". */
  solutionId?: string | null;
  /**
   * Installs the Solution server reports in a crash loop, which stand beside the fleet's alarms in
   * the active count and list. `undefined` hides them: during rewind, which does not record them.
   */
  crashLoops?: CrashLoopRead;
  /** Opens the install screen on crash-looping installs with this one picked. */
  onOpenCrashLoop?: (installId: string) => void;
}

/**
 * Unified operations panel.
 *
 * Only the robot filter switches to the **roster** (a list of current state); the others are
 * timelines. Robots are state, not events: laid out on a time axis, one robot would spread over
 * dozens of rows and its current state would be unreadable.
 *
 * Choosing a chip changes **three things together**: the feed content, the stat row, and the
 * control bar's primary action. If any of them stayed fixed the screen would contradict itself.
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
  onChangePriority,
  activeAlarms,
  onLoadMore,
  moreAvailable = false,
  moreLoading = false,
  moreError = null,
  nowMs,
  unreadAlarms,
  selectedRobotId,
  onSelectRobot,
  onSelectDoor,
  onAcknowledge,
  onClear,
  onAddOrder,
  addOrderBlocked = null,
  countsKnown = true,
  collapsed,
  onToggleCollapse,
  rewindAt = null,
  hiddenAhead = 0,
  toWall,
  wallNowMs = null,
  held = null,
  onHoldMission,
  onResumeHeld,
  onSettleHeld,
  onRedirectHeld,
  onEnterPayloadId,
  unreadable = null,
  onSettleUnreadable,
  solutionId = null,
  crashLoops,
  onOpenCrashLoop,
}: OperationsPanelProps) {
  const { t } = useTranslation('fleet');
  // Held missions and unreadable orders both wait on a person: one count, one list.
  const waiting = held !== null || unreadable !== null ? (held?.length ?? 0) + (unreadable?.length ?? 0) : null;

  const isRoster = filter === 'robot';
  const crashN = crashLoops ? crashLoopCount(crashLoops) : 0;
  // The alarm lane's cells open the standing alarms they count: all of them, or one severity.
  const standingShown = useMemo(() => {
    if (filter !== 'alarm' || statusFilter === null) return null;
    if (statusFilter === 'active') return activeAlarms;
    const severity = statusFilter;
    return severity === 'critical' || severity === 'warning' || severity === 'info'
      ? activeAlarms.filter((a) => severityOfGrade(a.grade) === severity)
      : null;
  }, [filter, statusFilter, activeAlarms]);
  // Held missions stand like active alarms: a list of what is on now, not a timeline.
  const isHeld = filter === 'order' && statusFilter === 'held' && waiting !== null;
  // The open orders split by whether they still wait for a robot, which the order tab counts and lists.
  const openOrders = useMemo(() => {
    const waitingMissions = new Set(missions.filter((m) => m.waiting_for_robot).map((m) => m.mission_id));
    const open = orders.filter(orderIsOpen);
    return {
      unassigned: inAssignmentOrder(open.filter((o) => orderWaitsForRobot(o, waitingMissions))),
      assigned: open.filter((o) => !orderWaitsForRobot(o, waitingMissions)),
    };
  }, [orders, missions]);
  const orderCell =
    filter === 'order' && (statusFilter === 'assigned' || statusFilter === 'unassigned') ? statusFilter : null;
  const listedOrders = orderCell === null ? null : openOrders[orderCell];
  const heldRobots = useMemo(() => new Set((held ?? []).map((row) => row.robot_id)), [held]);
  // A held order's own destination, which completes it when its payload is sent there.
  const destinationOf = useMemo(() => {
    const byOrder = new Map(orders.map((o) => [o.order_id, o.destination]));
    return (orderId: string) => byOrder.get(orderId) ?? null;
  }, [orders]);

  const payloadTypeOf = useMemo(() => {
    const byOrder = new Map(orders.map((o) => [o.order_id, o.payload_type ?? '']));
    return (orderId: string) => byOrder.get(orderId) ?? null;
  }, [orders]);

  // The same where the upstream changed it: an order that was stopped goes there once a person resumes it.
  const changedDestinationOf = useMemo(() => {
    const changed = orders.filter((o) => o.destination_changed_from);
    const byOrder = new Map(changed.map((o) => [o.order_id, o.destination]));
    return (orderId: string) => byOrder.get(orderId) ?? null;
  }, [orders]);

  // The steps a held mission has left, the one it stopped in included: whether that one ends the order.
  const stepsLeftOf = useMemo(() => {
    const byMission = new Map(missions.map((m) => [m.mission_id, m.total_tasks - m.completed_tasks]));
    return (missionId: string) => byMission.get(missionId) ?? null;
  }, [missions]);

  // The mission of an order the fleet would hold for a person now.
  const holdableOf = useMemo(() => {
    const holdable = new Set(missions.filter((m) => m.can_hold).map((m) => m.mission_id));
    return (order: OrderLive) => order.mission_ids.find((id) => holdable.has(id)) ?? null;
  }, [missions]);

  // Material for one-line timeline messages: "who" resolves through the roster's serial.
  const robotName = useMemo(() => {
    const names = new Map(allRobots.map((r) => [r.robotId, r.serialNumber]));
    return (robotId: string) => names.get(robotId) ?? null;
  }, [allRobots]);
  const timeOf = useCallback(
    (simMs: number, recordedWall: number | null = null) => {
      const wall = recordedWall ?? toWall?.(simMs) ?? null;
      return wall !== null ? localClock(wall) : `${(simMs / 1000).toFixed(1)}s`;
    },
    [toWall],
  );

  // A roster row's held chip opens the held list.
  const openHeldOrders = useCallback(() => {
    onFilterChange('order');
    onStatusFilterToggle('held');
  }, [onFilterChange, onStatusFilterToggle]);

  const stats = useMemo<Stat[]>(() => {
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
        // Every cell counts the alarms standing now, like every other count on the panel: the whole
        // set, toned by its highest grade (red > yellow > none), then each severity. A cell opens the
        // standing alarms it counts; what was raised and cleared today stays in the event list.
        // Crash loops count in the whole set only: they carry no grade, so no severity cell holds them.
        const activeTone: Stat['tone'] = crashN > 0 || activeAlarms.some((a) => alarmGradeMark(a.grade)?.tone === 'error')
          ? 'error'
          : activeAlarms.some((a) => alarmGradeMark(a.grade)?.tone === 'warning')
            ? 'warning'
            : 'muted';
        const standing = (sev: Severity) => activeAlarms.filter((a) => severityOfGrade(a.grade) === sev).length;
        return [
          { key: 'active', label: t('stats.active'), value: activeAlarms.length + crashN, action: { kind: 'status', value: 'active' }, tone: activeTone },
          { key: 'critical', label: t('stats.critical'), value: standing('critical'), action: { kind: 'status', value: 'critical' }, tone: 'error' },
          { key: 'warning', label: t('stats.warning'), value: standing('warning'), action: { kind: 'status', value: 'warning' }, tone: 'warning' },
          { key: 'info', label: t('stats.info'), value: standing('info'), action: { kind: 'status', value: 'info' }, tone: 'primary' },
        ];
      }
      case 'mission':
        return [
          { key: 'running', label: t('stats.inProgress'), value: missions.filter(missionIsActive).length, action: null, tone: 'primary' },
          { key: 'queued', label: t('stats.waiting'), value: missions.filter((m) => !missionIsActive(m)).length, action: null, tone: 'muted' },
        ];
      case 'order': {
        // Unassigned = open orders still waiting for a robot; assigned = the rest. Each opens its list.
        const cells: Stat[] = [
          { key: 'assigned', label: t('stats.assigned'), value: openOrders.assigned.length, action: { kind: 'status', value: 'assigned' }, tone: 'success' },
          { key: 'unassigned', label: t('stats.unassigned'), value: openOrders.unassigned.length, action: { kind: 'status', value: 'unassigned' }, tone: 'error' },
        ];
        if (waiting !== null) {
          cells.push({ key: 'held', label: t('held.stat'), value: waiting, action: { kind: 'status', value: 'held' }, tone: waiting > 0 ? 'warning' : 'muted' });
        }
        return cells;
      }
      default:
        return [
          { key: 'order', label: t('stats.orders'), value: orders.filter(orderIsOpen).length, action: { kind: 'chip', to: 'order' } },
          { key: 'mission', label: t('stats.missions'), value: missions.length, action: { kind: 'chip', to: 'mission' } },
          { key: 'robot', label: t('stats.robots'), value: allRobots.length, action: { kind: 'chip', to: 'robot' } },
          // Standing alarms, like the other cells here (state now, not history) and like the top bar bell.
          { key: 'alarm', label: t('stats.alarms'), value: activeAlarms.length + crashN, action: { kind: 'chip', to: 'alarm' }, tone: activeAlarms.length + crashN > 0 ? 'error' : 'muted' },
        ];
    }
  }, [filter, allRobots, missions, orders, openOrders, activeAlarms, crashN, waiting, t]);

  const primary = PRIMARY_ACTION[filter];
  // The primary action of the all and order tabs opens the order dialog (Fleet `POST /orders`);
  // the alarm tab's is mark-all-read. Adding missions or robots stays disabled but **says why**: a
  // disabled button reads as "coming soon", which these are not. Missions come from orders (Fleet
  // decomposes them; the contract has no route for a person to enter), and robot registration
  // belongs to master data.
  const ordersTab = filter === 'order' || filter === 'all';
  const opensOrder = ordersTab && onAddOrder !== undefined && addOrderBlocked === null;
  const primaryEnabled = (filter === 'alarm' && unreadAlarms > 0) || opensOrder;
  const onPrimary = filter === 'alarm' ? onAcknowledge : opensOrder ? onAddOrder : undefined;
  /**
   * Why it is disabled: for missions and robots the path does not exist here; for orders the fleet
   * server refuses them right now.
   */
  const primaryWhy =
    filter === 'mission'
      ? t('control.addMissionWhy')
      : filter === 'robot'
        ? t('control.registerRobotWhy')
        : ordersTab
          ? addOrderBlocked
          : null;

  // The more (⋯) menu; see `MENU_LABEL` for what it may hold.
  const [menuAnchor, setMenuAnchor] = useState<HTMLElement | null>(null);
  const closeMenu = useCallback(() => setMenuAnchor(null), []);

  const exportVisible = useCallback(() => {
    const csv = isRoster
      ? toCsv(
          // The roster export writes each axis to its own column; one combined cell would force the
          // receiver to parse it again.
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
      : listedOrders
      ? toCsv(
          [
            t('export.order'),
            t('export.origin'),
            t('export.destination'),
            t('export.payload'),
            t('orderList.priority'),
            t('export.prioritySetBy'),
            t('export.destinationBefore'),
            t('orderList.cancelRefused'),
            t('export.cancelRefusedAt'),
            t('orderList.cancelling'),
            t('export.cancelWaitsRobots'),
          ],
          listedOrders.map((o) => {
            const level = priorityLevel(o.priority);
            return [
              o.external_id,
              o.origin,
              o.destination,
              o.payload_type,
              level === null ? String(o.priority) : t(`orderList.level.${level}`),
              t(`orderList.by.${o.priority_by ?? 'order'}`),
              o.destination_changed_from ?? '',
              o.cancel_refusal ? cancelRefusedWhy(t, o.cancel_refusal.reason) : '',
              o.cancel_refusal ? formatDateTime(o.cancel_refusal.at_ms) : '',
              o.cancel_waits_for ? heldCause(t, o.cancel_waits_for.cause) : '',
              o.cancel_waits_for ? cancelWaitsRobots(o.cancel_waits_for, robotName) : '',
            ];
          }),
        )
      : toCsv(
          [t('export.time'), t('export.kind'), t('export.robot'), t('export.detail')],
          events.map((e) => [
            timeOf(e.sim_time_ms, recordedWallMs(e)),
            eventHeadline(t, e),
            e.robot_id ? (robotName(e.robot_id) ?? e.robot_id.slice(0, 8)) : '',
            eventDetail(t, e, robotName) ?? '',
          ]),
        );
    downloadCsv(`probe-${isRoster ? 'roster' : orderCell ? `orders-${orderCell}` : filter}.csv`, csv);
    closeMenu();
  }, [isRoster, robots, listedOrders, orderCell, events, filter, t, timeOf, robotName, closeMenu]);

  const menuItems = useMemo(() => {
    const items: Array<{ key: MenuKey; onClick: () => void; disabled?: boolean }> = [];
    // On the alarm tab the primary button already does this; no duplicate on the same screen.
    if (filter !== 'alarm' && unreadAlarms > 0) {
      items.push({ key: 'markAllRead', onClick: () => { onAcknowledge(); closeMenu(); } });
    }
    items.push({
      key: 'exportVisible',
      onClick: exportVisible,
      disabled: (isRoster ? robots : (listedOrders ?? events)).length === 0,
    });
    // The roster and the orders are current state the server resends every tick, not something to clear.
    if (!isRoster && !listedOrders && onClear) {
      items.push({
        key: 'clearFeed',
        onClick: () => { onClear(); closeMenu(); },
        disabled: allEvents.length === 0,
      });
    }
    return items;
  }, [filter, unreadAlarms, isRoster, robots, listedOrders, events, allEvents.length, onAcknowledge, onClear, exportVisible, closeMenu]);

  // Collapsed panel: the map takes the space. The vertical rail keeps showing the alarm badge
  // and whether rewind is active, so collapsing hides no signal.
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
    // A named region: the monitoring screen has another robot list (the initial pose panel), and
    // without a name an empty state could not be attributed to its list.
    <Stack
      component="section"
      aria-label={t('ops.title')}
      sx={{ height: '100%', minHeight: 0 }}
    >
      {/* Head */}
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        spacing={1}
        sx={{ px: 2, pt: 1.75, pb: 1.25, flex: 'none' }}
      >
        <Typography sx={{ fontSize: fs.panelTitle, fontWeight: 700 }}>{t('ops.title')}</Typography>
        {/*
         * Nothing is shown while live: the status bar already states the connection, and naming the
         * default state is noise. Only during rewind does it say when the values are from.
         */}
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

      {/* Filter chips */}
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
          // The alarm chip counts unread alarms; the order chip counts held missions, which wait on a
          // person. Anywhere else a badge would blur what is counted.
          if (key === 'alarm' && unreadAlarms > 0) {
            return (
              <Badge key={key} badgeContent={unreadAlarms} color="error" overlap="circular">
                {chip}
              </Badge>
            );
          }
          if (key === 'order' && waiting !== null && waiting > 0) {
            return (
              <Badge key={key} badgeContent={waiting} color="warning" overlap="circular" data-held-badge>
                {chip}
              </Badge>
            );
          }
          return <Box key={key}>{chip}</Box>;
        })}
      </Stack>

      {/* Stat row; every cell is a filter (clickable, with selection highlight). */}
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
            known={countsKnown}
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

      {/*
       * Hidden-ahead banner, only during rewind when events exist after the playhead. Without it a
       * shorter feed would read as "events vanished".
       */}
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
            border: `1px dashed ${alpha(REWIND_ACCENT, 0.5)}`,
            bgcolor: alpha(REWIND_ACCENT, 0.08),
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

      {/*
       * Feed: roster for robots, standing alarms for "active", open orders for "assigned" and
       * "unassigned", otherwise the timeline. It takes focus
       * itself so a keyboard can scroll it when what it lists holds nothing to focus. A group, not a
       * region: the panel around it is already the landmark.
       */}
      <Box
        role="group"
        aria-label={t('ops.feed')}
        tabIndex={0}
        sx={{
          flex: 1,
          minHeight: 0,
          overflowY: 'auto',
          px: 2,
          py: 1.5,
          '&:focus-visible': { outline: '2px solid', outlineColor: 'primary.main', outlineOffset: -2 },
        }}
      >
        {isRoster ? (
          <RobotRoster
            robots={robots}
            selectedRobotId={selectedRobotId}
            onSelectRobot={onSelectRobot}
            heldRobots={heldRobots}
            alarms={activeAlarms}
            onOpenHeld={openHeldOrders}
          />
        ) : isHeld ? (
          <HeldList
            held={held ?? []}
            nowMs={nowMs}
            wallNowMs={wallNowMs}
            robotName={robotName}
            selectedRobotId={selectedRobotId}
            onSelectRobot={onSelectRobot}
            onResume={onResumeHeld ?? (() => Promise.resolve())}
            onSettle={onSettleHeld ?? (() => Promise.resolve())}
            onRedirect={onRedirectHeld ?? (() => Promise.resolve())}
            onEnterPayloadId={onEnterPayloadId ?? (() => Promise.resolve())}
            payloadTypeOf={payloadTypeOf}
            destinationOf={destinationOf}
            changedDestinationOf={changedDestinationOf}
            stepsLeftOf={stepsLeftOf}
            unreadable={unreadable ?? []}
            onSettleUnreadable={onSettleUnreadable ?? (() => Promise.resolve())}
            solutionId={solutionId}
          />
        ) : listedOrders ? (
          <OrderList
            key={orderCell}
            orders={listedOrders}
            waiting={orderCell === 'unassigned'}
            robotName={robotName}
            onChangePriority={onChangePriority}
            holdableOf={holdableOf}
            onHold={onHoldMission}
            blockedReason={rewindAt ? t('orderList.rewindBlocked') : undefined}
          />
        ) : standingShown !== null ? (
          <ActiveAlarmList
            alarms={standingShown}
            allAlarms={activeAlarms}
            robots={allRobots}
            nowMs={nowMs}
            robotName={robotName}
            selectedRobotId={selectedRobotId}
            onSelectRobot={onSelectRobot}
            onSelectDoor={onSelectDoor}
            onOpenHeld={waiting !== null ? openHeldOrders : undefined}
            crashLoops={statusFilter === 'active' ? crashLoops : undefined}
            onOpenCrashLoop={onOpenCrashLoop}
          />
        ) : (
          <>
            <Timeline events={events} robotName={robotName} timeOf={timeOf} />
            {/*
             * "Show more" for today's list (ADR-056): pulls older events of today from the server. It
             * disappears once everything is pulled, and count and list then match.
             */}
            {onLoadMore && moreAvailable && (
              <Box sx={{ display: 'flex', flexDirection: 'column', alignItems: 'center', pt: 1 }}>
                {moreError && (
                  <Typography data-ops-more-failed sx={{ fontSize: fs.help, color: 'probe.errorText', textAlign: 'center' }}>
                    {t('control.loadMoreFailed', { detail: moreError })}
                  </Typography>
                )}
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

      {/*
       * Control bar; the primary action follows the chip. Held rows carry their own acts, so adding an
       * order there would only compete with them.
       */}
      {!isHeld && (
        <Stack
          direction="row"
          alignItems="center"
          spacing={1}
          sx={{ px: 2, py: 1.25, borderTop: '1px solid', borderColor: 'divider', flex: 'none' }}
        >
          {/* Disabled buttons receive no pointer events, so the wrapping `span` carries the tooltip. */}
          {/* At the panel's bottom a downward tooltip would leave the window, so it opens upward. */}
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
      )}
    </Stack>
  );
}

/**
 * Standing active alarm list (ADR-054), drawn by the alarm tab's "active" filter.
 *
 * The point is the **different data source**: critical / warning / info filter transient timeline
 * events by severity ("what happened"), while this list shows `FleetUpdate.alarms` (robot faults
 * that stay until resolved: "what is on now").
 *
 * No acknowledgement: there is no confirm button and no X. An alarm leaves by itself in the next
 * frame once its condition clears. Clicking a row selects that robot (map and roster follow), or,
 * for a door, picks the door and opens its popup, or, for the fleet's unreadable orders, opens the
 * held list where they are settled.
 */
function ActiveAlarmList({
  alarms,
  allAlarms,
  robots,
  nowMs,
  robotName,
  selectedRobotId,
  onSelectRobot,
  onSelectDoor,
  onOpenHeld,
  crashLoops,
  onOpenCrashLoop,
}: {
  alarms: AlarmLive[];
  /** Every standing alarm, where `alarms` may be one severity of them. */
  allAlarms: AlarmLive[];
  robots: Robot[];
  nowMs: number | null;
  robotName: (robotId: string) => string | null;
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
  onSelectDoor?: (doorId: string) => void;
  onOpenHeld?: () => void;
  crashLoops?: CrashLoopRead;
  onOpenCrashLoop?: (installId: string) => void;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  // The Solution server's part shows when it has something to say: a crash loop, or no answer.
  const software =
    crashLoops && (crashLoops.status === 'unknown' || (crashLoops.status === 'known' && crashLoops.installs.length > 0))
      ? crashLoops
      : null;

  // Order: highest grade first, then oldest first (earlier raised on top within a grade).
  const sorted = useMemo(
    () =>
      [...alarms].sort(
        (a, b) => alarmGradeRank(b.grade) - alarmGradeRank(a.grade) || a.raised_at_ms - b.raised_at_ms,
      ),
    [alarms],
  );
  const entries = useMemo(() => groupAlarmQueues(sorted, robotName), [sorted, robotName]);

  if (sorted.length === 0 && software === null) {
    return (
      <EmptyState variant="line" title={t('alarm.empty.title')} />
    );
  }

  const fleetList = (
    <Stack spacing={0.75} role="list" aria-label={software ? t('alarm.software.fleetSource') : t('stats.active')}>
      {entries.map((entry, i) => {
        if (entry.queue) {
          return (
            <AlarmQueueRow
              key={entry.queue.key}
              queue={entry.queue}
              robots={robots}
              alarms={allAlarms}
              nowMs={nowMs}
              robotName={robotName}
              selectedRobotId={selectedRobotId}
              onPickRobot={onSelectRobot}
            />
          );
        }
        const { alarm } = entry;
        const mark = alarmGradeMark(alarm.grade);
        const color = mark ? theme.palette[mark.tone].main : theme.palette.text.disabled;
        const selected = alarm.source === selectedRobotId;
        const name = alarmSubject(t, alarm, robotName);
        const pick = () =>
          alarm.code === DOOR_LEFT_OPEN_CODE && onSelectDoor
            ? onSelectDoor(alarm.source)
            : alarm.code === UNREADABLE_ORDERS_CODE && onOpenHeld
              ? onOpenHeld()
              : onSelectRobot(selected ? null : alarm.source);
        return (
          <Stack
            key={`${alarm.code}@${alarm.source}@${i}`}
            role="listitem"
            spacing={0.5}
            tabIndex={0}
            onClick={pick}
            onKeyDown={(e) => {
              if (e.target !== e.currentTarget) return;
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                pick();
              }
            }}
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
            {/* Top line: grade, robot, whether someone must go (recovery), elapsed time */}
            <Stack direction="row" spacing={0.75} alignItems="center" sx={{ minWidth: 0 }}>
              {/* What a robot's alarm is about rides on the grade's tooltip, not the row. */}
              <AlarmGradeChip
                grade={alarm.grade}
                tip={alarm.category ? t(`alarm.category.${alarm.category}`, { defaultValue: alarm.category }) : ''}
              />
              <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 600, minWidth: 0 }}>
                {name}
              </Typography>
              {/*
               * Recovery calls for action, so it is drawn distinctly: Manual = outlined pill (catches the
               * eye), Auto = quiet grey text, None = nothing.
               */}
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
            {/* Bottom line: the human-readable reason */}
            <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
              {standingAlarmSentence(t, alarm, robotName)}
            </Typography>
          </Stack>
        );
      })}
    </Stack>
  );

  if (software === null) return fleetList;

  // Each part is headed by where it comes from, so a crash loop never reads as one of the fleet's own.
  return (
    <Stack spacing={1.5}>
      <CrashLoopSection read={software} onOpen={onOpenCrashLoop} />
      <Stack spacing={0.75}>
        <SourceHeading>{t('alarm.software.fleetSource')}</SourceHeading>
        {sorted.length > 0 ? fleetList : <EmptyState variant="line" title={t('alarm.empty.title')} />}
      </Stack>
    </Stack>
  );
}

function SourceHeading({ children }: { children: ReactNode }) {
  return (
    <Typography component="h3" sx={{ fontSize: fs.help, fontWeight: 700, color: 'probe.textFaint' }}>
      {children}
    </Typography>
  );
}

/**
 * The Solution server's crash-looping installs, one row each, or why they are unknown.
 *
 * A row has no acknowledge or clear: it leaves when its install leaves the state. Pressing it opens
 * the install screen, where "Start" runs the program again.
 */
function CrashLoopSection({
  read,
  onOpen,
}: {
  read: CrashLoopRead;
  onOpen?: (installId: string) => void;
}) {
  const { t } = useTranslation(['fleet', 'solution']);
  const theme = useTheme();
  const color = theme.palette.error.main;
  const source = t('alarm.software.source');

  return (
    <Stack spacing={0.75} data-crash-loops>
      <SourceHeading>{source}</SourceHeading>
      {read.status !== 'known' ? (
        <Typography data-crash-loops-unknown sx={{ fontSize: fs.help, color: 'text.secondary' }}>
          {t('alarm.software.unknown')}
        </Typography>
      ) : (
        <Stack spacing={0.75} role="list" aria-label={source}>
          {read.installs.map((row) => {
            const open = () => onOpen?.(row.id);
            return (
              <Stack
                key={row.id}
                role="listitem"
                data-crash-loop={row.id}
                spacing={0.5}
                tabIndex={0}
                onClick={open}
                onKeyDown={(e) => {
                  if (e.target !== e.currentTarget) return;
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    open();
                  }
                }}
                sx={{
                  px: 1.25,
                  py: 1,
                  borderRadius: 2,
                  cursor: 'pointer',
                  border: '1px solid',
                  borderColor: 'divider',
                  bgcolor: alpha(color, 0.06),
                  '&:hover': { bgcolor: 'action.hover' },
                }}
              >
                {/* Top line: the state by word and glyph, then where it runs */}
                <Stack direction="row" spacing={0.75} alignItems="center" sx={{ minWidth: 0 }}>
                  <Box
                    component="span"
                    sx={{
                      flex: 'none',
                      px: 0.75,
                      height: 18,
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 0.4,
                      borderRadius: 1,
                      fontSize: fs.badge,
                      fontWeight: 700,
                      color,
                      border: `1px solid ${color}`,
                    }}
                  >
                    <CrashLoopIcon sx={{ fontSize: 12 }} />
                    {t('solution:software.states.CrashLoop')}
                  </Box>
                  <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 600, minWidth: 0 }}>
                    {row.robot ? `${row.host} · ${row.robot}` : row.host}
                  </Typography>
                </Stack>
                <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
                  {t('alarm.software.crashLoop', { package: row.packageName, version: row.version })}
                </Typography>
              </Stack>
            );
          })}
        </Stack>
      )}
    </Stack>
  );
}

function StatBox({
  stat,
  known,
  dense,
  active,
  onClick,
}: {
  stat: Stat;
  known: boolean;
  dense: boolean;
  active: boolean;
  onClick?: () => void;
}) {
  const theme = useTheme();
  const color = !known
    ? theme.palette.text.disabled
    : stat.tone === 'error'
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
      {...buttonProps(onClick)}
      aria-pressed={onClick ? active : undefined}
      data-stat={stat.key}
      sx={{
        ...FOCUS_RING,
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
        {known ? stat.value : '—'}
      </Typography>
      {/* Secondary, not faint: the tiles sit on a tinted ground where the faint grey falls short of 4.5:1. */}
      <Typography noWrap sx={{ fontSize: fs.badge, color: 'text.secondary', maxWidth: '100%' }}>
        {stat.label}
      </Typography>
    </Box>
  );
}

/** Timeline icon by lane (and by severity for alarms). */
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

/** Detects a UUID, which carries no information when shown as is. */
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function Timeline({
  events,
  robotName,
  timeOf,
}: {
  events: FleetEvent[];
  /** Runtime robot_id to display name (serial); null when unresolved, since UUIDs are never shown. */
  robotName: (robotId: string) => string | null;
  /** Formats a sim time for display (local wall time when known); a recorded wall time wins. */
  timeOf: (simMs: number, recordedWall?: number | null) => string;
}) {
  const { t } = useTranslation('fleet');
  const keys = useMemo(() => eventRowKeys(events), [events]);
  if (events.length === 0) {
    return (
      <EmptyState variant="line" title={t('empty.timelineTitle')} />
    );
  }
  return (
    <Box>
      {events.map((event, index) => (
        <TimelineRow
          key={keys[index]}
          event={event}
          who={event.robot_id ? robotName(event.robot_id) : null}
          detail={eventDetail(t, event, robotName)}
          time={timeOf(event.sim_time_ms, recordedWallMs(event))}
          last={index === events.length - 1}
        />
      ))}
    </Box>
  );
}

/** One timeline row, drawn again only when its event, name or time label changes. */
const TimelineRow = memo(function TimelineRow({
  event,
  who,
  detail,
  time,
  last,
}: {
  event: FleetEvent;
  who: string | null;
  /** The event's detail line in the viewer's language (`eventDetail`). */
  detail: string | null;
  time: string;
  last: boolean;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const { icon, tone } = laneIcon(event);
  const color = theme.palette[tone].main;
  // Row grammar: line 1 = "what · who", line 2 = details. A UUID says nothing about which robot
  // it is, so only names that resolve are shown, and a UUID detail (task or mission id) is dropped;
  // only human-readable values remain (mission names, task content, zones, alarm text).
  const what = eventHeadline(t, event);
  const headline = [what, who].filter(Boolean).join(' · ');
  // Who did it is what these records are read for; an account's id is not shown for a name.
  const byPerson = event.kind === 'RobotPoseSent' || event.kind.startsWith('Estop');
  const person = useUserName(byPerson ? (event.params?.by ?? null) : null);
  const name = person === null ? t('popup.unknownUser') : person;
  const said = event.kind.startsWith('Estop')
    ? [detail, name ?? (event.params?.actor ? stopActor(t, event.params.actor) : null)].filter(Boolean).join(' · ')
    : (name ?? detail);
  const extra = said && !UUID_RE.test(said) ? said : null;
  // The server's own line may say more than the reason it is worded from.
  const full = extra && event.end_reason && event.detail && event.detail !== extra ? `${extra}\n${event.detail}` : extra;
  return (
    <Stack direction="row" spacing={1.25}>
      {/* Rail: icon badge plus connecting line */}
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
            {time}
          </Typography>
        </Stack>
        {extra && (
          // Details are **smaller and lighter** than the title; packed tightly the two lines would read as
          // one block. Size and tone create the hierarchy.
          <Typography
            noWrap
            title={full ?? undefined}
            sx={{ fontSize: fs.help, fontWeight: 400, color: 'text.secondary', mt: 0.5 }}
          >
            {extra}
          </Typography>
        )}
      </Box>
    </Stack>
  );
});

/**
 * Operating mode tag: **text carries the meaning, color assists.** Color alone is lost to color
 * blindness and greyscale print (WCAG 1.4.1). Unknown has no color, so the dashed outline doubles
 * as the non-color cue.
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
          ? { bgcolor: color, color: 'common.white' }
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
  heldRobots,
  alarms,
  onOpenHeld,
}: {
  robots: Robot[];
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
  /** Robots locked by a held mission (TASK-169). */
  heldRobots: Set<string>;
  /** Standing alarms, where a payload mismatch is read from. */
  alarms: AlarmLive[];
  onOpenHeld: () => void;
}) {
  const { t } = useTranslation('fleet');
  if (robots.length === 0) {
    return (
      <EmptyState variant="line" title={t('empty.rosterTitle')} />
    );
  }
  // The list's one tab stop: the selected robot, or the first.
  const tabStop = robots.some((r) => r.robotId === selectedRobotId) ? selectedRobotId : robots[0].robotId;
  return (
    <Box role="listbox" aria-label={t('filter.robot')} onKeyDown={(e) => moveFocusInList(e, 'option')}>
      {robots.map((robot) => {
        // A payload hold already says the robot carries something, and is the one to act on.
        const held = heldRobots.has(robot.robotId);
        return (
          <RosterRow
            key={robot.robotId}
            robotId={robot.robotId}
            label={robot.serialNumber ?? robot.robotId.slice(0, 8)}
            status={robot.status}
            battery={robot.battery === null ? null : Math.round(robot.battery * 100)}
            mode={robot.mode}
            runState={robot.runState}
            paused={robot.paused}
            selfChecking={isSelfChecking(robot)}
            held={held}
            payload={held ? null : payloadMark(robotPayload(robot, alarms))}
            selected={robot.robotId === selectedRobotId}
            tabStop={robot.robotId === tabStop}
            onSelectRobot={onSelectRobot}
            onOpenHeld={onOpenHeld}
          />
        );
      })}
    </Box>
  );
}

/**
 * One roster row. It takes only what it draws, so a frame that moves a robot or changes its battery
 * by less than a percent leaves the row as it was.
 */
const RosterRow = memo(function RosterRow({
  robotId,
  label,
  status,
  battery,
  mode,
  runState,
  paused,
  selfChecking,
  held,
  payload,
  selected,
  tabStop,
  onSelectRobot,
  onOpenHeld,
}: {
  robotId: string;
  label: string;
  status: RobotStatus | null;
  /** Battery percent, rounded as drawn; null = unknown. */
  battery: number | null;
  mode: string | null;
  runState: string | undefined;
  paused: boolean | undefined;
  selfChecking: boolean;
  held: boolean;
  payload: ReturnType<typeof payloadMark>;
  selected: boolean;
  /** Whether Tab lands on this row; the list's arrow keys move among the rest. */
  tabStop: boolean;
  onSelectRobot: (robotId: string | null) => void;
  onOpenHeld: () => void;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const pick = () => onSelectRobot(selected ? null : robotId);
  // Second line: the run state and pause the robot **reports itself**. A different axis from the
  // status chip, which is Fleet's roster classification (including the charging cycle). `undefined`
  // is a segment recorded before the axis split, with nothing to say.
  const run = runState === undefined ? null : t(`runState.${runState}`, { defaultValue: runState });
  const runStateLabel = run === null ? '—' : paused === true ? `${run} · ${t('runState.paused')}` : run;
  const tone = status ? (STATUS_TONE[status] ?? 'disabled') : 'disabled';
  // The mode mark appears only for frames recorded after the axis split; an old segment's `mode`
  // mixes in activity and would make the tag lie.
  const mark = modeIsTrustworthy(runState) ? modeMark(mode) : null;
  const markColor = mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);
  const dotColor =
    tone === 'disabled' ? theme.palette.text.disabled : theme.palette[tone].main;
  const batteryColor =
    battery === null || battery >= 40
      ? theme.palette.success.main
      : battery >= 20
        ? theme.palette.warning.main
        : theme.palette.error.main;
  return (
    <Stack
      // The roster picks which robot is being looked at, so role / aria-selected keep the selection
      // in the accessibility tree, not only in styling.
      role="option"
      aria-selected={selected}
      tabIndex={tabStop ? 0 : -1}
      direction="row"
      spacing={1.25}
      alignItems="center"
      onClick={pick}
      onKeyDown={(e) => activateOnKey(e, pick)}
      sx={{
        ...FOCUS_RING,
        px: 1,
        py: 1.25,
        mb: 0.25,
        borderRadius: 2,
        cursor: 'pointer',
        bgcolor: selected ? alpha(theme.palette.primary.main, 0.1) : 'transparent',
        border: '1px solid',
        borderColor: selected ? 'primary.main' : 'transparent',
        // Left 3px stripe, where a scanning eye lands first. An inset shadow rather than a background
        // because the selection highlight already uses the background.
        boxShadow: markColor ? `inset 3px 0 0 0 ${markColor}` : 'none',
        '&:hover': { bgcolor: selected ? undefined : 'action.hover' },
      }}
    >
      <Box sx={{ width: 8, height: 8, borderRadius: '50%', bgcolor: dotColor, flex: 'none' }} />
      <Stack sx={{ flex: 1, minWidth: 0 }}>
        {/*
         * The mode tag sits beside the id, not the status chip: mode says who is in control rather than
         * what the robot is doing, so it belongs with identity, and grouping it with the chip and battery
         * would make the three marks crowd each other at narrow widths.
         */}
        <Stack direction="row" spacing={0.75} alignItems="center" sx={{ minWidth: 0 }}>
          <Typography noWrap sx={{ fontSize: fs.body, fontWeight: 600 }}>
            {label}
          </Typography>
          {mark && <ModeTag mark={mark} color={markColor} />}
          {payload && <PayloadChip mark={payload} />}
          {/*
           * The first place someone asking "why does it take no work" looks. Whether it takes
           * work is still the status chip's and the alarms' to say.
           */}
          {selfChecking && (
            <RosterChip
              icon={ClockIcon}
              label={t('selfCheck.chip')}
              title={t('selfCheck.chipTip')}
              data-roster-self-check=""
            />
          )}
          {/*
           * A pointer's shortcut to the held list, not a button: a control inside the row's option
           * would nest one control in another. The keyboard reaches the same list from the robot's
           * popup and the strip's held cell.
           */}
          {held && (
            <Tooltip title={t('held.view')}>
              <Box
                component="span"
                data-roster-held
                onClick={(e) => {
                  e.stopPropagation();
                  onOpenHeld();
                }}
                sx={{
                  flex: 'none',
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 0.375,
                  px: 0.625,
                  height: 17,
                  borderRadius: 0.75,
                  fontSize: fs.badge,
                  fontWeight: 700,
                  whiteSpace: 'nowrap',
                  cursor: 'pointer',
                  color: 'warning.dark',
                  border: '1px solid',
                  borderColor: 'warning.main',
                }}
              >
                <PackageIcon sx={{ fontSize: 11 }} />
                {t('held.lock')}
              </Box>
            </Tooltip>
          )}
        </Stack>
        <Typography noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
          {runStateLabel}
        </Typography>
      </Stack>
      <Chip
        label={status ? t(`status.${status}`) : t('status.unknown')}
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
});
