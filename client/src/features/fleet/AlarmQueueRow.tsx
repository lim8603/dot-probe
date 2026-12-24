import { useMemo } from 'react';
import { Box, Stack, Tooltip, Typography } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import { FOCUS_RING } from '../../components/keyboard';
import { fs } from '../../theme/tokens';
import type { AlarmQueue } from './alarmQueues';
import { alarmSentence, formatElapsed } from './alarmText';
import { alarmGradeRank, robotLabel } from './fleetSlice';
import { sharedLabelHead } from '../layout/mapLabels';
import type { AlarmLive, Robot } from './fleetTypes';
import { alarmGradeMark, robotTopAlarm } from './robotStatus';

/**
 * An alarm's grade chip. Fill, outline and ring keep the five grades apart even in greyscale: caution
 * and danger = outline, warning and emergency = fill, critical = fill plus an outer ring. Color (yellow /
 * red) comes from the tone separately. Unknown grades stay neutral and read as sent.
 */
export function AlarmGradeChip({ grade, tip = '' }: { grade: string; tip?: string }) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const mark = alarmGradeMark(grade);
  const color = mark ? theme.palette[mark.tone].main : theme.palette.text.disabled;
  const filled = grade === 'Warning' || grade === 'Emergency' || grade === 'Critical';
  return (
    <Tooltip placement="top" title={tip}>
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
          boxShadow: grade === 'Critical' ? `0 0 0 2px ${alpha(color, 0.4)}` : 'none',
        }}
      >
        {mark ? t(mark.labelKey) : grade}
      </Box>
    </Tooltip>
  );
}

/**
 * One row for a queue of robots stopped behind one another: whom they wait behind and how those robots
 * are doing, why, and every robot waiting. Pressing the row goes to the front with the gravest alarm,
 * since moving it frees the rest; pressing a name goes to that robot, and its own alarm is on the
 * name's tooltip.
 */
export default function AlarmQueueRow({
  queue,
  robots,
  alarms,
  nowMs,
  robotName,
  selectedRobotId,
  onPickRobot,
}: {
  queue: AlarmQueue;
  robots: readonly Robot[];
  /** Every standing alarm: the front's own, when it has one, says what stopped it. */
  alarms: readonly AlarmLive[];
  nowMs: number | null;
  robotName: (robotId: string) => string | null;
  selectedRobotId: string | null;
  onPickRobot: (robotId: string) => void;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  // The alarms come highest grade first.
  const grade = queue.alarms[0].grade;
  const tone = alarmGradeMark(grade)?.tone;
  const color = tone ? theme.palette[tone].main : theme.palette.text.disabled;
  const oldest = Math.min(...queue.alarms.map((alarm) => alarm.raised_at_ms));

  // Whoever stands in the way, the one with the gravest alarm first: that is the one to go to.
  const fronts = queue.fronts
    .map((name) => {
      // A robot without a serial goes by its id.
      const robot = robots.find((r) => r.serialNumber === name || r.robotId === name) ?? null;
      const alarm = robot ? robotTopAlarm(alarms, robot.robotId) : null;
      return { name: robot ? robotLabel(robot) : name, robot, alarm };
    })
    .sort((a, b) => alarmGradeRank(b.alarm?.grade) - alarmGradeRank(a.alarm?.grade));
  const frontText = ({ name, robot, alarm }: (typeof fronts)[number]) => {
    const mark = alarmGradeMark(alarm?.grade);
    return [
      t('alarm.queue.front', { robot: name }),
      robot?.status ? t(`status.${robot.status}`) : t('status.unknown'),
      // Nothing is known of a robot not on the roster, so nothing is said of its alarms.
      ...(robot ? [mark ? t('alarm.queue.frontAlarm', { grade: t(mark.labelKey) }) : t('alarm.queue.frontNoAlarm')] : []),
    ].join(' · ');
  };
  const nameOf = (robotId: string) => {
    const robot = robots.find((r) => r.robotId === robotId);
    return robot ? robotLabel(robot) : robotId.slice(0, 8);
  };
  // As the map labels them: the head every serial of a site shares only widens each name.
  const head = useMemo(() => sharedLabelHead(robots.map(robotLabel)), [robots]);
  const pickFront = () => onPickRobot(fronts.find((front) => front.robot)?.robot?.robotId ?? queue.alarms[0].source);

  return (
    <Stack
      role="listitem"
      data-alarm-queue={queue.key}
      spacing={0.5}
      tabIndex={0}
      onClick={pickFront}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget) return;
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          pickFront();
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
      <Stack direction="row" spacing={0.75} alignItems="center" sx={{ minWidth: 0 }}>
        <AlarmGradeChip grade={grade} />
        <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 600, flex: 1, minWidth: 0 }}>
          {queue.ring.length > 0
            ? t('alarm.queue.ring', { count: queue.ring.length })
            : t('alarm.queue.behind', { count: queue.alarms.length })}
        </Typography>
        <Typography
          sx={{ flex: 'none', fontSize: fs.help, color: 'probe.textFaint', fontVariantNumeric: 'tabular-nums' }}
        >
          {t('alarm.queue.longest', { time: formatElapsed(nowMs, oldest) })}
        </Typography>
      </Stack>
      {fronts.map((front) => (
        <Typography key={front.name} data-alarm-queue-front={front.name} sx={{ fontSize: fs.help, fontWeight: 600 }}>
          {frontText(front)}
        </Typography>
      ))}
      {/* What holds them and what to do, once for each wording; the rest of the queue only waits on these. */}
      {queue.leads.map((lead) => (
        <Typography key={lead.source} sx={{ fontSize: fs.help, color: 'text.secondary' }}>
          {nameOf(lead.source)}: {alarmSentence(t, lead.code, lead.params, lead.message, robotName)}
        </Typography>
      ))}
      <Stack direction="row" useFlexGap spacing={0.5} sx={{ flexWrap: 'wrap' }}>
        {queue.alarms.map((alarm) => {
          const selected = alarm.source === selectedRobotId;
          const name = nameOf(alarm.source);
          return (
            <Tooltip
              key={alarm.source}
              placement="top"
              // The sentence describes the button; its name stays the robot's.
              describeChild
              title={`${formatElapsed(nowMs, alarm.raised_at_ms)} · ${alarmSentence(t, alarm.code, alarm.params, alarm.message, robotName)}`}
            >
              <Box
                component="button"
                type="button"
                aria-pressed={selected}
                aria-label={name}
                onClick={(e) => {
                  e.stopPropagation();
                  onPickRobot(alarm.source);
                }}
                sx={{
                  px: 0.75,
                  height: 22,
                  maxWidth: '100%',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                  borderRadius: 1,
                  border: '1px solid',
                  borderColor: selected ? 'primary.main' : 'divider',
                  bgcolor: selected ? alpha(theme.palette.primary.main, 0.1) : 'transparent',
                  color: 'text.primary',
                  font: 'inherit',
                  fontSize: fs.help,
                  cursor: 'pointer',
                  '&:hover': { bgcolor: 'action.selected' },
                  ...FOCUS_RING,
                }}
              >
                {name.startsWith(head) ? name.slice(head.length) : name}
              </Box>
            </Tooltip>
          );
        })}
      </Stack>
    </Stack>
  );
}
