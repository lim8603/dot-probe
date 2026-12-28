import { useState } from 'react';
import { Box, Stack, Tooltip, Typography } from '@mui/material';
import type { SvgIconProps } from '@mui/material';
import type { ComponentType } from 'react';
import { useTranslation } from 'react-i18next';

import {
  Cancel as FailedIcon,
  Check as PassedIcon,
  ChevronRight as FoldedIcon,
  ExpandMore as UnfoldedIcon,
  HelpOutline as UnknownIcon,
  Schedule as RunningIcon,
  VerifiedUser as SelfCheckIcon,
  WarningAmber as UnconfirmedIcon,
} from '../../components/icons';
import { fontFamily, fs } from '../../theme/tokens';
import { alarmSentence, standingAlarmSentence } from './alarmText';
import type { AlarmLive, CheckStepLive, SelfCheckLive } from './fleetTypes';
import { alarmGradeMark } from './robotStatus';
import { itemKey, selfCheckView, stateKey, stepAlarm, stepWait, type CheckStateKey } from './selfCheck';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';

const GLYPH: Partial<Record<CheckStateKey, ComponentType<SvgIconProps>>> = {
  Running: RunningIcon,
  Passed: PassedIcon,
  Unconfirmed: UnconfirmedIcon,
  Failed: FailedIcon,
  Unknown: UnknownIcon,
};

/** Indent that lines a step's detail up with its name, past the glyph and the gap. */
const DETAIL_INDENT = '18px';

/**
 * The robot popup's self-check section: when the robot checks itself, how far it has got, and for
 * a step that waits, what it waits for and until when — never a silent "stopped".
 *
 * The steps are the robot's own list in its order; a step its model does not run is not there, so
 * nothing here is drawn as skipped. A failed or unconfirmed step takes its colour and words from the
 * alarm it raised: the alarm's grade is the one owner of how serious it is. Whether the robot takes
 * work is not said here either; the run state and the alarms say that. See ADR-090.
 */
export default function SelfCheckSection({
  check,
  robotId,
  alarms,
  robotName,
  onOpenAlarms,
}: {
  check: SelfCheckLive | null | undefined;
  robotId: string;
  /** Standing alarms, where a step's alarm is looked up by its code. */
  alarms: readonly AlarmLive[];
  /** Names a robot an alarm's sentence speaks of by id. */
  robotName: (robotId: string) => string | null;
  /** Opens the alarm lane's active list; without it a step's alarm is not a link. */
  onOpenAlarms?: () => void;
}) {
  const { t } = useTranslation('fleet');
  const [open, setOpen] = useState(false);
  const view = selfCheckView(check);
  const foldable = view.headline === 'allPassed';
  const showList = view.headline !== 'unknown' && (!foldable || open);
  const Chevron = open ? UnfoldedIcon : FoldedIcon;
  return (
    <Stack
      spacing={0.75}
      data-popup-self-check={view.headline}
    >
      <Stack
        direction="row"
        alignItems="center"
        spacing={0.75}
        {...buttonProps(foldable ? () => setOpen(!open) : undefined)}
        aria-expanded={foldable ? open : undefined}
        sx={{ ...FOCUS_RING, cursor: foldable ? 'pointer' : 'default' }}
      >
        <SelfCheckIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
        <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, color: 'text.secondary', flex: 1 }}>
          {t('selfCheck.title')}
        </Typography>
        {view.occasion && (
          <Box
            component="span"
            data-self-check-occasion={view.occasion}
            sx={{
              flex: 'none',
              px: 0.625,
              height: 17,
              lineHeight: '15px',
              borderRadius: 0.75,
              fontSize: fs.badge,
              fontWeight: 700,
              whiteSpace: 'nowrap',
              color: 'text.secondary',
              border: 1,
              borderColor: 'divider',
            }}
          >
            {t(`selfCheck.occasion.${view.occasion}`)}
          </Box>
        )}
        <Typography
          sx={{
            flex: 'none',
            fontSize: fs.help,
            fontWeight: 700,
            whiteSpace: 'nowrap',
            color: view.headline === 'unknown' ? 'probe.textFaint' : 'text.primary',
          }}
        >
          {t(`selfCheck.${view.headline}`)}
        </Typography>
        {foldable && <Chevron sx={{ fontSize: 14, color: 'text.secondary', flex: 'none' }} />}
      </Stack>
      {showList && (
        <Stack spacing={0.625}>
          {view.steps.map((step, index) => (
            <StepLine
              // The robot sends each item once, but an item this build cannot read may repeat.
              key={`${index}-${step.item}`}
              step={step}
              alarm={stepAlarm(alarms, robotId, step.code)}
              robotName={robotName}
              onOpenAlarms={onOpenAlarms}
            />
          ))}
          {view.waiting > 0 && (
            <Stack direction="row" alignItems="center" spacing={0.75}>
              <WaitingDot />
              <Typography sx={{ fontSize: fs.help, fontWeight: 600, color: 'text.secondary' }}>
                {t('selfCheck.moreWaiting', { count: view.waiting })}
              </Typography>
            </Stack>
          )}
        </Stack>
      )}
    </Stack>
  );
}

/** One step: glyph, item and state on a line, then what it waits for or the alarm it raised. */
function StepLine({
  step,
  alarm,
  robotName,
  onOpenAlarms,
}: {
  step: CheckStepLive;
  alarm: AlarmLive | null;
  robotName: (robotId: string) => string | null;
  onOpenAlarms?: () => void;
}) {
  const { t } = useTranslation('fleet');
  const state = stateKey(step.state);
  const Glyph = GLYPH[state];
  const mark = alarm ? alarmGradeMark(alarm.grade) : null;
  // Warning text reads on the darker shade, as the payload mismatch does.
  const ink = mark ? (mark.tone === 'warning' ? 'warning.dark' : 'error.main') : 'text.secondary';
  const wait = stepWait(step);
  const sentence = step.code
    ? alarm
      ? standingAlarmSentence(t, alarm, robotName)
      : alarmSentence(t, step.code, {}, null)
    : null;
  return (
    <Stack spacing={0.25} data-self-check-step={step.item} data-self-check-state={state}>
      <Stack direction="row" alignItems="center" spacing={0.75}>
        {Glyph ? <Glyph sx={{ fontSize: 12, color: ink, flex: 'none' }} /> : <WaitingDot />}
        <Typography
          noWrap
          sx={{ flex: 1, minWidth: 0, fontSize: fs.caption, fontWeight: state === 'Running' ? 700 : 600 }}
        >
          {t(`selfCheck.item.${itemKey(step.item)}`)}
        </Typography>
        <Typography sx={{ flex: 'none', fontSize: fs.help, fontWeight: 700, whiteSpace: 'nowrap', color: ink }}>
          {t(`selfCheck.state.${state}`)}
        </Typography>
      </Stack>
      {wait && (
        <Typography sx={{ pl: DETAIL_INDENT, fontSize: fs.help, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>
          {t(step.waiting_for.length > 0 ? 'selfCheck.awaitingReply' : 'selfCheck.checking', wait)}
        </Typography>
      )}
      {step.waiting_for.length > 0 && (
        <Typography sx={{ pl: DETAIL_INDENT, fontSize: fs.help, fontWeight: 600 }}>
          {t('selfCheck.noReply', { devices: step.waiting_for.join(' · ') })}
        </Typography>
      )}
      {step.code && (
        <Tooltip title={onOpenAlarms ? t('selfCheck.showAlarm') : ''}>
          <Stack
            spacing={0.125}
            {...buttonProps(onOpenAlarms)}
            data-self-check-alarm={step.code}
            sx={{ ...FOCUS_RING, pl: DETAIL_INDENT, cursor: onOpenAlarms ? 'pointer' : 'default' }}
          >
            {sentence && (
              <Typography sx={{ fontSize: fs.help, fontWeight: 600, lineHeight: 1.4, color: ink }}>
                {sentence}
              </Typography>
            )}
            <Typography sx={{ fontSize: fs.help, fontFamily: fontFamily.mono, color: 'text.secondary' }}>
              {step.code}
            </Typography>
          </Stack>
        </Tooltip>
      )}
    </Stack>
  );
}

/** A step not started yet: a hollow ring, so it reads apart from every state glyph. */
function WaitingDot() {
  return (
    <Box
      sx={{
        flex: 'none',
        boxSizing: 'border-box',
        width: 10,
        height: 10,
        mx: '1px',
        borderRadius: '50%',
        border: '1.5px solid',
        borderColor: 'probe.textFaint',
      }}
    />
  );
}
