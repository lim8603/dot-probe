import { useEffect, useState, type ReactNode } from 'react';
import { Box, Stack, Tooltip, Typography } from '@mui/material';
import { useTheme } from '@mui/material/styles';
import {
  BatteryStd as BatteryIcon,
  GpsFixed as PoseFixedIcon,
  GpsNotFixed as PoseSeedIcon,
  GpsOff as PoseOffIcon,
  Inventory2 as PackageIcon,
  WarningAmber as WarningIcon,
  type SvgIconComponent,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import type { AlarmLive, Robot } from './fleetTypes';
import { ladenSlots, type RobotPayload } from './payloadMemory';
import type { LiveDriveLimits } from './driveLimitsLive';
import SpeedGauge from './SpeedGauge';
import {
  STATUS_TONE,
  alarmGradeMark,
  loadReading,
  modeIsTrustworthy,
  modeMark,
  soloModeMark,
  poseSource,
} from './robotStatus';
import { fs } from '../../theme/tokens';
import { standingAlarmSentence } from './alarmText';

/** A heading in radians as whole degrees, −179 to 180, as a person reads a compass turn. */
function headingDegrees(theta: number): number {
  const deg = Math.round((theta * 180) / Math.PI) % 360;
  return deg > 180 ? deg - 360 : deg <= -180 ? deg + 360 : deg;
}

type SpeedScale = { limit: number | null; ceiling: number | null };

const NO_SCALE: SpeedScale = { limit: null, ceiling: null };

/**
 * The speed limit the robot reports driving by and the top speed its hardware announced, read once
 * per robot and again when its load changes (a load picked or dropped changes the limit). The fleet
 * keeps the limits off the fanout frame, so the gauge asks for them; each is `null` until read, when
 * none is reported, or when the read fails.
 */
function useSpeedScale(
  load: ((signal: AbortSignal) => Promise<LiveDriveLimits>) | undefined,
  readKey: string,
): SpeedScale {
  const [read, setRead] = useState<{ key: string; scale: SpeedScale } | null>(null);
  useEffect(() => {
    if (!load) return;
    const controller = new AbortController();
    load(controller.signal)
      .then((limits) =>
        setRead({
          key: readKey,
          scale: { limit: limits?.axes.speed_mps?.value ?? null, ceiling: limits?.hardware.speed_mps ?? null },
        }),
      )
      .catch(() => {
        if (!controller.signal.aborted) setRead({ key: readKey, scale: NO_SCALE });
      });
    return () => controller.abort();
  }, [load, readKey]);
  // A value read for the previous robot or load is not shown while the next read is on its way.
  return load && read?.key === readKey ? read.scale : NO_SCALE;
}

/**
 * The CSS container a roomy dashboard sits in. Inside it, past {@link ROOMY_PX}, a cell adds a line
 * under its value (where the robot stands, what the alarm says); anywhere else (the popup) the four
 * cells stay one line each.
 */
export const DASHBOARD_CONTAINER = 'robot-dashboard';

/** Width of the dashboard's container from which the cells' second lines fit. */
const ROOMY_PX = 440;

const ROOMY = `@container ${DASHBOARD_CONTAINER} (min-width: ${ROOMY_PX}px)`;

/** Px of one line under a cell's value. */
const DETAIL_LINE_PX = 17;

/**
 * One dashboard cell: a glyph and a short value that names itself ("82%", "Localized", "No alarm"),
 * so the meaning never rests on the colour alone; the tooltip names the cell.
 *
 * With room, the line under the value says more. It always takes `detailLines` lines, written or
 * not, so an alarm coming or going does not change the dashboard's height.
 */
function Gauge({
  icon: Icon,
  iconColor,
  label,
  value,
  valueColor,
  gauge,
  valueData,
  detail = null,
  detailLines = 1,
  detailColor,
  detailData,
}: {
  icon: SvgIconComponent;
  iconColor: string;
  label: string;
  value: ReactNode;
  valueColor?: string;
  gauge: string;
  valueData?: Record<string, string>;
  detail?: string | null;
  detailLines?: number;
  detailColor?: string;
  detailData?: Record<string, string>;
}) {
  return (
    <Tooltip title={label}>
      <Stack direction="row" alignItems="flex-start" spacing={0.75} data-popup-gauge={gauge} sx={{ minWidth: 0 }}>
        <Icon sx={{ fontSize: 18, color: iconColor, flex: 'none', mt: '5px' }} />
        <Box sx={{ minWidth: 0 }}>
          <Typography
            noWrap
            {...valueData}
            sx={{ fontSize: fs.panelTitle, fontWeight: 600, lineHeight: '28px', color: valueColor, minWidth: 0, fontVariantNumeric: 'tabular-nums' }}
          >
            {value}
          </Typography>
          <Typography
            {...detailData}
            sx={{
              display: 'none',
              [ROOMY]: { display: '-webkit-box' },
              WebkitBoxOrient: 'vertical',
              WebkitLineClamp: detailLines,
              overflow: 'hidden',
              height: detailLines * DETAIL_LINE_PX,
              fontSize: fs.caption,
              lineHeight: `${DETAIL_LINE_PX}px`,
              color: detailColor ?? 'text.secondary',
              fontVariantNumeric: 'tabular-nums',
            }}
          >
            {detail}
          </Typography>
        </Box>
      </Stack>
    </Tooltip>
  );
}

/** The load cell's words, for a robot whose slots are not counted. */
const LOAD_WORDS = {
  aboard: 'popup.loadAboard',
  empty: 'popup.loadEmpty',
  handling: 'popup.loadHandling',
  unknown: 'popup.loadUnknown',
} as const;

/**
 * A robot's dashboard row, read like a car's: the speed half-dial, then battery, localization, load
 * and alarm as four cells. The robot's popup and the navigation mode show the same row, so a person
 * reads a robot the same way whether they picked it or follow it.
 */
export function RobotDashboard({
  robot,
  alarm = null,
  robotName,
  payload = null,
  loadDriveLimits,
}: {
  robot: Robot;
  /** The robot's highest-grade active alarm. */
  alarm?: AlarmLive | null;
  /** Names a robot the alarm's sentence speaks of by id. */
  robotName: (robotId: string) => string | null;
  /** What the fleet remembers aboard; the load cell reads it before the robot's own report. */
  payload?: RobotPayload | null;
  /** Reads the limits the robot drives by, which scale the gauge; without it the gauge has no scale. */
  loadDriveLimits?: (signal: AbortSignal) => Promise<LiveDriveLimits>;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  // A payload picked or dropped, or an alarm grade raised or cleared, changes the limit: read again.
  const speedScale = useSpeedScale(
    loadDriveLimits,
    [
      ...[robot.robotId, robot.payloadAboard, robot.load, robot.carrying, alarm?.grade].map(String),
      ...(robot.deck ?? []).map((slot) => `${slot.carrying} ${slot.payload_type}`),
    ].join(':'),
  );
  const battery = robot.battery === null ? null : Math.round(robot.battery * 100);
  const batteryColor =
    battery === null
      ? theme.palette.text.disabled
      : battery >= 40
        ? theme.palette.success.main
        : battery >= 20
          ? theme.palette.warning.main
          : theme.palette.error.main;
  const alarmMark = alarm ? alarmGradeMark(alarm.grade) : null;
  const alarmColor = alarmMark ? theme.palette[alarmMark.tone].main : theme.palette.text.secondary;
  // The grade's word takes the text tokens: orange and red at full strength fall short of 4.5:1 on white.
  const alarmText = !alarmMark
    ? theme.palette.text.secondary
    : alarmMark.tone === 'error'
      ? theme.palette.probe.errorText
      : theme.palette.probe.warningText;
  const pose = poseSource(robot);
  const PoseIcon = pose === 'localized' ? PoseFixedIcon : pose === 'seed' ? PoseSeedIcon : PoseOffIcon;
  // The alarm in words: under its cell where there is room, in the cell's tooltip where there is not.
  const sentence = alarm ? standingAlarmSentence(t, alarm, robotName) : null;
  const mismatch = payload !== null && payload.mismatch !== null;
  const deck = payload?.deck ?? null;
  // Of several slots "handing over" would be a guess: a slot is not known also where it has no sensor.
  const load = deck
    ? deck.laden > 0 || deck.unplaced
      ? 'aboard'
      : deck.unknown > 0
        ? 'unknown'
        : 'empty'
    : loadReading(robot.carrying, payload ? payload.aboard : (robot.payloadAboard ?? robot.load ?? null));
  const slots = ladenSlots(payload);
  // A payload aboard is what a glance looks for, so it alone takes a colour; an empty robot stays faint.
  const loadColor = mismatch
    ? theme.palette.warning.dark
    : load === 'aboard'
      ? theme.palette.secondary.main
      : load === 'empty'
        ? theme.palette.text.disabled
        : theme.palette.text.secondary;
  const where = robot.livePose
    ? t('popup.poseAt', {
        x: robot.livePose.x.toFixed(2),
        y: robot.livePose.y.toFixed(2),
        deg: headingDegrees(robot.livePose.theta),
      })
    : null;

  return (
    <Stack direction="row" alignItems="center" spacing={1.5} sx={{ minWidth: 0, flex: 1 }}>
      <SpeedGauge velocity={robot.velocity} limit={speedScale.limit} ceiling={speedScale.ceiling} />
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: 'repeat(2, minmax(0, 1fr))',
          columnGap: 1.25,
          rowGap: 0.75,
          flex: 1,
          minWidth: 0,
          // With room, the second column takes what is left for the lines under localization and alarm.
          [ROOMY]: { gridTemplateColumns: 'max-content minmax(0, 1fr)', columnGap: 2.5 },
        }}
      >
        <Gauge
          gauge="battery"
          icon={BatteryIcon}
          iconColor={batteryColor}
          label={t('popup.battery')}
          value={battery === null ? '—' : `${battery}%`}
        />
        <Gauge
          gauge="pose"
          icon={PoseIcon}
          iconColor={pose === 'localized' ? theme.palette.success.main : theme.palette.warning.main}
          label={t(`popup.poseTip.${pose}`)}
          value={pose === 'unknown' ? t('popup.poseUnknown') : t(`popup.poseSource.${pose}`)}
          valueData={pose === 'unknown' ? { 'data-pose-unknown': '' } : undefined}
          detail={where}
          detailData={{ 'data-dashboard-pose': '' }}
        />
        <Gauge
          gauge="load"
          icon={mismatch ? WarningIcon : PackageIcon}
          iconColor={loadColor}
          label={
            deck
              ? t('payload.deck.summary', { laden: deck.laden, empty: deck.slots.length - deck.laden - deck.unknown, unknown: deck.unknown })
              : t('payload.title')
          }
          value={
            mismatch
              ? t('payload.mismatchChip')
              : load === null
                ? '—'
                : load === 'aboard' && slots
                  ? t('popup.loadSlots', { slots })
                  : t(LOAD_WORDS[load])
          }
          valueData={{ 'data-load': mismatch ? 'mismatch' : (load ?? 'unknown') }}
          valueColor={mismatch || load === 'aboard' ? loadColor : undefined}
        />
        <Gauge
          gauge="alarm"
          icon={WarningIcon}
          iconColor={alarmColor}
          label={sentence ?? t('popup.alarm')}
          value={alarmMark ? t(alarmMark.labelKey) : alarm ? alarm.grade : t('popup.noAlarm')}
          valueColor={alarmText}
          detail={sentence}
          detailLines={2}
          detailColor={alarmText}
          detailData={{ 'data-dashboard-alarm': '' }}
        />
      </Box>
    </Stack>
  );
}

/**
 * The marks beside a robot's name: "unavailable" when the site took it out of service, its mode
 * when the mode can be trusted and is not automatic, and its status. `onDark` draws them for the
 * popup's dark head; otherwise for a light surface.
 */
export function RobotStateChips({
  robot,
  onDark = false,
  namesAutomatic = false,
  wrap = false,
}: {
  robot: Robot;
  onDark?: boolean;
  /** Names automatic too ({@link soloModeMark}), where this robot is the only one in view. */
  namesAutomatic?: boolean;
  /** Lets the marks run onto a second line on a narrow row instead of pushing the row wider. */
  wrap?: boolean;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const tone = robot.status ? (STATUS_TONE[robot.status] ?? 'disabled') : 'disabled';
  // A "manual" seen in the list must not vanish here; it states the same facts.
  const mark = modeIsTrustworthy(robot.runState) ? (namesAutomatic ? soloModeMark : modeMark)(robot.mode) : null;
  const markColor = mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);
  /**
   * Whether the site keeps this robot enabled (ADR-068); `undefined` = a rewind segment recorded
   * before the field existed, read as enabled. A separate axis from status: a robot disabled mid-task
   * keeps carrying its load, so the mark sits beside the status chip rather than replacing it.
   */
  const inService = robot.enabled !== false;
  const dashed = onDark
    ? { border: '1px dashed', borderColor: 'grey.500', color: 'grey.300' }
    : { border: '1px dashed', borderColor: 'divider', color: 'text.secondary' };
  const outlined = { ...dashed, borderStyle: 'solid' };
  const tag = {
    px: 0.625,
    height: 18,
    lineHeight: '18px',
    borderRadius: 0.75,
    fontSize: fs.badge,
    fontWeight: 700,
    whiteSpace: 'nowrap',
  } as const;
  return (
    <Stack
      direction="row"
      alignItems="center"
      spacing={1}
      useFlexGap
      flexWrap={wrap ? 'wrap' : 'nowrap'}
      data-robot-state-chips
      sx={{ flex: 'none', rowGap: 0.5 }}
    >
      {!inService && (
        <Box component="span" data-robot-unavailable sx={{ ...tag, ...dashed }}>
          {t('override.unavailable')}
        </Box>
      )}
      {mark && (
        <Box
          component="span"
          data-robot-mode={robot.mode ?? undefined}
          sx={{ ...tag, ...(markColor ? { bgcolor: markColor, color: 'common.white' } : mark.normal ? outlined : dashed) }}
        >
          {t(mark.labelKey)}
        </Box>
      )}
      <Box
        sx={{
          px: 0.9,
          height: 20,
          display: 'flex',
          alignItems: 'center',
          borderRadius: 5,
          fontSize: fs.tag,
          fontWeight: 600,
          // A solid fill with its own text token: white on a lightened fill fell short of 4.5:1.
          ...(tone === 'disabled'
            ? { color: theme.palette.probe.textOnNeutral, bgcolor: theme.palette.probe.fillNeutral }
            : { color: theme.palette[tone].contrastText, bgcolor: theme.palette[tone].main }),
        }}
      >
        {robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
      </Box>
    </Stack>
  );
}
