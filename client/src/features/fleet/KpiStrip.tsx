import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { Box, Stack, Tooltip, Typography } from '@mui/material';
import { alpha, useTheme, type Theme } from '@mui/material/styles';
import {
  BatteryStd as BatteryIcon,
  Cancel as CriticalIcon,
  History as HistoryIcon,
  Info as InfoIcon,
  Inventory2 as PackageIcon,
  NotificationsActive as BellIcon,
  Warning as WarningIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { fs } from '../../theme/tokens';
import { REWIND_ACCENT } from './fleetRewind';
import { batteryTone, type Severity } from './fleetSlice';
import type { FleetKpi, Ratio, StripAlarm } from './fleetKpi';
import type { TimelineThroughput } from './fleetTypes';
import { eventDetail } from './alarmText';

/** Interval in ms before the next alarm when several rotate. */
const ROTATE_MS = 4000;

/** `t` of the `fleet` namespace; keys narrowed to literals so typos fail to compile. */
type FleetT = ReturnType<typeof useTranslation<'fleet'>>['t'];

const SEVERITY_ICON: Record<Severity, ReactNode> = {
  critical: <CriticalIcon sx={{ fontSize: 16 }} />,
  warning: <WarningIcon sx={{ fontSize: 16 }} />,
  info: <InfoIcon sx={{ fontSize: 16 }} />,
};

export interface KpiStripProps {
  kpi: FleetKpi;
  /** Today's (calendar day) completions, a server-aggregated time-window KPI; omitted during rewind. */
  throughput?: TimelineThroughput | null;
  /** Standing critical alarms that take over the strip, newest first; empty shows the KPIs. */
  alarms: StripAlarm[];
  /** Rewind playhead label; null when live. */
  rewindAt?: string | null;
  /** Formats a sim time for display (local wall time when known). */
  timeOf: (simMs: number) => string;
  robotName: (robotId: string) => string | null;
  /**
   * Held missions waiting on a person (TASK-169): how many and the longest wait in minutes, and how
   * many orders this fleet cannot read, which wait on a person too. Live only; `null` leaves the cell
   * out.
   */
  held?: HeldSummary | null;
  /** Opens the held list in the operations panel. */
  onOpenHeld?: () => void;
  /**
   * Picks a robot a cell names (lowest battery, stalled) on the map. A cell that counts several
   * passes them all; the caller moves on to the next one on each press.
   */
  onPickRobot?: (candidates: readonly string[]) => void;
}

/**
 * Header KPI and alarm strip of the monitoring view.
 *
 * Only metrics no other surface already states appear here; per-status robot counts, the robot
 * total and connection state are shown elsewhere.
 *
 * Alarms push the KPIs aside and take their place: the metrics are always true, but an alarm needs
 * attention now. Once the alarms clear the strip returns to the KPIs by itself.
 */
export default function KpiStrip({
  kpi,
  throughput = null,
  alarms,
  rewindAt = null,
  timeOf,
  robotName,
  held = null,
  onOpenHeld,
  onPickRobot,
}: KpiStripProps) {
  const theme = useTheme();
  const { t } = useTranslation('fleet');
  const severity = alarms[0]?.severity ?? null;

  const severityColor =
    severity === 'critical'
      ? theme.palette.error.main
      : severity === 'warning'
        ? theme.palette.probe.fillWarning
        : theme.palette.primary.main;

  const cells = useMemo(() => {
    const base = kpiCells(kpi, theme, t, onPickRobot);
    // Throughput is the server's "today" aggregate, a different axis from replayed frames, so the
    // card is shown only when live to avoid mixing past and today.
    if (!rewindAt && throughput) {
      base.push(throughputCell(throughput, theme, t));
    }
    if (!rewindAt && held) {
      // Waiting on a person, it leads the strip, where a narrow window never clips it; at zero it
      // stays quietly at the end.
      const cell = heldCell(held, theme, t, onOpenHeld);
      if (cell.hot) base.unshift(cell);
      else base.push(cell);
    }
    return base;
  }, [kpi, throughput, rewindAt, held, onOpenHeld, onPickRobot, theme, t]);

  return (
    <Stack
      data-kpi-strip
      data-strip-mode={alarms.length === 0 ? 'kpi' : alarms.length === 1 ? 'alarm' : 'alarmMulti'}
      direction="row"
      alignItems="stretch"
      sx={{
        ml: 'auto',
        height: 46,
        maxWidth: '100%',
        borderRadius: '9px',
        overflow: 'hidden',
        boxSizing: 'border-box',
        border: '1px solid',
        ...(severity
          ? {
              // Alarm text varies in length and must be able to shrink; KPI cells are fixed-width, so shrinking
              // would clip the numbers.
              width: alarms.length > 1 ? 600 : 520,
              minWidth: 220,
              flex: '0 1 auto',
              borderColor: alpha(severityColor, 0.4),
              bgcolor: alpha(severityColor, 0.06),
              boxShadow: `inset 3px 0 0 ${severityColor}`,
            }
          : {
              // The strip shrinks to the room left in the header instead of widening the page. Cells
              // that do not fit wrap to a second line, which the fixed height and overflow hide, so a
              // narrow window drops whole cells from the end rather than clipping one in half.
              flex: '0 1 auto',
              minWidth: 0,
              flexWrap: 'wrap',
              alignContent: 'flex-start',
              borderColor: 'divider',
              bgcolor: 'background.paper',
            }),
      }}
    >
      {/* During rewind the strip shows values of that moment; without saying so they would read as now. */}
      {rewindAt && (
        <Stack
          direction="row"
          alignItems="center"
          spacing={0.6}
          sx={{
            px: 1.4,
            flex: 'none',
            color: 'probe.fillWarning',
            bgcolor: alpha(REWIND_ACCENT, 0.1),
            borderRight: `1px dashed ${alpha(REWIND_ACCENT, 0.5)}`,
            fontSize: fs.badge,
            fontWeight: 700,
            whiteSpace: 'nowrap',
            fontVariantNumeric: 'tabular-nums',
          }}
        >
          <HistoryIcon sx={{ fontSize: 12 }} />
          <span>{t('strip.asOf', { time: rewindAt })}</span>
        </Stack>
      )}

      {alarms.length === 0 ? (
        cells.map((cell, i) => <KpiCell key={cell.key} cell={cell} first={i === 0} />)
      ) : (
        <AlarmOccupancy
          // A new alarm restarts the rotation; what just happened must not wait at the back.
          key={alarms[0].key}
          alarms={alarms}
          color={severityColor}
          timeOf={timeOf}
          robotName={robotName}
        />
      )}
    </Stack>
  );
}

interface Cell {
  key: string;
  label: string;
  value: string;
  unit: string;
  sub: string;
  color: string;
  /** 0 to 100; null draws no track (the metric is not a ratio). */
  bar: number | null;
  icon?: ReactNode;
  /** Something waits on a person: the cell stands out (tint and underline, with its icon and words). */
  hot?: boolean;
  /** Opens where the number is handled; the cell then says so in its tooltip. */
  onClick?: () => void;
  tip?: string;
}

const pct = (r: Ratio) => Math.round(r.ratio * 100);

function kpiCells(
  kpi: FleetKpi,
  theme: Theme,
  t: FleetT,
  onPickRobot: ((candidates: readonly string[]) => void) | undefined,
): Cell[] {
  const dash = '—';
  const battery = kpi.lowestBattery === null ? null : Math.round(kpi.lowestBattery.value * 100);
  // The value is text, so orange and red take the text tokens: full-strength orange is 2.7:1 on white.
  const batteryTint = batteryTone(battery);
  const batteryColor =
    batteryTint === 'warning'
      ? theme.palette.probe.warningText
      : batteryTint === 'error'
        ? theme.palette.probe.errorText
        : theme.palette[batteryTint].main;
  const lowest = kpi.lowestBattery?.robotId ?? null;
  const stalled = kpi.stalled.length;
  // A cell that names a robot leads to it; one that counts none has nothing to pick.
  const pick = (candidates: readonly string[]) =>
    onPickRobot && candidates.length > 0 ? () => onPickRobot(candidates) : undefined;

  return [
    {
      key: 'utilization',
      label: t('strip.utilization'),
      value: kpi.utilization ? String(pct(kpi.utilization)) : dash,
      unit: kpi.utilization ? '%' : '',
      // With disabled robots, explain the denominator (ADR-068): utilization counts available robots,
      // and "2/8" on a ten-robot site would otherwise read as an error.
      sub: kpi.utilization
        ? kpi.offDuty > 0
          ? `${t('strip.utilizationSub', { ...kpi.utilization })} · ${t('strip.offDuty', {
              count: kpi.offDuty,
            })}`
          : t('strip.utilizationSub', { ...kpi.utilization })
        : t('strip.noFleet'),
      color: theme.palette.primary.main,
      bar: kpi.utilization ? pct(kpi.utilization) : null,
    },
    {
      key: 'battery',
      label: t('strip.lowestBattery'),
      value: battery === null ? dash : String(battery),
      unit: battery === null ? '' : '%',
      sub: kpi.lowestBattery?.label ?? t('strip.noReport'),
      color: battery === null ? theme.palette.text.secondary : batteryColor,
      bar: battery,
      icon: <BatteryIcon sx={{ fontSize: 13 }} />,
      onClick: pick(lowest === null ? [] : [lowest]),
      tip: onPickRobot && lowest !== null ? t('strip.pickRobot') : undefined,
    },
    {
      key: 'stalled',
      label: t('strip.stalled'),
      value: String(stalled),
      unit: t('strip.unitRobots'),
      // Stall candidates: in-place work such as lifting or docking also counts.
      sub: stalled > 0 ? t('strip.stalledSub') : t('strip.noStall'),
      color: stalled > 0 ? theme.palette.warning.dark : theme.palette.text.secondary,
      bar: null,
      icon: stalled > 0 ? <WarningIcon sx={{ fontSize: 13 }} /> : undefined,
      onClick: pick(kpi.stalled),
      tip: onPickRobot && stalled > 0 ? t(stalled > 1 ? 'strip.pickNextRobot' : 'strip.pickRobot') : undefined,
    },
    {
      key: 'mission',
      label: t('strip.missionProgress'),
      value: kpi.missionProgress ? String(pct(kpi.missionProgress)) : dash,
      unit: kpi.missionProgress ? '%' : '',
      sub: kpi.missionProgress
        ? t('strip.missionProgressSub', { ...kpi.missionProgress })
        : t('strip.noMission'),
      color: theme.palette.secondary.main,
      bar: kpi.missionProgress ? pct(kpi.missionProgress) : null,
    },
  ];
}

/**
 * Today's completions card, a server-aggregated calendar-day KPI (live only). Main number =
 * completed orders, subtitle = completed missions and tasks. Not a ratio, so no track.
 */
function throughputCell(tp: TimelineThroughput, theme: Theme, t: FleetT): Cell {
  return {
    key: 'throughput',
    label: t('strip.throughput'),
    value: String(tp.completed_orders),
    unit: t('strip.unitOrders'),
    sub: t('strip.throughputSub', {
      missions: tp.completed_missions,
      tasks: tp.completed_tasks,
    }),
    color: theme.palette.success.main,
    bar: null,
  };
}

/** What the held cell counts: held missions with their longest wait, and unreadable orders. */
export interface HeldSummary {
  count: number;
  oldestMin: number | null;
  unreadable: number;
}

/**
 * Held missions and unreadable orders together: a count with the longest wait. A non-zero count
 * stands out and opens the held list; zero stays quiet, with no icon. The longest wait is the held
 * missions' alone, since an unreadable order has no time it stopped; with none held the line names
 * the unreadable orders instead.
 */
function heldCell(held: HeldSummary, theme: Theme, t: FleetT, onOpen: (() => void) | undefined): Cell {
  const total = held.count + held.unreadable;
  const hot = total > 0;
  return {
    key: 'held',
    label: t('held.kpi'),
    value: String(total),
    unit: t('held.kpiUnit'),
    sub:
      held.count > 0 && held.oldestMin !== null
        ? t('held.kpiOldest', { min: held.oldestMin })
        : held.count === 0 && held.unreadable > 0
          ? t('held.unreadable.kpi', { n: held.unreadable })
          : hot
            ? ''
            : t('held.kpiNone'),
    color: hot ? theme.palette.warning.dark : theme.palette.text.secondary,
    bar: null,
    icon: hot ? <PackageIcon sx={{ fontSize: 13 }} /> : undefined,
    hot,
    onClick: onOpen,
    tip: onOpen ? t('held.openInPanel') : undefined,
  };
}

function KpiCell({ cell, first }: { cell: Cell; first: boolean }) {
  const theme = useTheme();
  const warn = theme.palette.warning.dark;
  const body = (
    <Stack
      data-kpi={cell.key}
      data-kpi-hot={cell.hot ? true : undefined}
      justifyContent="center"
      onClick={cell.onClick}
      role={cell.onClick ? 'button' : undefined}
      tabIndex={cell.onClick ? 0 : undefined}
      onKeyDown={
        cell.onClick
          ? (event) => {
              if (event.key !== 'Enter' && event.key !== ' ') return;
              event.preventDefault();
              cell.onClick?.();
            }
          : undefined
      }
      sx={{
        gap: 0.5,
        px: 1.9,
        flex: 'none',
        height: '100%',
        whiteSpace: 'nowrap',
        borderLeft: first ? undefined : '1px solid',
        borderColor: 'divider',
        cursor: cell.onClick ? 'pointer' : 'default',
        // Drawn inside the cell: the strip clips what falls outside it.
        '&:focus-visible': { outline: `2px solid ${theme.palette.primary.main}`, outlineOffset: -2 },
        ...(cell.hot
          ? {
              bgcolor: alpha(warn, theme.palette.mode === 'dark' ? 0.16 : 0.1),
              boxShadow: `inset 0 -2px 0 ${warn}`,
            }
          : {}),
      }}
    >
      <Typography sx={{ fontSize: fs.micro, fontWeight: 700, letterSpacing: '.02em', color: 'probe.textFaint' }}>
        {cell.label}
      </Typography>
      <Stack direction="row" alignItems="baseline" spacing={0.5}>
        {cell.icon && (
          <Box sx={{ display: 'flex', alignSelf: 'center', color: cell.color }}>{cell.icon}</Box>
        )}
        <Typography
          sx={{
            fontSize: fs.kpi,
            fontWeight: 700,
            lineHeight: 1,
            color: cell.color,
            fontVariantNumeric: 'tabular-nums',
          }}
        >
          {cell.value}
        </Typography>
        <Typography sx={{ fontSize: fs.badge, fontWeight: 700, color: cell.color, opacity: 0.75 }}>
          {cell.unit}
        </Typography>
        {/* A robot name can be long; it ends in an ellipsis and the full text is in the tooltip. */}
        <Typography
          noWrap
          title={cell.sub}
          sx={{ fontSize: fs.micro, color: 'text.secondary', ml: 0.4, maxWidth: 160 }}
        >
          {cell.sub}
        </Typography>
      </Stack>
      {cell.bar !== null && (
        <Box sx={{ height: 3, borderRadius: '2px', bgcolor: 'action.hover' }}>
          <Box
            sx={{
              height: '100%',
              borderRadius: '2px',
              width: `${Math.max(2, Math.min(100, cell.bar))}%`,
              bgcolor: cell.color,
            }}
          />
        </Box>
      )}
    </Stack>
  );
  return cell.tip ? <Tooltip title={cell.tip}>{body}</Tooltip> : body;
}

/**
 * Alarm occupancy of the strip; with several alarms it advances every {@link ROTATE_MS}.
 *
 * The rotation index lives here rather than in the parent because the parent swaps this component by
 * `key` when a new alarm arrives, which resets the index to 0 without an effect.
 */
function AlarmOccupancy({
  alarms,
  color,
  timeOf,
  robotName,
}: {
  alarms: StripAlarm[];
  color: string;
  timeOf: (simMs: number) => string;
  robotName: (robotId: string) => string | null;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const [cursor, setCursor] = useState(0);

  useEffect(() => {
    if (alarms.length < 2) return undefined;
    const timer = setInterval(() => setCursor((c) => c + 1), ROTATE_MS);
    return () => clearInterval(timer);
  }, [alarms.length]);

  const current = alarms[cursor % alarms.length];
  const who = current.robotId ? (robotName(current.robotId) ?? current.robotId.slice(0, 8)) : null;
  // Words take the text tokens: the strip's own colour on its tint falls short of 4.5:1.
  const severityText = (severity: string) =>
    severity === 'critical'
      ? theme.palette.probe.errorText
      : severity === 'warning'
        ? theme.palette.probe.warningText
        : theme.palette.mode === 'dark'
          ? theme.palette.primary.main
          : theme.palette.primary.dark;
  const gradeSx =
    current.severity === 'critical'
      ? { color: severityText('critical'), bgcolor: theme.palette.probe.errorBg }
      : current.severity === 'warning'
        ? { color: severityText('warning'), bgcolor: alpha(theme.palette.probe.warningText, 0.1) }
        : { color: severityText(current.severity), bgcolor: alpha(theme.palette.primary.main, 0.1) };

  return (
    <>
      <Stack
        direction="row"
        alignItems="center"
        spacing={0.75}
        sx={{
          pl: 1.6,
          pr: 1.5,
          flex: 'none',
          color: severityText(alarms[0].severity),
          borderRight: '1px solid',
          borderColor: alpha(color, 0.3),
          fontSize: fs.badge,
          fontWeight: 700,
          whiteSpace: 'nowrap',
        }}
      >
        <BellIcon sx={{ fontSize: 13 }} />
        {/* The strip rotates the standing critical alarms; every other alarm is in the panel and the bell. */}
        <span>{t('strip.recentAlarm')}</span>
      </Stack>

      <Stack
        data-strip-alarm={current.key}
        direction="row"
        alignItems="center"
        spacing={1.1}
        sx={{ flex: 1, minWidth: 0, px: 1.75, overflow: 'hidden' }}
      >
        <Box sx={{ display: 'flex', color, flex: 'none' }}>{SEVERITY_ICON[current.severity]}</Box>
        <Box
          sx={{
            display: 'inline-flex',
            alignItems: 'center',
            height: 19,
            px: 1,
            borderRadius: '5px',
            flex: 'none',
            ...gradeSx,
            fontSize: fs.badge,
            fontWeight: 800,
          }}
        >
          {t(`severity.${current.severity}`)}
        </Box>
        <Typography
          sx={{ fontSize: fs.help, fontWeight: 700, color: 'text.secondary', flex: 'none', fontVariantNumeric: 'tabular-nums' }}
        >
          {timeOf(current.simTimeMs)}
        </Typography>
        {/* A site's serials run long; the name gives way with an ellipsis instead of running over the counter. */}
        {who && (
          <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 700, flex: '0 1 auto', minWidth: 0, maxWidth: '50%' }}>
            {who}
          </Typography>
        )}
        <Typography noWrap sx={{ fontSize: fs.caption, color: 'text.secondary', minWidth: 0 }}>
          {eventDetail(t, current, robotName) ?? t(`event.${current.kind}`, { defaultValue: current.kind })}
        </Typography>
      </Stack>

      {alarms.length > 1 && (
        <Stack
          alignItems="flex-end"
          justifyContent="center"
          sx={{ gap: 0.5, px: 1.5, flex: 'none', borderLeft: '1px solid', borderColor: 'divider' }}
        >
          <Stack direction="row" alignItems="center" spacing={0.5}>
            {alarms.map((alarm, i) => (
              <Box
                key={alarm.key}
                sx={{
                  width: 5,
                  height: 5,
                  borderRadius: '50%',
                  bgcolor: i === cursor % alarms.length ? color : 'action.disabled',
                }}
              />
            ))}
          </Stack>
          <Typography sx={{ fontSize: fs.micro, fontWeight: 700, color: 'probe.textFaint', whiteSpace: 'nowrap' }}>
            {t('strip.rotating', { n: alarms.length })}
          </Typography>
        </Stack>
      )}
    </>
  );
}
