import { useEffect, useRef, useState } from 'react';
import { Box, Button, Divider, IconButton, Paper, Stack, Tooltip, Typography } from '@mui/material';
import { useTheme } from '@mui/material/styles';
import {
  ChevronRight as ChevronIcon,
  Close as CloseIcon,
  ExpandMore as UnfoldedIcon,
  Inventory2 as PackageIcon,
  Map as ZoneIcon,
  MyLocation as SeedIcon,
  Speed as SpeedCapIcon,
  StopCircle as StopIcon,
  WarningAmber as WarningIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import type { AlarmLive, Robot } from './fleetTypes';
import type { StopAnswer } from './estop';
import { fleetFailureOf, type FleetFailure } from './fleetRest';
import type { HeldMission } from './heldApi';
import { heldGrounds, heldKeeper, heldPlace, heldSlot } from './heldText';
import OverrideSwitch from './OverrideSwitch';
import PayloadSettleDialog from './PayloadSettleDialog';
import SlotSettleDialog from './SlotSettleDialog';
import DeckSlots from './DeckSlots';
import { deckHolds, type PayloadSettleResult, type PayloadWord, type RobotDeck, type RobotPayload } from './payloadMemory';
import IntakeSection from './IntakeSection';
import BreakerSection from './BreakerSection';
import HintLabel from '../../components/master/HintLabel';
import PoseRequestNotice from './PoseRequestNotice';
import { releaseReasons } from './breaker';
import { popupNotice } from './popupNotice';
import { intakeView } from './intake';
import SelfCheckSection from './SelfCheckSection';
import { selfCheckView } from './selfCheck';
import DriveLimitsSection from './DriveLimitsSection';
import RobotSettingsSection from './RobotSettingsSection';
import type { RobotSettingsLive } from '../master/robotSettingsTypes';
import LinkSection from './LinkSection';
import type { LiveDriveLimits } from './driveLimitsLive';
import { RobotDashboard, RobotStateChips } from './RobotDashboard';
import { alarmGradeMark } from './robotStatus';
import type { SolutionOverride } from './useSolutionOverrides';
import { fs } from '../../theme/tokens';
import { mapPopover, mapPopoverScroll } from '../layout/mapChrome';
import { standingAlarmSentence } from './alarmText';
import { speedCapValue } from './speedCap';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';
import { ROBOT_KINDS, robotKindOf } from '../master/robotKind';
import { useUserName } from '../auth/userNames';

const NO_ALARMS: readonly AlarmLive[] = [];
const NO_HELD: readonly HeldMission[] = [];

/** Height of the popup's own buttons and fold row: it is used by a finger beside the robot. */
const TOUCH = 44;

/** A redirect the robot carries out, as the popup names it. */
export interface PopupRedirect {
  /** The place's name, or its id when unnamed. */
  place: string;
  /** The sender's user id, read as a name here; `null` when the fleet did not record who. */
  by: string | null;
  /** No person sent it: the payload is not its order's, and the site has such a one put away there. */
  putAway: boolean;
}

export interface RobotPopupProps {
  robot: Robot;
  /** Name of the zone the robot is in, looked up in the overlay; `null` when it is in none. */
  zoneLabel: string | null;
  /** Name of the last node of the robot's route, where it is heading; `null` when it has no route. */
  destinationLabel?: string | null;
  /** Where the held payload was sent instead, while the robot carries that out. */
  redirect?: PopupRedirect | null;
  /**
   * Whether there is a pose to show. `false` = not localized and no seed.
   *
   * The popup then sits at the site center instead of on a marker. Without saying so in text the
   * operator would read the robot as being there; an empty zone cell alone cannot tell "outside any
   * zone" from "position unknown".
   */
  poseKnown?: boolean;
  /** The robot's highest-grade active alarm; when present, a reason line is shown. */
  alarm?: AlarmLive | null;
  /** Standing alarms, where a self-check step finds the alarm it raised. */
  alarms?: readonly AlarmLive[];
  /** Names a robot an alarm's sentence speaks of by id. */
  robotName: (robotId: string) => string | null;
  /** Opens the alarm lane's active list from a self-check step's alarm. */
  onOpenAlarms?: () => void;
  /** The held missions locking this robot, one for each payload; a row leads to the list of them. */
  held?: readonly HeldMission[];
  onOpenHeld?: () => void;
  onClose: () => void;
  /**
   * Starts placing a position to send to the robot; the button is hidden when omitted.
   *
   * It lives in the popup because it needs the robot chosen first, which is exactly the state of having
   * picked it on the map. Typing a robot id into a form would mean typing coordinates with the map
   * right there.
   */
  onSendPose?: () => void;
  /** Why no position can be sent now; the button stays visible and disabled. */
  sendPoseBlockedReason?: string;
  /** The fleet's wall clock, for how long ago a position was sent; `null` hides how it went (rewind). */
  wallNowMs?: number | null;
  /** Stops this robot at once; without it the button is not shown. */
  onEmergencyStop?: () => Promise<void>;
  /** Why it cannot be stopped from here now (rewind). */
  emergencyStopBlockedReason?: string;
  /** What the robot says to a stop asked of it; `unseen` while the fleet is out of contact. */
  stopAnswer?: StopAnswer | 'unseen';
  /**
   * Starts placing the stored initial pose, which only this screen draws until the robot reports where
   * it is. It is a detail, apart from sending: the two were easily taken for one another.
   */
  onStartSeeding?: () => void;
  /** Clears a stored seed from the same place. */
  onClearSeed?: () => void;
  hasSeed?: boolean;
  seedBusy?: boolean;
  /** Why no pose can be placed now (rewind); the button stays visible and disabled. */
  seedBlockedReason?: string;
  /**
   * The robot's runtime override (ADR-068); absent means enabled. Robots are the only kind without a
   * design layer, so the value is either an override or absent.
   *
   * Without all three override handlers the enabled row is not shown; like seeding, a feature the
   * caller does not wire gets no space.
   */
  override?: SolutionOverride;
  canOverride?: boolean;
  /** Why the switch cannot be used; may be "nothing to name it by" rather than missing permission. */
  overrideBlockedReason?: string;
  overrideBusy?: boolean;
  onToggleOverride?: (enabled: boolean) => void;
  onSetOverrideReason?: (reason: string) => void;
  onRevertOverride?: () => void;
  /**
   * What the fleet remembers aboard and what the robot's sensor reads (ADR-035); `null`
   * hides the section (a rewind frame recorded before the fleet sent its memory).
   */
  payload?: RobotPayload | null;
  /**
   * A person settles the memory; without it the buttons are not shown. Not hidden by role: the fleet
   * takes any token, since it is whoever stands at the robot who knows.
   */
  onSettlePayload?: (word: PayloadWord) => Promise<PayloadSettleResult>;
  /** Why the memory cannot be settled now (rewind); the buttons stay visible and disabled. */
  payloadBlockedReason?: string;
  /** Lets the robot go from what holds it (see `releaseReasons`); without it the button is not shown. */
  onReleaseBreaker?: () => Promise<void>;
  /** Why the robot cannot be released now (rewind). */
  breakerBlockedReason?: string;
  /** Where a refused settlement sends the person when the robot's work is under way, not held. */
  onOpenOrders?: () => void;
  /**
   * Reads the limits the robot reports it drives by; without it the drive limits section is not
   * shown and the speed gauge has no scale (rewind).
   */
  loadDriveLimits?: (signal: AbortSignal) => Promise<LiveDriveLimits>;
  /** Reads what the robot makes of its model's settings; without it the row is not shown. */
  loadSettings?: (signal: AbortSignal) => Promise<RobotSettingsLive>;
  /**
   * Starts following the robot (navigation mode); the button is hidden when omitted. It is the
   * popup's main action: a person beside the robot opens it to bring the robot onto a node.
   */
  onFollow?: () => void;
  /** Why following cannot start now (no pose); the button stays visible and disabled. */
  followBlockedReason?: string;
  /** The robot's master data `robot_kind`; nothing is shown for a robot not in master data. */
  kind?: string | null;
}

/**
 * A robot's dashboard on the map, read like a car's: speed, battery, localization, load and alarm at
 * a glance, then what waits on a person, then the details folded away, then what a person can do.
 *
 * The roster holds the same values, but here they are read **together with the position**: the
 * operator should not have to find the same name again in the list to see the battery of the robot
 * stopped in that corner. It is also the screen a person holds beside the robot (a robot's own
 * screen, a tablet), so the cells are large enough to read at arm's length and every control is a
 * finger's height.
 */
export default function RobotPopup({
  robot,
  zoneLabel,
  destinationLabel = null,
  redirect = null,
  poseKnown = true,
  alarm = null,
  alarms = NO_ALARMS,
  robotName,
  onOpenAlarms,
  held = NO_HELD,
  onOpenHeld,
  onClose,
  onSendPose,
  sendPoseBlockedReason,
  wallNowMs = null,
  onEmergencyStop,
  emergencyStopBlockedReason,
  stopAnswer = 'none',
  onStartSeeding,
  onClearSeed,
  hasSeed = false,
  seedBusy = false,
  seedBlockedReason,
  override,
  canOverride = false,
  overrideBlockedReason,
  overrideBusy = false,
  onToggleOverride,
  onSetOverrideReason,
  onRevertOverride,
  payload = null,
  onSettlePayload,
  payloadBlockedReason,
  onReleaseBreaker,
  breakerBlockedReason,
  onOpenOrders,
  loadDriveLimits,
  loadSettings,
  onFollow,
  followBlockedReason,
  kind,
}: RobotPopupProps) {
  const { t } = useTranslation('fleet');
  const { t: tSolution } = useTranslation('solution');
  const theme = useTheme();
  const senderName = useUserName(redirect?.by ?? null);
  const [settling, setSettling] = useState<Settling | null>(null);
  const [detailsOpen, setDetailsOpen] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [stopFailure, setStopFailure] = useState<FleetFailure | null>(null);
  /** The fleet took a stop of this robot, and no frame has told what the robot made of it yet. */
  const [stopTaken, setStopTaken] = useState(stopAnswer === 'asked');
  // The frame's word replaces what the press was answered with. Contact lost is no word: what to do at
  // the robot stands then more than ever.
  const [heardAnswer, setHeardAnswer] = useState(stopAnswer);
  if (heardAnswer !== stopAnswer) {
    setHeardAnswer(stopAnswer);
    if (stopAnswer !== 'unseen') {
      setStopTaken(stopAnswer === 'asked');
      setStopFailure(null);
    }
  }
  const stopBlocked = emergencyStopBlockedReason ?? (stopAnswer === 'stands' ? t('estopStatus.alreadyStopped') : undefined);
  const stopNote = ((): { text: string; urgent: boolean } | null => {
    if (stopBlocked !== undefined) return null;
    if (stopAnswer === 'unanswered') return { text: t('estopStatus.stopUnanswered'), urgent: true };
    if (stopFailure?.kind === 'refused') return { text: t('estopStatus.stopFailed', { reason: stopFailure.detail }), urgent: true };
    if (stopFailure) return { text: t('estopStatus.stopNoAnswer'), urgent: true };
    if (stopTaken && stopAnswer === 'unseen') return { text: t('estopStatus.stopUnseen'), urgent: true };
    return stopTaken ? { text: t('estopStatus.stopAsked'), urgent: false } : null;
  })();
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const foldRef = useRef<HTMLButtonElement | null>(null);
  // Opened in a popup already held to the map's height, the details would grow below the visible
  // part and the press would seem to do nothing: the fold row is scrolled to the top instead.
  useEffect(() => {
    const region = scrollRef.current;
    const row = foldRef.current;
    if (!detailsOpen || !region || !row || typeof region.scrollTo !== 'function') return;
    region.scrollTo({ top: row.offsetTop, behavior: 'smooth' });
  }, [detailsOpen]);
  // Whether the site keeps this robot enabled (ADR-068); a rewind segment without the field reads as enabled.
  const inService = robot.enabled !== false;
  const overrideWired = Boolean(onToggleOverride && onSetOverrideReason && onRevertOverride);
  const alarmMark = alarm ? alarmGradeMark(alarm.grade) : null;
  // The alarm's sentence takes the text tokens: full-strength orange is 2.7:1 on white.
  const alarmColor = !alarmMark
    ? theme.palette.text.secondary
    : alarmMark.tone === 'error'
      ? theme.palette.probe.errorText
      : theme.palette.probe.warningText;
  const mismatch = payload !== null && payload.mismatch !== null;
  // Which slot holds what is not on the dashboard, so it stays in view while there is anything to say.
  const payloadInView = mismatch || (payload?.deck != null && deckHolds(payload.deck));
  // A self-check still running or ended short of a pass explains why the robot is standing, so it
  // stays in view; a passed check, or none, is a detail.
  const checkInView = !['allPassed', 'unknown'].includes(selfCheckView(robot.selfCheck).headline);
  // Intake held back explains why the robot gets no work, so it stays in view; all met, or met where
  // judged or confirmed, is a detail. A frame without intake shows no section rather than a guess.
  const intake = robot.intake ?? null;
  const intakeInView =
    intake !== null && !['met', 'unjudged', 'unconfirmed'].includes(intakeView(intake).headline);

  const settleActs = onSettlePayload && {
    robot: robot.serialNumber ?? robot.robotId.slice(0, 8),
    onSettle: onSettlePayload,
    onOpenHeld: () => onOpenHeld?.(),
    onOpenOrders: () => onOpenOrders?.(),
    onClose: () => setSettling(null),
  };

  // What the fold holds, named on its row so a person knows whether to open it.
  const folded = [
    payload && !payloadInView ? t('payload.title') : null,
    intake && !intakeInView ? t('intake.title') : null,
    checkInView ? null : t('selfCheck.title'),
    robot.link ? t('link.title') : null,
    loadDriveLimits ? tSolution('driveLimits.live.title') : null,
    loadSettings ? tSolution('robotSettings.tab') : null,
    onStartSeeding ? t('seed.stored') : null,
    overrideWired ? t('override.use') : null,
  ].filter((name): name is string => name !== null);

  return (
    <Paper elevation={0} sx={{ ...mapPopover, width: 320 }}>
      {/*
       * Head in two lines: the name with close, then the status, mode and unavailable marks, which
       * wrap. A long name wraps whole rather than losing its end, and close never leaves the line.
       */}
      <Stack
        spacing={0.5}
        data-popup-head
        sx={{ pl: 1.5, pr: 0.75, pt: 0.75, pb: 1, bgcolor: 'grey.900', color: 'common.white' }}
      >
        <Stack direction="row" alignItems="flex-start" spacing={1}>
          <Stack direction="row" alignItems="baseline" spacing={0.75} useFlexGap flexWrap="wrap" sx={{ minWidth: 0, flex: 1, pt: 0.5 }}>
            <Typography sx={{ fontSize: fs.panelTitle, fontWeight: 700, overflowWrap: 'anywhere', minWidth: 0 }}>
              {robot.serialNumber ?? robot.robotId.slice(0, 8)}
            </Typography>
            {/* The map mark shows the kind by shape; this names it, as two arm kinds share one glyph. */}
            {kind && (ROBOT_KINDS as readonly string[]).includes(kind) && (
              <Typography noWrap data-popup-kind sx={{ fontSize: fs.caption, color: 'grey.400', flex: 'none' }}>
                {tSolution(`robots.kind.${robotKindOf(kind)}`)}
              </Typography>
            )}
          </Stack>
          <IconButton onClick={onClose} aria-label={t('popup.close')} sx={{ color: 'inherit', p: 0.875, flex: 'none' }}>
            <CloseIcon sx={{ fontSize: 18 }} />
          </IconButton>
        </Stack>
        <RobotStateChips robot={robot} onDark wrap />
      </Stack>
      {/*
       * Body in groups split by rules rather than boxes: the dashboard and what waits on a person,
       * the details folded below, then what a person can do to the robot. Only the first two scroll
       * when the popup is held to the map's height; the head and the actions stay in reach.
       */}
      <Box ref={scrollRef} data-popup-scroll sx={{ ...mapPopoverScroll, position: 'relative' }}>
        <Stack spacing={1.25} sx={{ p: 1.5 }}>
          <RobotDashboard robot={robot} alarm={alarm} robotName={robotName} payload={payload} loadDriveLimits={loadDriveLimits} />
          {/* Why it stopped: the most urgent standing alarm in words. */}
          {alarm && (
            <Tooltip title={standingAlarmSentence(t, alarm, robotName)}>
              <Typography
                noWrap
                data-robot-alarm
                sx={{ fontSize: fs.caption, fontWeight: 600, minWidth: 0, color: alarmMark ? alarmColor : undefined }}
              >
                {standingAlarmSentence(t, alarm, robotName)}
              </Typography>
            </Tooltip>
          )}
          {wallNowMs !== null && (
            <PoseRequestNotice request={robot.poseRequest ?? null} localized={robot.livePose !== null} nowMs={wallNowMs} />
          )}
          {/*
           * Only while an emergency stop is active. The standard names who can release it (VDA5050
           * `activeEmergencyStop`), which decides the operator's next action: releasing on site and
           * releasing remotely are different jobs. The row is hidden otherwise, to avoid a standing worry.
           */}
          {robot.estopRelease && (
            <Stack direction="row" alignItems="center" spacing={1}>
              <Typography sx={{ fontSize: fs.caption, color: 'error.main', flex: 'none' }}>
                {t('popup.estop')}
              </Typography>
              <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 700, ml: 'auto', color: 'error.main' }}>
                {robot.estopRelease === 'Remote' ? t('estop.Remote') : t('estop.Manual')}
              </Typography>
            </Stack>
          )}
          {/* Only while the robot holds the fleet's flow cap, the words of the map's corner badge. */}
          {typeof robot.speedCapMps === 'number' && (
            <Stack direction="row" alignItems="center" spacing={0.75} data-popup-speed-cap sx={{ minWidth: 0 }}>
              <SpeedCapIcon sx={{ fontSize: 15, color: 'info.main', flex: 'none' }} />
              <Typography noWrap sx={{ fontSize: fs.caption, minWidth: 0 }}>
                {t('popup.speedCap')}
              </Typography>
              <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, ml: 'auto', flex: 'none' }}>
                {speedCapValue(t, robot.speedCapMps)}
              </Typography>
            </Stack>
          )}
          {/* Sent elsewhere: the destination below is then that place, not the order's own. */}
          {redirect && (
            <Tooltip
              title={
                redirect.putAway
                  ? t('popup.putAwayWhy')
                  : redirect.by === null
                    ? t('popup.redirectByUnknown')
                    : t('popup.redirectBy', {
                        // While the name is on its way, or when it could not be read, the id is not shown.
                        name: senderName === undefined ? '…' : (senderName ?? t('popup.unknownUser')),
                      })
              }
            >
              <Stack direction="row" alignItems="center" spacing={0.75} data-popup-redirect sx={{ minWidth: 0 }}>
                <PackageIcon sx={{ fontSize: 15, color: 'probe.textFaint', flex: 'none' }} />
                <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, minWidth: 0 }}>
                  {t(redirect.putAway ? 'popup.putAway' : 'popup.redirect', { place: redirect.place })}
                </Typography>
              </Stack>
            </Tooltip>
          )}
          {/* Where it is and where it is heading; an unknown pose has no zone to name, and with neither
              a zone nor a destination the line is left out rather than drawn empty. */}
          {((poseKnown && zoneLabel) || destinationLabel) && (
            <Stack direction="row" alignItems="center" spacing={0.75} sx={{ minWidth: 0 }}>
              <ZoneIcon sx={{ fontSize: 15, color: 'probe.textFaint', flex: 'none' }} />
              <Typography noWrap data-popup-where sx={{ fontSize: fs.caption, color: 'text.secondary', minWidth: 0 }}>
                {[
                  poseKnown && zoneLabel ? `${t('popup.zone')} ${zoneLabel}` : null,
                  destinationLabel ? t('map.destination', { name: destinationLabel }) : null,
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </Typography>
            </Stack>
          )}
          {/* Locked by a held mission: the robot takes no other work until a person acts on it there. */}
          {held.map((row) => (
            <HeldNotice key={row.mission_id} row={row} keeper={heldKeeper(held, row)} wallNowMs={wallNowMs} onOpen={onOpenHeld} />
          ))}
          <BreakerSection
            key={`breaker-${robot.robotId}`}
            robot={robot.serialNumber ?? robot.robotId.slice(0, 8)}
            reasons={releaseReasons(alarms, robot.robotId)}
            onRelease={onReleaseBreaker}
            blockedReason={breakerBlockedReason}
          />
          {payload && payloadInView && (
            <PayloadSection
              payload={payload}
              blockedReason={payloadBlockedReason}
              onConfirm={onSettlePayload ? setSettling : undefined}
            />
          )}
          {intake && intakeInView && (
            <IntakeSection
              key={`intake-${robot.robotId}`}
              intake={intake}
              robotId={robot.robotId}
              alarms={alarms}
              robotName={robotName}
              onOpenAlarms={onOpenAlarms}
            />
          )}
          {checkInView && (
            <SelfCheckSection
              // A fold opened on one robot does not carry over to the next one picked.
              key={robot.robotId}
              check={robot.selfCheck}
              robotId={robot.robotId}
              alarms={alarms}
              robotName={robotName}
              onOpenAlarms={onOpenAlarms}
            />
          )}
        </Stack>
        {folded.length > 0 && (
          <>
            <Divider />
            <Stack
              component="button"
              type="button"
              direction="row"
              alignItems="center"
              spacing={0.75}
              ref={foldRef}
              aria-expanded={detailsOpen}
              data-popup-details={detailsOpen ? 'open' : 'folded'}
              onClick={() => setDetailsOpen(!detailsOpen)}
              sx={{
                width: '100%',
                minHeight: TOUCH,
                px: 1.5,
                border: 0,
                bgcolor: 'transparent',
                color: 'text.secondary',
                font: 'inherit',
                textAlign: 'left',
                cursor: 'pointer',
                '&:hover': { bgcolor: 'action.hover' },
              }}
            >
              {detailsOpen ? (
                <UnfoldedIcon sx={{ fontSize: 16, flex: 'none' }} />
              ) : (
                <ChevronIcon sx={{ fontSize: 16, flex: 'none' }} />
              )}
              <Typography sx={{ fontSize: fs.caption, fontWeight: 600, flex: 'none' }}>{t('popup.details')}</Typography>
              <Typography noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint', minWidth: 0 }}>
                {folded.join(' · ')}
              </Typography>
            </Stack>
            {detailsOpen && (
              <Stack spacing={1.1} sx={{ px: 1.5, pb: 1.5 }}>
                {payload && !payloadInView && (
                  <PayloadSection
                    payload={payload}
                    blockedReason={payloadBlockedReason}
                    onConfirm={onSettlePayload ? setSettling : undefined}
                  />
                )}
                {intake && !intakeInView && (
                  <IntakeSection
                    key={`intake-${robot.robotId}`}
                    intake={intake}
                    robotId={robot.robotId}
                    alarms={alarms}
                    robotName={robotName}
                    onOpenAlarms={onOpenAlarms}
                  />
                )}
                {!checkInView && (
                  <SelfCheckSection
                    key={robot.robotId}
                    check={robot.selfCheck}
                    robotId={robot.robotId}
                    alarms={alarms}
                    robotName={robotName}
                    onOpenAlarms={onOpenAlarms}
                  />
                )}
                {robot.link && <LinkSection link={robot.link} />}
                {/* Keyed apart from the self-check beside it: siblings sharing a key are duplicated on update. */}
                {loadDriveLimits && <DriveLimitsSection key={`drive-${robot.robotId}`} load={loadDriveLimits} />}
                {loadSettings && (
                  <RobotSettingsSection key={`settings-${robot.robotId}`} robot={robot.serialNumber ?? ''} load={loadSettings} />
                )}
                {onStartSeeding && (
                  <Stack direction="row" alignItems="center" spacing={0.75} data-popup-seed>
                    <Typography component="span" sx={{ fontSize: fs.caption, color: 'text.secondary', flex: 1, minWidth: 0 }}>
                      <HintLabel label={t('seed.stored')} hint={t('seed.storedHint')} />
                    </Typography>
                    <Tooltip title={seedBlockedReason ?? ''}>
                      <span>
                        <Button
                          size="small"
                          variant="outlined"
                          color="inherit"
                          disabled={seedBusy || seedBlockedReason !== undefined}
                          onClick={onStartSeeding}
                          sx={{ fontSize: fs.help, whiteSpace: 'nowrap' }}
                        >
                          {t(hasSeed ? 'seed.replace' : 'seed.place')}
                        </Button>
                      </span>
                    </Tooltip>
                    {hasSeed && onClearSeed && (
                      <Button
                        size="small"
                        color="inherit"
                        disabled={seedBusy || seedBlockedReason !== undefined}
                        onClick={onClearSeed}
                        sx={{ fontSize: fs.help, flex: 'none' }}
                      >
                        {t('seed.clear')}
                      </Button>
                    )}
                  </Stack>
                )}
                {/*
                 * Enabled is a different axis from the status chip, so it has its own row: what the robot
                 * reports (maintenance, fault) and what a person decided (enabled) stay apart so the
                 * operator knows who caused the state.
                 */}
                {overrideWired && (
                  <Stack spacing={0.5}>
                    <OverrideSwitch
                      enabled={inService}
                      // Robots have no design layer (ADR-068); absent means enabled, so the design value to
                      // revert to is always enabled.
                      design
                      override={override}
                      canWrite={canOverride}
                      blockedReason={overrideBlockedReason}
                      busy={overrideBusy}
                      onToggle={(next) => onToggleOverride?.(next)}
                      onSetReason={(reason) => onSetOverrideReason?.(reason)}
                      onRevert={() => onRevertOverride?.()}
                    />
                    {/*
                     * A disabled robot keeps carrying its current load; without saying so the operator
                     * would read "disabled" as "stopped".
                     */}
                    {!inService && (
                      <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }} data-robot-off-note>
                        {t('override.robotNote')}
                      </Typography>
                    )}
                  </Stack>
                )}
              </Stack>
            )}
          </>
        )}
      </Box>
      {(onFollow || onSendPose || onEmergencyStop) && (
        <>
          <Divider />
          <Stack spacing={0.75} sx={{ p: 1.5 }}>
            {onFollow && (
              <Tooltip title={followBlockedReason ?? ''}>
                <span>
                  <Button
                    variant="contained"
                    fullWidth
                    disabled={Boolean(followBlockedReason)}
                    onClick={onFollow}
                    data-popup-follow
                    sx={{ minHeight: TOUCH, fontSize: fs.label }}
                  >
                    {t('nav.follow')}
                  </Button>
                </span>
              </Tooltip>
            )}
            {/* Side by side: every row here is height taken from what waits on a person above. */}
            <Stack direction="row" spacing={0.75}>
              {onSendPose && (
                <Tooltip title={sendPoseBlockedReason ?? ''}>
                  <span style={{ flex: 1 }}>
                    <Button
                      variant="outlined"
                      color="inherit"
                      fullWidth
                      disabled={sendPoseBlockedReason !== undefined}
                      startIcon={<SeedIcon sx={{ fontSize: 16 }} />}
                      onClick={onSendPose}
                      data-popup-send-pose
                      sx={{ minHeight: TOUCH, fontSize: fs.label }}
                    >
                      {t('poseSend.action')}
                    </Button>
                  </span>
                </Tooltip>
              )}
              {/* Not asked first: the robot stands, which is the safe side, and a question costs the seconds that matter. */}
              {onEmergencyStop && (
                <Tooltip title={stopBlocked ?? ''}>
                  <span style={{ flex: 1 }}>
                    <Button
                      variant="outlined"
                      color="error"
                      fullWidth
                      disabled={stopping || stopBlocked !== undefined}
                      startIcon={<StopIcon sx={{ fontSize: 16 }} />}
                      onClick={() => {
                        setStopping(true);
                        setStopFailure(null);
                        setStopTaken(false);
                        onEmergencyStop()
                          .then(() => setStopTaken(true))
                          .catch((err: unknown) => setStopFailure(fleetFailureOf(err)))
                          .finally(() => setStopping(false));
                      }}
                      data-popup-estop
                      sx={{ minHeight: TOUCH, fontSize: fs.label }}
                    >
                      {t('estopStatus.stopRobot')}
                    </Button>
                  </span>
                </Tooltip>
              )}
            </Stack>
            {stopNote && (
              <Typography
                role={stopNote.urgent ? 'alert' : 'status'}
                data-popup-estop-answer
                sx={{ fontSize: fs.caption, fontWeight: 600, color: stopNote.urgent ? 'error.main' : 'text.secondary' }}
              >
                {stopNote.text}
              </Typography>
            )}
          </Stack>
        </>
      )}
      {payload && settleActs && settling !== null &&
        (typeof settling === 'boolean' ? (
          <PayloadSettleDialog {...settleActs} payload={payload} aboard={settling} held={held.length > 0} />
        ) : (
          <SlotSettleDialog {...settleActs} payload={payload} deck={payload.deck ?? settling} held={held} />
        ))}
    </Paper>
  );
}

/**
 * What a person is about to say of the payload: whether one is aboard a robot of one slot, or the deck
 * whose slots they choose from. The dialog keeps to that deck if the robot comes to work by none, and
 * the fleet's refusal then says so.
 */
type Settling = boolean | RobotDeck;

/** A held mission of the robot: which order, in which slot, which one comes before it, and where its payload is by what grounds. */
function HeldNotice({
  row,
  keeper,
  wallNowMs,
  onOpen,
}: {
  row: HeldMission;
  /** The held mission that keeps the robot standing, to be dealt with before this one. */
  keeper: HeldMission | null;
  wallNowMs: number | null;
  onOpen?: () => void;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const slot = heldSlot(t, row);
  const grounds = heldGrounds(t, row, wallNowMs);
  return (
    <Tooltip title={onOpen ? t('held.view') : ''}>
      <Stack
        spacing={0.5}
        data-popup-held={row.mission_id}
        {...buttonProps(onOpen)}
        sx={{ ...popupNotice(theme), ...FOCUS_RING, cursor: onOpen ? 'pointer' : 'default' }}
      >
        <Stack direction="row" alignItems="center" spacing={1}>
          <PackageIcon sx={{ fontSize: 15, color: 'warning.dark', flex: 'none' }} />
          <Typography sx={{ fontSize: fs.caption, fontWeight: 700, color: 'warning.dark', flex: 'none' }}>
            {t('held.lock')}
          </Typography>
          {slot && (
            <Typography noWrap title={slot} data-popup-held-slot sx={{ fontSize: fs.caption, fontWeight: 600, minWidth: 0 }}>
              {slot}
            </Typography>
          )}
          <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, ml: 'auto' }}>
            {row.external_id}
          </Typography>
          {onOpen && <ChevronIcon sx={{ fontSize: 14, color: 'probe.textFaint', flex: 'none' }} />}
        </Stack>
        {keeper && (
          <Typography data-popup-held-keeper sx={{ fontSize: fs.help, fontWeight: 600, color: 'probe.warningText', overflowWrap: 'anywhere' }}>
            {`${t('held.keeper.label')} · ${keeper.external_id}`}
          </Typography>
        )}
        {/* The popup stands at the robot, so where the robot is goes without saying. */}
        {grounds && (
          <Typography
            component="span"
            data-popup-held-grounds={grounds.check ? 'check' : 'confirmed'}
            sx={{ fontSize: fs.help, color: 'text.secondary', overflowWrap: 'anywhere' }}
          >
            {`${heldPlace(t, row, { node: false })} · ${grounds.text}`}
            {grounds.check && (
              <Box component="span" sx={{ fontWeight: 700, color: 'probe.warningText' }}>
                {` · ${t('held.grounds.check')}`}
              </Box>
            )}
          </Typography>
        )}
      </Stack>
    </Tooltip>
  );
}

/**
 * The payload section: the fleet's memory beside the robot's sensor, a disagreement in words, and a
 * person's settlement. A mismatch is the fleet's alarm, not a comparison made here.
 */
function PayloadSection({
  payload,
  blockedReason,
  onConfirm,
}: {
  payload: RobotPayload;
  blockedReason?: string;
  onConfirm?: (settling: Settling) => void;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const word = (v: boolean) => t(v ? 'payload.aboard' : 'payload.empty');
  const mismatch = payload.mismatch !== null;
  const { deck } = payload;
  return (
    <Stack
      spacing={0.75}
      data-popup-payload={payload.mismatch ?? (payload.aboard || (deck?.laden ?? 0) > 0 ? 'laden' : 'empty')}
      // A mismatch waits on a person; a payload that agrees is one more plain section.
      sx={mismatch ? popupNotice(theme) : undefined}
    >
      <Stack direction="row" alignItems="center" spacing={0.75}>
        <PackageIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
        <Typography sx={{ fontSize: fs.caption, fontWeight: 600, color: 'text.secondary', flex: 1 }}>
          {t('payload.title')}
        </Typography>
        {mismatch && (
          <Box
            component="span"
            sx={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 0.375,
              px: 0.625,
              height: 17,
              borderRadius: 0.75,
              fontSize: fs.badge,
              fontWeight: 700,
              color: 'warning.dark',
              border: '1px solid',
              borderColor: 'warning.dark',
            }}
          >
            <WarningIcon sx={{ fontSize: 11 }} />
            {t('payload.mismatch')}
          </Box>
        )}
      </Stack>
      {deck && <DeckSlots deck={deck} />}
      {!deck && (
        <Box sx={{ display: 'grid', gridTemplateColumns: 'auto 1fr', columnGap: 1.25, rowGap: 0.375 }}>
          <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('payload.memory')}</Typography>
          <Typography sx={{ fontSize: fs.caption, fontWeight: 600, textAlign: 'right' }} data-payload-memory>
            {word(payload.aboard)}
          </Typography>
          <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('payload.sensor')}</Typography>
          <Tooltip title={payload.sensor === null ? t('payload.noSensorTip') : ''}>
            <Typography
              data-payload-sensor
              sx={{
                fontSize: fs.caption,
                fontWeight: 600,
                textAlign: 'right',
                color: payload.sensor === null ? 'probe.textFaint' : undefined,
              }}
            >
              {payload.sensor === null ? t('payload.noSensor') : word(payload.sensor)}
            </Typography>
          </Tooltip>
        </Box>
      )}
      {payload.mismatch && (
        <Typography sx={{ fontSize: fs.help, fontWeight: 600, color: 'warning.dark' }}>
          {t(payload.mismatch === 'unexpected' ? 'payload.unexpectedLine' : 'payload.missingLine')}
        </Typography>
      )}
      {onConfirm && (
        <Tooltip title={blockedReason ?? t('payload.confirmTip')}>
          <Box sx={{ display: 'grid', gridTemplateColumns: deck ? '1fr' : '1fr 1fr', gap: 0.75 }}>
            {/* Of several slots the person says first which they looked at, so there is no answer to press yet. */}
            {deck && (
              <Button
                variant="outlined"
                color="inherit"
                size="small"
                disabled={blockedReason !== undefined}
                onClick={() => onConfirm(deck)}
                data-payload-confirm="deck"
                sx={{ fontSize: fs.help }}
              >
                {t('payload.deck.confirm')}
              </Button>
            )}
            {(deck ? [] : [true, false]).map((aboard) => (
              <Button
                key={String(aboard)}
                variant="outlined"
                color="inherit"
                size="small"
                disabled={blockedReason !== undefined}
                onClick={() => onConfirm(aboard)}
                data-payload-confirm={aboard ? 'aboard' : 'empty'}
                sx={{ fontSize: fs.help, px: 0.5, minWidth: 0, whiteSpace: 'nowrap' }}
              >
                {t(aboard ? 'payload.confirmAboard' : 'payload.confirmEmpty')}
              </Button>
            ))}
          </Box>
        </Tooltip>
      )}
    </Stack>
  );
}
