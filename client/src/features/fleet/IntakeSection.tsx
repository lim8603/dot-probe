import { useState } from 'react';
import { Stack, Tooltip, Typography } from '@mui/material';
import type { SvgIconProps } from '@mui/material';
import type { ComponentType } from 'react';
import { useTranslation } from 'react-i18next';

import {
  Cancel as UnmetIcon,
  Check as MetIcon,
  ChevronRight as FoldedIcon,
  ExpandMore as UnfoldedIcon,
  HelpOutline as NotJudgedIcon,
  Input as IntakeIcon,
  Remove as UnconfirmedIcon,
} from '../../components/icons';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';
import { fontFamily, fs } from '../../theme/tokens';
import { alarmSentence, standingAlarmSentence } from './alarmText';
import type { AlarmLive, IntakeLive } from './fleetTypes';
import { intakeView, type IntakeReason, type IntakeRow, type IntakeState } from './intake';
import { alarmGradeMark } from './robotStatus';
import { stepAlarm } from './selfCheck';

const GLYPH: Record<IntakeState, ComponentType<SvgIconProps>> = {
  met: MetIcon,
  unmet: UnmetIcon,
  notJudged: NotJudgedIcon,
  unconfirmed: UnconfirmedIcon,
};

/** Indent that lines a row's detail up with its name, past the glyph and the gap. */
const DETAIL_INDENT = '18px';

/** Warning text reads on the darker shade, as the self-check and the payload mismatch do. */
const UNMET_INK = 'warning.dark';

/**
 * The robot popup's intake section: whether the fleet gives the robot new work and, item by item,
 * what holds it back.
 *
 * Every item is listed, met or not, so a person reads what was looked at as well as what failed.
 * An item the fleet has no input to judge is drawn as not judged, never as met, with the input it
 * lacks; the section then folds, since a working robot's payload is never judged and a popup open
 * on every such robot would bury the ones held back. An item the frame cannot vouch for (a reason
 * this build cannot place) is drawn unconfirmed, with one line saying why. An `alarm:<code>` reason takes its colour and sentence from the standing alarm: the
 * alarm's grade is the one owner of how serious it is. Whether a person has taken the robot out of
 * service is the enabled row's to say, not this section's. See ADR-088.
 */
export default function IntakeSection({
  intake,
  robotId,
  alarms,
  robotName,
  onOpenAlarms,
}: {
  intake: IntakeLive;
  robotId: string;
  /** Standing alarms, where an alarm reason is looked up by its code. */
  alarms: readonly AlarmLive[];
  /** Names a robot an alarm's sentence speaks of by id. */
  robotName: (robotId: string) => string | null;
  /** Opens the alarm lane's active list; without it an alarm reason is not a link. */
  onOpenAlarms?: () => void;
}) {
  const { t } = useTranslation('fleet');
  const [open, setOpen] = useState(false);
  const view = intakeView(intake);
  const foldable = view.headline === 'met' || view.headline === 'unjudged';
  const showList = !foldable || open;
  const Chevron = open ? UnfoldedIcon : FoldedIcon;
  return (
    <Stack spacing={0.75} data-popup-intake={view.headline}>
      <Stack
        direction="row"
        alignItems="center"
        spacing={0.75}
        {...buttonProps(foldable ? () => setOpen(!open) : undefined)}
        aria-expanded={foldable ? open : undefined}
        sx={{ ...FOCUS_RING, cursor: foldable ? 'pointer' : 'default' }}
      >
        <IntakeIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
        <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, color: 'text.secondary', flex: 1 }}>
          {t('intake.title')}
        </Typography>
        <Typography
          sx={{
            flex: 'none',
            fontSize: fs.help,
            fontWeight: 700,
            whiteSpace: 'nowrap',
            color: foldable ? 'text.primary' : UNMET_INK,
          }}
        >
          {t(`intake.headline.${view.headline}`)}
        </Typography>
        {foldable && <Chevron sx={{ fontSize: 14, color: 'text.secondary', flex: 'none' }} />}
      </Stack>
      {showList && (
        <Stack spacing={0.625}>
          {view.rows.map((row) => (
            <IntakeLine
              key={`${row.item}:${row.reason ?? ''}`}
              row={row}
              version={row.item === 'contract' ? intake.contract_version : null}
              why={!view.nothingJudged}
              alarm={stepAlarm(alarms, robotId, row.alarmCode)}
              robotName={robotName}
              onOpenAlarms={onOpenAlarms}
            />
          ))}
          {view.unknown.map((reason) => (
            <Stack key={reason} direction="row" alignItems="center" spacing={0.75} data-intake-unknown={reason}>
              <UnmetIcon sx={{ fontSize: 12, color: UNMET_INK, flex: 'none' }} />
              <Typography noWrap sx={{ flex: 1, minWidth: 0, fontSize: fs.caption, fontWeight: 600 }}>
                {t('intake.unknownReason')}
              </Typography>
              <Typography sx={{ flex: 'none', fontSize: fs.help, fontFamily: fontFamily.mono, color: UNMET_INK }}>
                {reason}
              </Typography>
            </Stack>
          ))}
          {view.nothingJudged && (
            <Typography data-intake-nothing-judged sx={{ fontSize: fs.help, fontWeight: 600, color: 'text.secondary' }}>
              {t('intake.nothingJudged')}
            </Typography>
          )}
          {view.unconfirmed && (
            <Typography
              data-intake-unconfirmed={view.unconfirmed}
              sx={{ fontSize: fs.help, fontWeight: 600, color: 'text.secondary' }}
            >
              {t(`intake.unconfirmedWhy.${view.unconfirmed}`)}
            </Typography>
          )}
        </Stack>
      )}
    </Stack>
  );
}

/** One item: glyph, name and state on a line, then the reason it is unmet or not judged. */
function IntakeLine({
  row,
  version,
  why,
  alarm,
  robotName,
  onOpenAlarms,
}: {
  row: IntakeRow;
  /** The announced contract version, shown on the contract row. */
  version: number | null | undefined;
  /** Whether a row not judged names the input it lacks; off when no item is judged yet. */
  why: boolean;
  alarm: AlarmLive | null;
  robotName: (robotId: string) => string | null;
  onOpenAlarms?: () => void;
}) {
  const { t } = useTranslation('fleet');
  const Glyph = GLYPH[row.state];
  const mark = alarm ? alarmGradeMark(alarm.grade) : null;
  const ink =
    row.state === 'notJudged' || row.state === 'unconfirmed'
      ? 'probe.textFaint'
      : row.state === 'met'
        ? 'text.secondary'
        : mark?.tone === 'error'
          ? 'error.main'
          : UNMET_INK;
  // A hold is named by what holds the robot, on one line; an item by its own name, its reason below.
  const held = row.item === 'hold';
  const reasonText =
    row.state === 'notJudged'
      ? why && row.item !== 'robot' && row.item !== 'hold'
        ? t(`intake.notJudgedWhy.${row.item}`)
        : null
      : row.state === 'unconfirmed'
        ? null
        : row.item === 'capabilities' && row.state === 'unmet'
          ? t('intake.capabilitiesMissing', { list: row.capabilities.join(' · ') })
          : row.reason && row.reason !== 'alarm' && !held
            ? t(`intake.reason.${row.reason}`)
            : null;
  return (
    <Stack
      spacing={0.25}
      data-intake-item={row.item}
      data-intake-state={row.state}
      data-intake-reason={row.reason ?? undefined}
    >
      <Stack direction="row" alignItems="center" spacing={0.75}>
        <Glyph sx={{ fontSize: 12, color: ink, flex: 'none' }} />
        <Typography noWrap sx={{ flex: 1, minWidth: 0, fontSize: fs.caption, fontWeight: 600 }}>
          {row.item === 'hold' ? t(`intake.reason.${row.reason as IntakeReason}`) : t(`intake.item.${row.item}`)}
        </Typography>
        {typeof version === 'number' && (
          <Typography
            sx={{ flex: 'none', fontSize: fs.help, color: 'text.secondary', fontVariantNumeric: 'tabular-nums' }}
          >
            {t('intake.contractVersion', { version })}
          </Typography>
        )}
        <Typography sx={{ flex: 'none', fontSize: fs.help, fontWeight: 700, whiteSpace: 'nowrap', color: ink }}>
          {t(held ? 'intake.state.held' : `intake.state.${row.state}`)}
        </Typography>
      </Stack>
      {reasonText && (
        <Typography
          sx={{
            pl: DETAIL_INDENT,
            fontSize: fs.help,
            fontWeight: 600,
            lineHeight: 1.4,
            // The faint ink marks the state word; a whole sentence in it would not read.
            color: row.state === 'notJudged' ? 'text.secondary' : ink,
          }}
        >
          {reasonText}
        </Typography>
      )}
      {row.alarmCode && (
        <Tooltip title={onOpenAlarms ? t('selfCheck.showAlarm') : ''}>
          <Stack
            spacing={0.125}
            {...buttonProps(onOpenAlarms)}
            data-intake-alarm={row.alarmCode}
            sx={{ ...FOCUS_RING, pl: DETAIL_INDENT, cursor: onOpenAlarms ? 'pointer' : 'default' }}
          >
            <Typography sx={{ fontSize: fs.help, fontWeight: 600, lineHeight: 1.4, color: ink }}>
              {alarm
                ? standingAlarmSentence(t, alarm, robotName)
                : alarmSentence(t, row.alarmCode, {}, null)}
            </Typography>
            <Typography sx={{ fontSize: fs.help, fontFamily: fontFamily.mono, color: 'text.secondary' }}>
              {row.alarmCode}
            </Typography>
          </Stack>
        </Tooltip>
      )}
    </Stack>
  );
}
