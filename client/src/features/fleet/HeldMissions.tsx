import { useId, useMemo, useState, type ReactNode } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  FormControlLabel,
  Radio,
  RadioGroup,
  Stack,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import { Check as CheckIcon, WarningAmber as WarningIcon } from '../../components/icons';
import EmptyState from '../../components/EmptyState';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { fontFamily, fs } from '../../theme/tokens';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import EnterPayloadIdDialog from './EnterPayloadIdDialog';
import { endsAtDestination, plannedNode, standPlaces } from './fleetPlaces';
import { localShort } from './fleetRewind';
import type { HeldMission, PayloadFound, SettleOutcome, UnreadableOrder } from './heldApi';
import {
  blockedWhy,
  causeState,
  hasRobot,
  heldBecause,
  heldCannotResume,
  heldCause,
  heldEndsAs,
  heldEndsAtHome,
  heldGrounds,
  heldMinutes,
  heldOutcome,
  heldPlace,
  notPutAwayWhy,
  resumeEnds,
  resumeNext,
  resumePlaces,
  stepsLeftAt,
  stoppedStep,
  waitsForPlace,
  type FleetT,
} from './heldText';
import PayloadIdentityMark from './PayloadIdentityMark';
import { awaitsPayloadId, hasWrongPayload } from './payloadIdentity';
import { awaitsIdInDock, refusedWhy, saysPlaceFirst } from './refusedWork';
import type { OnMismatch } from './useOnMismatch';
import { useSolutionOverrides } from './useSolutionOverrides';

/**
 * Held missions (TASK-169): the list under the order tab's "held" filter and the two acts on a row,
 * resume and settle. One row per mission; each act is confirmed on its own, with no bulk action,
 * because each needs someone to look at the payload first.
 *
 * Orders whose record this fleet version cannot read stand in a group of their own above the held
 * rows: they come from another source, have no robot or payload judgement, and end only by a person
 * settling them, so mixed in with held rows their empty robot and payload would read as missing.
 */

const SETTLE_OUTCOMES: SettleOutcome[] = ['delivered', 'returned_to_origin', 'elsewhere', 'unknown'];

/** Ports offered as the typed "elsewhere" narrows them. */
const SUGGESTED_PORTS = 6;

export interface HeldListProps {
  held: HeldMission[];
  nowMs: number | null;
  /** The fleet's wall clock, for how long ago a payload's place was learned. */
  wallNowMs: number | null;
  robotName: (robotId: string) => string | null;
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
  onResume: (missionId: string, found: PayloadFound | null) => Promise<void>;
  onSettle: (missionId: string, outcome: SettleOutcome, place: string | null) => Promise<void>;
  /** Sends the payload still aboard to another place on the same robot. */
  onRedirect: (missionId: string, place: string) => Promise<void>;
  /**
   * Says which payload is aboard; `ordered` tells whether it is the order's own, `onMismatch` what the
   * fleet does with one that is not, where that is known.
   */
  onEnterPayloadId: (row: HeldMission, payloadId: string, ordered: boolean, onMismatch: OnMismatch | null) => Promise<void>;
  /** The payload type an order names, empty where it names none; null when the live frame has the order no more. */
  payloadTypeOf: (orderId: string) => string | null;
  /** The order's own destination, when the live frame still carries the order. */
  destinationOf: (orderId: string) => string | null;
  /** The same where the upstream changed it since the order was given; null otherwise. */
  changedDestinationOf: (orderId: string) => string | null;
  /** The steps the live frame has a mission left with; null when it has the mission no more. */
  stepsLeftOf: (missionId: string) => number | null;
  /** Orders this fleet version cannot read; they count as held and are settled the same way. */
  unreadable: UnreadableOrder[];
  onSettleUnreadable: (orderId: string, outcome: SettleOutcome, place: string | null) => Promise<void>;
  /** Live solution, whose ports the settle dialog suggests for "elsewhere". */
  solutionId: string | null;
}

type HeldDialog =
  | { kind: 'resume' | 'settle' | 'redirect' | 'payloadId'; row: HeldMission }
  | { kind: 'settleUnreadable'; row: UnreadableOrder };

export function HeldList({
  held,
  nowMs,
  wallNowMs,
  robotName,
  selectedRobotId,
  onSelectRobot,
  onResume,
  onSettle,
  onRedirect,
  onEnterPayloadId,
  payloadTypeOf,
  destinationOf,
  changedDestinationOf,
  stepsLeftOf,
  unreadable,
  onSettleUnreadable,
  solutionId,
}: HeldListProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const [dialog, setDialog] = useState<HeldDialog | null>(null);

  const robotOf = (row: HeldMission) =>
    hasRobot(row) ? (robotName(row.robot_id) ?? row.robot_id.slice(0, 8)) : t('held.noRobot');

  if (held.length === 0 && unreadable.length === 0) {
    return <EmptyState variant="line" title={t('held.empty')} />;
  }

  return (
    <>
      {unreadable.length > 0 && (
        <UnreadableGroup
          rows={unreadable}
          divided={held.length > 0}
          onSettle={(row) => setDialog({ kind: 'settleUnreadable', row })}
        />
      )}
      <Stack spacing={1} role="list" aria-label={t('held.stat')}>
        {held.map((row) => {
          const selectable = hasRobot(row);
          const selected = selectable && row.robot_id === selectedRobotId;
          const minutes = heldMinutes(nowMs, row.since_ms);
          const changedTo = changedDestinationOf(row.order_id);
          const awaitsId = awaitsPayloadId(row);
          const wrong = hasWrongPayload(row);
          const refused = refusedWhy(t, row);
          const blocked = blockedWhy(t, row);
          const notPutAway = notPutAwayWhy(t, row);
          const placeFirst = saysPlaceFirst(row);
          // Before its payload is placed there is no cause to clear first.
          const cause = placeFirst ? null : causeState(row);
          return (
            <Stack
              key={row.mission_id}
              role="listitem"
              data-held={row.mission_id}
              spacing={1.1}
              // A row without a robot has nothing to select; only its buttons act.
              onClick={selectable ? () => onSelectRobot(selected ? null : row.robot_id) : undefined}
              sx={{
                px: 1.5,
                py: 1.4,
                borderRadius: 2,
                cursor: selectable ? 'pointer' : 'default',
                border: '1px solid',
                borderColor: selected ? 'primary.main' : 'divider',
                bgcolor: selected ? alpha(theme.palette.primary.main, 0.1) : 'background.paper',
              }}
            >
              <Stack direction="row" spacing={1} alignItems="baseline" sx={{ minWidth: 0 }}>
                <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 700, minWidth: 0 }}>
                  {row.external_id}
                </Typography>
                <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 600, color: 'text.secondary', flex: 'none' }}>
                  {robotOf(row)}
                </Typography>
                <Typography
                  sx={{ ml: 'auto', flex: 'none', fontSize: fs.help, color: 'probe.textFaint', fontVariantNumeric: 'tabular-nums' }}
                >
                  {minutes === null ? '—' : t('held.elapsed', { min: minutes })}
                </Typography>
              </Stack>
              <Box sx={{ display: 'grid', gridTemplateColumns: 'auto 1fr', columnGap: 1.5, rowGap: 0.5, alignItems: 'center' }}>
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('held.cause')}</Typography>
                <Stack direction="row" spacing={1} alignItems="center" sx={{ minWidth: 0 }}>
                  <Typography noWrap sx={{ fontSize: fs.help, fontWeight: 600 }}>
                    {heldBecause(t, row)}
                  </Typography>
                  {cause && (
                    <Stack
                      direction="row"
                      spacing={0.4}
                      alignItems="center"
                      data-held-resolved={cause === 'cleared'}
                      sx={{
                        flex: 'none',
                        color: cause === 'cleared' ? 'success.main' : 'warning.dark',
                        fontSize: fs.badge,
                        fontWeight: 700,
                      }}
                    >
                      {cause === 'cleared' ? <CheckIcon sx={{ fontSize: 12 }} /> : <WarningIcon sx={{ fontSize: 12 }} />}
                      <span>{cause === 'cleared' ? t('held.cleared') : t('held.stillActive')}</span>
                    </Stack>
                  )}
                </Stack>
                {refused && (
                  <>
                    <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint', alignSelf: 'start' }}>{t('held.refused.label')}</Typography>
                    <Typography data-held-refused sx={{ fontSize: fs.help, fontWeight: 600, overflowWrap: 'anywhere' }}>
                      {refused}
                    </Typography>
                  </>
                )}
                {blocked && (
                  <>
                    <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint', alignSelf: 'start' }}>{t('held.blocked.label')}</Typography>
                    <Typography data-held-blocked sx={{ fontSize: fs.help, fontWeight: 600, overflowWrap: 'anywhere' }}>
                      {blocked}
                    </Typography>
                  </>
                )}
                {notPutAway && (
                  <>
                    <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint', alignSelf: 'start' }}>{t('held.notPutAway.label')}</Typography>
                    <Typography data-held-not-put-away sx={{ fontSize: fs.help, fontWeight: 600, overflowWrap: 'anywhere' }}>
                      {notPutAway}
                    </Typography>
                  </>
                )}
                <PayloadFacts row={row} wallNowMs={wallNowMs} />
                {changedTo && (
                  <>
                    <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('held.destination')}</Typography>
                    <Typography sx={{ fontSize: fs.help, fontWeight: 600, overflowWrap: 'anywhere' }}>
                      {t(row.can_resume && !waitsForPlace(row) ? 'held.changedResume' : 'held.changedTo', { destination: changedTo })}
                    </Typography>
                  </>
                )}
              </Box>
              {placeFirst && (
                <Typography data-held-place-first sx={{ fontSize: fs.help, fontWeight: 600, color: 'probe.warningText' }}>
                  {t('held.refused.placeFirst')}
                </Typography>
              )}
              {awaitsIdInDock(row) && (
                <Typography data-held-id-in-dock sx={{ fontSize: fs.help, fontWeight: 600, color: 'probe.warningText' }}>
                  {t('payloadId.inDock')}
                </Typography>
              )}
              {wrong && (
                <Typography data-held-wrong sx={{ fontSize: fs.help, fontWeight: 600, color: 'probe.warningText' }}>
                  {t('held.wrong.ends', { outcome: heldEndsAs(t, row) })}
                </Typography>
              )}
              {/* It was decided once: putting the port right does not send this robot off. */}
              {notPutAway && (
                <Typography data-held-put-away-by-hand sx={{ fontSize: fs.help, fontWeight: 600, color: 'probe.warningText' }}>
                  {t(row.can_redirect ? 'held.notPutAway.redirect' : 'held.notPutAway.settle')}
                </Typography>
              )}
              {/* What the work stands for comes first; the other acts stay for a payload that is not aboard. */}
              {awaitsId && (
                <Button
                  fullWidth
                  size="small"
                  variant="contained"
                  data-held-payload-id
                  onClick={(e) => {
                    e.stopPropagation();
                    setDialog({ kind: 'payloadId', row });
                  }}
                >
                  {t('payloadId.enter')}
                </Button>
              )}
              <Stack direction="row" spacing={1}>
                <Button
                  fullWidth
                  size="small"
                  variant="outlined"
                  color="inherit"
                  data-held-settle
                  onClick={(e) => {
                    e.stopPropagation();
                    setDialog({ kind: 'settle', row });
                  }}
                >
                  {t('held.settle')}
                </Button>
                {/*
                 * Settling writes down what already happened; sending elsewhere gives the robot work,
                 * so it is a button of its own rather than a fifth settle choice. A disabled button
                 * receives no pointer events, so the span carries the tooltip.
                 */}
                <Tooltip placement="top" title={row.can_redirect ? '' : t(awaitsId || wrong || row.stopped_step_done ? 'held.redirect.cannotPutDown' : 'held.redirect.cannot')}>
                  <Box component="span" sx={{ flex: 1, display: 'flex' }}>
                    <Button
                      fullWidth
                      size="small"
                      variant="outlined"
                      color="inherit"
                      disabled={!row.can_redirect}
                      data-held-redirect
                      onClick={(e) => {
                        e.stopPropagation();
                        setDialog({ kind: 'redirect', row });
                      }}
                    >
                      {t('held.redirect.action')}
                    </Button>
                  </Box>
                </Tooltip>
                <Tooltip placement="top" title={row.can_resume ? '' : heldCannotResume(t, row)}>
                  <Box component="span" sx={{ flex: 1, display: 'flex' }}>
                    <Button
                      fullWidth
                      size="small"
                      variant={awaitsId ? 'outlined' : 'contained'}
                      disabled={!row.can_resume}
                      data-held-resume
                      onClick={(e) => {
                        e.stopPropagation();
                        setDialog({ kind: 'resume', row });
                      }}
                    >
                      {t('held.resume')}
                    </Button>
                  </Box>
                </Tooltip>
              </Stack>
            </Stack>
          );
        })}
      </Stack>
      {dialog?.kind === 'resume' && (
        <ResumeHeldDialog
          row={dialog.row}
          robot={hasRobot(dialog.row) ? robotOf(dialog.row) : null}
          destination={destinationOf(dialog.row.order_id)}
          changed={changedDestinationOf(dialog.row.order_id) !== null}
          stepsLeft={stepsLeftAt(dialog.row, stepsLeftOf(dialog.row.mission_id))}
          wallNowMs={wallNowMs}
          onClose={() => setDialog(null)}
          onResume={onResume}
        />
      )}
      {dialog?.kind === 'payloadId' && (
        <EnterPayloadIdDialog
          row={dialog.row}
          subtitle={heldSubtitle(t, dialog.row, robotOf(dialog.row))}
          facts={<PayloadGrounds row={dialog.row} wallNowMs={wallNowMs} />}
          payloadType={payloadTypeOf(dialog.row.order_id)}
          onClose={() => setDialog(null)}
          onEnter={onEnterPayloadId}
        />
      )}
      {dialog?.kind === 'settle' && (
        <SettleDialog
          subtitle={heldSubtitle(t, dialog.row, robotOf(dialog.row))}
          // Delivered completes the order; anything else ends it as it would have when it stopped.
          reportedAs={(outcome) => (outcome === 'delivered' ? heldEndsAtHome(t, dialog.row) : heldEndsAs(t, dialog.row))}
          solutionId={solutionId}
          notice={hasWrongPayload(dialog.row) ? t('held.wrong.ends', { outcome: heldEndsAs(t, dialog.row) }) : undefined}
          onClose={() => setDialog(null)}
          onSettle={(outcome, place) => onSettle(dialog.row.mission_id, outcome, place)}
        />
      )}
      {dialog?.kind === 'redirect' && (
        <RedirectHeldDialog
          row={dialog.row}
          robot={robotOf(dialog.row)}
          destination={destinationOf(dialog.row.order_id)}
          wallNowMs={wallNowMs}
          solutionId={solutionId}
          onClose={() => setDialog(null)}
          onRedirect={onRedirect}
        />
      )}
      {dialog?.kind === 'settleUnreadable' && (
        <SettleDialog
          subtitle={[dialog.row.external_id, dialog.row.host_system, heldCause(t, UNREADABLE_CAUSE)].join(' · ')}
          // Delivered completes the order; anything else fails it, its record being unreadable.
          reportedAs={(outcome) => heldOutcome(t, outcome === 'delivered' ? 'completed' : 'mission_failed')}
          solutionId={solutionId}
          notice={t('held.unreadable.notice')}
          confirm={t('held.unreadable.confirm')}
          onClose={() => setDialog(null)}
          onSettle={(outcome, place) => onSettleUnreadable(dialog.row.order_id, outcome, place)}
        />
      )}
    </>
  );
}

/** The cause code an unreadable order is named by, the same word the order ledger ends it with. */
const UNREADABLE_CAUSE = 'unreadable_record';

/**
 * Orders this fleet version cannot read, in a group above the held rows. A row says outright that
 * there is no robot or payload record, rather than leaving those cells empty, and its one act is to
 * settle it.
 */
function UnreadableGroup({
  rows,
  divided,
  onSettle,
}: {
  rows: UnreadableOrder[];
  /** Held rows follow, so one rule parts the group from them. */
  divided: boolean;
  onSettle: (row: UnreadableOrder) => void;
}) {
  const { t } = useTranslation('fleet');
  const titleId = useId();
  // No frame round the group: its cards carry the one border, and the heading says what they are.
  return (
    <Box
      role="group"
      aria-labelledby={titleId}
      data-held-unreadable
      sx={divided ? { mb: 1.5, pb: 1.5, borderBottom: '1px solid', borderColor: 'divider' } : { mb: 1 }}
    >
      <Stack direction="row" spacing={0.75} alignItems="center" sx={{ color: 'probe.warningText' }}>
        <WarningIcon sx={{ fontSize: 16 }} />
        <Typography id={titleId} sx={{ fontSize: fs.label, fontWeight: 700 }}>
          {t('held.unreadable.title')}
        </Typography>
        <Typography sx={{ fontSize: fs.label, fontWeight: 700, fontVariantNumeric: 'tabular-nums' }}>{rows.length}</Typography>
      </Stack>
      <Typography sx={{ mt: 0.5, mb: 1, fontSize: fs.help, color: 'text.secondary' }}>{t('held.unreadable.notice')}</Typography>
      <Stack spacing={1} role="list" aria-labelledby={titleId}>
        {rows.map((row) => {
          const received = Date.parse(row.received_at);
          return (
            <Stack
              key={row.order_id}
              role="listitem"
              data-unreadable-order={row.order_id}
              spacing={1.1}
              sx={{ px: 1.5, py: 1.4, borderRadius: 2, border: '1px solid', borderColor: 'divider', bgcolor: 'background.paper' }}
            >
              <Stack direction="row" spacing={1} alignItems="baseline" sx={{ minWidth: 0 }}>
                <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 700, minWidth: 0 }}>
                  {row.external_id}
                </Typography>
                <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 600, color: 'text.secondary', minWidth: 0 }}>
                  {row.host_system}
                </Typography>
                <Typography
                  sx={{ ml: 'auto', flex: 'none', fontSize: fs.help, color: 'probe.textFaint', fontVariantNumeric: 'tabular-nums' }}
                >
                  {Number.isNaN(received) ? '—' : t('held.unreadable.received', { time: localShort(received) })}
                </Typography>
              </Stack>
              <Box sx={{ display: 'grid', gridTemplateColumns: 'auto 1fr', columnGap: 1.5, rowGap: 0.5, alignItems: 'center' }}>
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('held.cause')}</Typography>
                <Typography noWrap sx={{ fontSize: fs.help, fontWeight: 600 }}>
                  {heldCause(t, UNREADABLE_CAUSE)}
                </Typography>
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('held.unreadable.robotPayload')}</Typography>
                <Typography noWrap sx={{ fontSize: fs.help, fontWeight: 600 }}>
                  {t('held.unreadable.noRecord')}
                </Typography>
              </Box>
              <Button
                fullWidth
                size="small"
                variant="outlined"
                color="inherit"
                data-unreadable-settle
                onClick={() => onSettle(row)}
              >
                {t('held.settle')}
              </Button>
            </Stack>
          );
        })}
      </Stack>
    </Box>
  );
}

/**
 * Where a held payload is and how that is known, as two rows of the grid around them. A place that
 * nothing read is marked by a sign and by words asking for a look, not by its colour alone; one the
 * fleet gives no grounds for says nothing of them.
 */
function PayloadFacts({ row, wallNowMs }: { row: HeldMission; wallNowMs: number | null }) {
  const { t } = useTranslation('fleet');
  const grounds = heldGrounds(t, row, wallNowMs);
  return (
    <>
      <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('held.payload')}</Typography>
      <Typography sx={{ fontSize: fs.help, fontWeight: 600, overflowWrap: 'anywhere' }}>{heldPlace(t, row)}</Typography>
      {grounds && (
        <>
          <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint', alignSelf: 'start' }}>{t('held.grounds.label')}</Typography>
          <Box data-held-grounds={grounds.check ? 'check' : 'confirmed'} sx={{ fontSize: fs.help, fontWeight: 600 }}>
            {grounds.text}
            {grounds.check && (
              <Stack component="span" direction="row" spacing={0.4} alignItems="center" sx={{ color: 'probe.warningText', fontWeight: 700 }}>
                <WarningIcon sx={{ fontSize: 12 }} />
                <span>{t('held.grounds.check')}</span>
              </Stack>
            )}
          </Box>
        </>
      )}
      {row.payload_identity && (
        <>
          <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint', alignSelf: 'start' }}>{t('payloadId.label')}</Typography>
          <PayloadIdentityMark identity={row.payload_identity} awaited={awaitsPayloadId(row)} />
        </>
      )}
    </>
  );
}

/** The same in a dialog that acts on the place being right; nothing where the fleet says nothing of it. */
function PayloadGrounds({ row, wallNowMs }: { row: HeldMission; wallNowMs: number | null }) {
  const { t } = useTranslation('fleet');
  if (!heldGrounds(t, row, wallNowMs) && !row.payload_identity) return null;
  return (
    <Box sx={{ display: 'grid', gridTemplateColumns: 'auto 1fr', columnGap: 1.5, rowGap: 0.5, alignItems: 'center' }}>
      <PayloadFacts row={row} wallNowMs={wallNowMs} />
    </Box>
  );
}

/** The dialog subtitle: which order, which robot, why it stopped. */
function heldSubtitle(t: FleetT, row: HeldMission, robot: string): string {
  return [row.external_id, robot, heldBecause(t, row)].join(' · ');
}

/**
 * Resuming on the same robot. Work that stopped in a pick or a drop asks where the payload is, since
 * that decides whether the step is done or runs again, and each choice says what follows it
 * ({@link resumePlaces}). Until one is chosen the button stays off: the fleet takes no answer as leave
 * to run the step again, and a robot that failed midway may leave the dock on the answer alone.
 *
 * Stuck between the two is for a payload people cannot move, so the robot moves it on at once from
 * where it failed: the person first ticks that what stopped it is cleared. The tick gates this button
 * only and is not sent.
 *
 * A robot stopped in the dock over where its payload is ({@link saysPlaceFirst}) is told that before it
 * is reset, so its standing alarm is no cause to clear first and this no override of one.
 */
function ResumeHeldDialog({
  row,
  robot,
  destination,
  changed,
  stepsLeft,
  wallNowMs,
  onClose,
  onResume,
}: {
  row: HeldMission;
  /** Display name, or null when no robot is bound. */
  robot: string | null;
  /** Where the order goes now, which the upstream may have changed; null when the frame has it no more. */
  destination: string | null;
  /** The upstream changed the destination, so the order does not go on to where it was going. */
  changed: boolean;
  /** The steps left, the one it stopped in included; null when the frame has the mission no more. */
  stepsLeft: number | null;
  wallNowMs: number | null;
  onClose: () => void;
  onResume: (missionId: string, found: PayloadFound | null) => Promise<void>;
}) {
  const { t } = useTranslation('fleet');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const step = stoppedStep(row);
  const places = resumePlaces(row);
  const [found, setFound] = useState<PayloadFound | null>(null);
  const [cleared, setCleared] = useState(false);
  const midway = step !== null && found === 'between';
  const placeFirst = saysPlaceFirst(row);
  const refused = refusedWhy(t, row);
  const blocked = blockedWhy(t, row);
  const overrides = !placeFirst && causeState(row) === 'stands';
  const why =
    step !== null && found === null ? t('held.pickWhere') : midway && !cleared ? t('held.clearedFirst') : null;
  // Withdrawn or overdue, it resumes only to a place the upstream has named since, and ends as that says.
  const ends = row.outcome !== 'mission_failed';
  // An order the resume itself ends has no arrival left to report.
  const arrives = step === null || (found !== null && !resumeEnds(step, found, stepsLeft));
  return (
    <FormDialogFrame
      open
      narrow={step === null}
      title={t('held.resume')}
      subtitle={heldSubtitle(t, row, robot ?? t('held.noRobot'))}
      onSubmit={(e) => {
        e.preventDefault();
        if (why) return;
        setBusy(true);
        setError(null);
        onResume(row.mission_id, step && found)
          .then(onClose)
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      // Resuming is a physical act that cannot be taken back; with the cause still there it goes
      // ahead only as a deliberate override.
      submitColor={overrides ? 'warning' : 'primary'}
      submitLabel={overrides ? t('held.resumeAnyway') : t('held.resume')}
      submitDisabled={why !== null}
      submitWhy={why ?? undefined}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('held.failed', { reason: error })}</Alert> : undefined}
    >
      {refused && (
        <Typography data-resume-refused sx={{ fontSize: fs.body, overflowWrap: 'anywhere' }}>
          {t('held.refused.line', { why: refused })}
        </Typography>
      )}
      {blocked && (
        <Alert severity="warning" icon={<WarningIcon fontSize="inherit" />} data-resume-blocked>
          {t('held.blocked.again', { why: blocked })}
        </Alert>
      )}
      {placeFirst && (
        <Alert severity="warning" icon={<WarningIcon fontSize="inherit" />} data-resume-place-first>
          {t('held.refused.placeFirstWhy')}
        </Alert>
      )}
      <PayloadGrounds row={row} wallNowMs={wallNowMs} />
      {step ? (
        <WhereChoice
          mark="data-resume-option"
          value={found}
          onChange={setFound}
          options={places.map((value) => ({
            value,
            label: t(value === 'at_equipment' ? `held.found.at_${step}` : `held.found.${value}`),
            note: resumeNext(t, step, value, stepsLeft, destination, ends ? heldEndsAs(t, row) : null),
          }))}
        />
      ) : (
        <Typography sx={{ fontSize: fs.body }}>
          {robot
            ? !waitsForPlace(row) && !changed && !ends
              ? t('held.resumeLine', { robot })
              : destination
                ? t('held.resumeLineTo', { robot, destination })
                : t('held.resumeLineWaiting', { robot })
            : t('held.resumeLineNoRobot')}
        </Typography>
      )}
      {step && !places.includes('on_robot') && (
        <Typography data-resume-needs-id sx={{ fontSize: fs.body, color: 'text.secondary' }}>
          {t('held.aboardNeedsId')}
        </Typography>
      )}
      {ends && arrives && (
        <Typography data-resume-ends sx={{ fontSize: fs.body, color: 'text.secondary' }}>
          {t('held.redirect.reportedOnArrival', { outcome: heldEndsAs(t, row) })}
        </Typography>
      )}
      {overrides && (
        <Alert severity="warning" icon={<WarningIcon fontSize="inherit" />} data-held-cause-active>
          {t('held.causeStillActive', { cause: heldBecause(t, row) })}
        </Alert>
      )}
      {midway && (
        <FormControlLabel
          data-resume-cleared
          control={<Checkbox size="small" checked={cleared} onChange={(e) => setCleared(e.target.checked)} />}
          label={<Typography sx={{ fontSize: fs.body }}>{t('held.clearedConfirm')}</Typography>}
          sx={{ m: 0 }}
        />
      )}
    </FormDialogFrame>
  );
}

/** Places offered as the typed place narrows them. */
const SUGGESTED_PLACES = 6;

/**
 * Sending the payload still aboard to another place: the same robot drives there instead of
 * finishing the leg that stopped. The place is a port or node id of the running layout where the
 * fleet lets a move end; any other is refused here, before the fleet refuses it. The person sees
 * what the order will be reported as on arrival: completed where its own destination's drive ends,
 * otherwise what it was to end as when it stopped. A wrong payload ends it so wherever it goes, and
 * the dialog says that before a place is picked.
 */
function RedirectHeldDialog({
  row,
  robot,
  destination,
  wallNowMs,
  solutionId,
  onClose,
  onRedirect,
}: {
  row: HeldMission;
  robot: string;
  /** The order's own destination; null when the live frame no longer carries the order. */
  destination: string | null;
  wallNowMs: number | null;
  solutionId: string | null;
  onClose: () => void;
  onRedirect: (missionId: string, place: string) => Promise<void>;
}) {
  const { t } = useTranslation('fleet');
  const [place, setPlace] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const overlay = useOverlayDocument(solutionId ?? undefined);
  const overrides = useSolutionOverrides(solutionId ?? undefined);

  // Only where the fleet would let the robot stop: a place it refuses is not offered.
  const places = useMemo(() => standPlaces(overlay.doc, overrides.map), [overlay.doc, overrides.map]);
  const typed = place.trim();
  const picked = places.find((p) => p.id === typed);
  // Without the layout there is nothing to judge by; the fleet's own refusal then speaks.
  const judged = typed !== '' && places.length > 0 && !picked;
  const drawn = overlay.doc.ports.some((p) => p.id === typed) || overlay.doc.nodes.some((n) => n.id === typed);
  const refused = judged ? (drawn ? t('held.redirect.cannotStand') : t('held.redirect.unknownPlace')) : null;
  const ownNode = destination === null ? null : plannedNode(overlay.doc, destination);
  const wrong = hasWrongPayload(row);
  const home = !wrong && endsAtDestination(overlay.doc, places, typed, destination);
  const suggestions = useMemo(() => {
    const query = typed.toLowerCase();
    const hits = places.filter(
      (p) => !query || p.id.toLowerCase().includes(query) || (p.name ?? '').toLowerCase().includes(query),
    );
    // The order's own destination leads, as the place that completes it.
    const own = hits.findIndex((p) => p.id === destination);
    const lead = own >= 0 ? own : hits.findIndex((p) => p.node === ownNode);
    if (lead > 0) hits.unshift(...hits.splice(lead, 1));
    return hits.slice(0, SUGGESTED_PLACES);
  }, [places, typed, destination, ownNode]);

  const why = typed === '' ? t('held.redirect.enterPlace') : refused;
  const reported = home ? heldOutcome(t, 'completed') : heldEndsAs(t, row);

  return (
    <FormDialogFrame
      open
      narrow
      title={t('held.redirect.action')}
      subtitle={heldSubtitle(t, row, robot)}
      onSubmit={(e) => {
        e.preventDefault();
        if (why) return;
        setBusy(true);
        setError(null);
        onRedirect(row.mission_id, typed)
          .then(onClose)
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('held.redirect.action')}
      submitDisabled={why !== null}
      submitWhy={why ?? undefined}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('held.failed', { reason: error })}</Alert> : undefined}
    >
      <PayloadGrounds row={row} wallNowMs={wallNowMs} />
      {wrong && (
        <Alert severity="warning" icon={<WarningIcon fontSize="inherit" />} data-redirect-wrong>
          {t('held.wrong.ends', { outcome: heldEndsAs(t, row) })}
        </Alert>
      )}
      <Stack spacing={1}>
        <TextField
          autoFocus
          label={t('held.redirect.place')}
          value={place}
          onChange={(e) => setPlace(e.target.value)}
          error={refused !== null}
          helperText={refused ?? undefined}
          placeholder={t('held.redirect.placeHint')}
          slotProps={{ htmlInput: { 'data-redirect-place': true, style: { fontFamily: fontFamily.mono } } }}
        />
        {suggestions.length > 0 && (
          <Stack direction="row" spacing={0.75} flexWrap="wrap" useFlexGap>
            {suggestions.map((p) => (
              <Chip
                key={p.id}
                size="small"
                variant="outlined"
                data-redirect-suggestion={p.id}
                label={p.name && p.name !== p.id ? `${p.id} · ${p.name}` : p.id}
                onClick={() => setPlace(p.id)}
              />
            ))}
          </Stack>
        )}
      </Stack>
      {typed !== '' && refused === null && (
        <Stack spacing={0.5} data-redirect-summary>
          <Typography sx={{ fontSize: fs.body }}>
            {home
              ? t('held.redirect.routeHome', { robot, place: typed })
              : t('held.redirect.route', { robot, place: typed })}
          </Typography>
          {/* Completion reads in words and a check as well as in green. */}
          <Stack
            direction="row"
            spacing={0.5}
            alignItems="center"
            data-redirect-home={home}
            sx={{ color: home ? 'probe.successText' : 'text.secondary' }}
          >
            {home && <CheckIcon sx={{ fontSize: 16 }} />}
            <Typography sx={{ fontSize: fs.body, fontWeight: home ? 700 : 500 }}>
              {t('held.redirect.reportedOnArrival', { outcome: reported })}
            </Typography>
          </Stack>
        </Stack>
      )}
    </FormDialogFrame>
  );
}

/**
 * Asks where the payload is now: a few choices, each with what follows from it at the row's end.
 * `mark` is the data attribute that carries a row's value.
 */
function WhereChoice<V extends string>({
  mark,
  value,
  onChange,
  options,
}: {
  mark: `data-${string}`;
  value: V | null;
  onChange: (value: V) => void;
  options: Array<{ value: V; label: string; note: string }>;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  return (
    <>
      <Typography sx={{ fontSize: fs.label, fontWeight: 700 }}>{t('held.settleQuestion')}</Typography>
      <RadioGroup
        aria-label={t('held.settleQuestion')}
        value={value ?? ''}
        onChange={(e) => onChange(e.target.value as V)}
        sx={{ gap: 0.75 }}
      >
        {options.map((option) => {
          const chosen = value === option.value;
          return (
            <FormControlLabel
              key={option.value}
              value={option.value}
              {...{ [mark]: option.value }}
              control={<Radio size="small" />}
              label={
                <Stack direction="row" alignItems="center" spacing={1.25} sx={{ width: '100%' }}>
                  <Typography sx={{ flex: 'none', fontSize: fs.body, fontWeight: chosen ? 700 : 500 }}>
                    {option.label}
                  </Typography>
                  {/* It may name a place, whose id can be long. */}
                  <Typography
                    sx={{
                      flex: 1,
                      minWidth: 0,
                      textAlign: 'right',
                      fontSize: fs.help,
                      color: 'text.secondary',
                      overflowWrap: 'anywhere',
                    }}
                  >
                    {option.note}
                  </Typography>
                </Stack>
              }
              slotProps={{ typography: { component: 'div', sx: { flex: 1, minWidth: 0 } } }}
              sx={{
                m: 0,
                pr: 1.5,
                borderRadius: 1.5,
                border: '1px solid',
                borderColor: chosen ? 'primary.main' : 'divider',
                bgcolor: chosen ? alpha(theme.palette.primary.main, 0.08) : 'transparent',
              }}
            />
          );
        })}
      </RadioGroup>
    </>
  );
}

/**
 * Settling: a person says where they found the payload and the order ends that way. The same four
 * choices serve a held mission and an unreadable order; only what each choice is reported as differs.
 *
 * `confirm` adds a box the person ticks before settling, for an order with no record of where its
 * payload went: what they saw on site is then the only evidence. It gates this button only and is
 * not sent to the fleet.
 */
function SettleDialog({
  subtitle,
  reportedAs,
  solutionId,
  notice,
  confirm,
  onClose,
  onSettle,
}: {
  subtitle: string;
  /** What the order is reported upstream as, for each choice. */
  reportedAs: (outcome: SettleOutcome) => string;
  solutionId: string | null;
  /** A note above the choices. */
  notice?: ReactNode;
  /** The words of the box that must be ticked first; none = no box. */
  confirm?: string;
  onClose: () => void;
  onSettle: (outcome: SettleOutcome, place: string | null) => Promise<void>;
}) {
  const { t } = useTranslation('fleet');
  const [choice, setChoice] = useState<SettleOutcome | null>(null);
  const [place, setPlace] = useState('');
  const [confirmed, setConfirmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const overlay = useOverlayDocument(choice === 'elsewhere' && solutionId ? solutionId : undefined);

  const suggestions = useMemo(() => {
    const query = place.trim().toLowerCase();
    return overlay.doc.ports
      .map((p) => p.label || p.id)
      .filter((name) => !query || name.toLowerCase().includes(query))
      .slice(0, SUGGESTED_PORTS);
  }, [overlay.doc.ports, place]);

  const why =
    choice === null
      ? t('held.pickWhere')
      : choice === 'elsewhere' && !place.trim()
        ? t('held.enterPlace')
        : confirm && !confirmed
          ? t('held.unreadable.confirmFirst')
          : null;

  return (
    <FormDialogFrame
      open
      title={t('held.settle')}
      subtitle={subtitle}
      onSubmit={(e) => {
        e.preventDefault();
        if (choice === null || why) return;
        setBusy(true);
        setError(null);
        onSettle(choice, choice === 'elsewhere' ? place.trim() : null)
          .then(onClose)
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('held.settle')}
      submitDisabled={why !== null}
      submitWhy={why ?? undefined}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('held.failed', { reason: error })}</Alert> : undefined}
    >
      {notice && (
        <Alert severity="warning" icon={<WarningIcon fontSize="inherit" />} data-settle-notice>
          {notice}
        </Alert>
      )}
      <WhereChoice
        mark="data-settle-option"
        value={choice}
        onChange={setChoice}
        options={SETTLE_OUTCOMES.map((outcome) => ({
          value: outcome,
          label: t(`held.settleOptions.${outcome}`),
          note: t('held.reportedAs', { outcome: reportedAs(outcome) }),
        }))}
      />
      {choice === 'elsewhere' && (
        <Stack spacing={1}>
          <TextField
            autoFocus
            value={place}
            onChange={(e) => setPlace(e.target.value)}
            placeholder={t('held.placeHint')}
            slotProps={{ htmlInput: { 'data-settle-place': true, 'aria-label': t('held.settleOptions.elsewhere') } }}
          />
          {suggestions.length > 0 && (
            <Stack direction="row" spacing={0.75} flexWrap="wrap" useFlexGap>
              {suggestions.map((name) => (
                <Chip key={name} label={name} size="small" variant="outlined" onClick={() => setPlace(name)} />
              ))}
            </Stack>
          )}
        </Stack>
      )}
      {confirm && (
        <FormControlLabel
          data-settle-confirm
          control={<Checkbox size="small" checked={confirmed} onChange={(e) => setConfirmed(e.target.checked)} />}
          label={<Typography sx={{ fontSize: fs.body }}>{confirm}</Typography>}
          sx={{ m: 0 }}
        />
      )}
    </FormDialogFrame>
  );
}
