import { useState } from 'react';
import { Box, Button, Divider, IconButton, Paper, Stack, Tooltip, Typography } from '@mui/material';
import { alpha, useTheme, type Theme } from '@mui/material/styles';
import {
  BatteryStd as BatteryIcon,
  ChevronRight as ChevronIcon,
  Close as CloseIcon,
  Inventory2 as PackageIcon,
  Map as ZoneIcon,
  MyLocation as SeedIcon,
  WarningAmber as WarningIcon,
  Wifi as WifiIcon,
  WifiOff as WifiOffIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import type { AlarmLive, Robot } from './fleetTypes';
import type { HeldMission } from './heldApi';
import OverrideSwitch from './OverrideSwitch';
import PayloadSettleDialog from './PayloadSettleDialog';
import type { PayloadSettleResult, RobotPayload } from './payloadMemory';
import SelfCheckSection from './SelfCheckSection';
import DriveLimitsSection from './DriveLimitsSection';
import type { LiveDriveLimits } from './driveLimitsLive';
import { STATUS_TONE, alarmGradeMark, modeIsTrustworthy, modeMark } from './robotStatus';
import type { SolutionOverride } from './useSolutionOverrides';
import { fs } from '../../theme/tokens';
import { mapPopover } from '../layout/mapChrome';
import { alarmSentence } from './alarmText';

const NO_ALARMS: readonly AlarmLive[] = [];

/**
 * A line waiting on a person (a held lock, a payload mismatch): a warning left edge on a light tint,
 * as the map marks a notice, rather than a box drawn inside the popup's own box.
 */
function popupNotice(theme: Theme) {
  return {
    px: 1.1,
    py: 0.875,
    borderRadius: 1,
    bgcolor: alpha(theme.palette.warning.main, theme.palette.mode === 'dark' ? 0.12 : 0.07),
    boxShadow: `inset 3px 0 0 ${theme.palette.warning.main}`,
  } as const;
}

export interface RobotPopupProps {
  robot: Robot;
  /** Name of the zone the robot is in, looked up in the overlay; `—` when none. */
  zoneLabel: string | null;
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
  /** Opens the alarm lane's active list from a self-check step's alarm. */
  onOpenAlarms?: () => void;
  /** The held mission locking this robot (TASK-169); a row leads to it. */
  held?: HeldMission | null;
  onOpenHeld?: () => void;
  onClose: () => void;
  /**
   * Starts setting the initial pose; the button is hidden when omitted (the caller decides RBAC).
   *
   * It lives in the popup because setting an initial pose first requires choosing the robot, which is
   * exactly the state of having picked it on the map. Typing a robot id into a form would mean typing
   * coordinates with the map right there.
   */
  onStartSeeding?: () => void;
  /** Clears a stored seed from the same place. */
  onClearSeed?: () => void;
  hasSeed?: boolean;
  seedBusy?: boolean;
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
  onSettlePayload?: (aboard: boolean) => Promise<PayloadSettleResult>;
  /** Why the memory cannot be settled now (rewind); the buttons stay visible and disabled. */
  payloadBlockedReason?: string;
  /** Where a refused settlement sends the person when the robot's work is under way, not held. */
  onOpenOrders?: () => void;
  /** Reads the limits the robot reports it drives by; without it the section is not shown (rewind). */
  loadDriveLimits?: (signal: AbortSignal) => Promise<LiveDriveLimits>;
}

/**
 * Popup with a robot's details on the map.
 *
 * The roster holds the same values, but here they are read **together with the position**: the
 * operator should not have to find the same name again in the list to see the battery of the robot
 * stopped in that corner.
 */
export default function RobotPopup({
  robot,
  zoneLabel,
  poseKnown = true,
  alarm = null,
  alarms = NO_ALARMS,
  onOpenAlarms,
  held = null,
  onOpenHeld,
  onClose,
  onStartSeeding,
  onClearSeed,
  hasSeed = false,
  seedBusy = false,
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
  onOpenOrders,
  loadDriveLimits,
}: RobotPopupProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const [settling, setSettling] = useState<boolean | null>(null);
  const tone = robot.status ? (STATUS_TONE[robot.status] ?? 'disabled') : 'disabled';
  const battery = robot.battery === null ? null : Math.round(robot.battery * 100);
  const batteryColor =
    battery === null || battery >= 40
      ? theme.palette.success.main
      : battery >= 20
        ? theme.palette.warning.main
        : theme.palette.error.main;
  // Connection is not a separate signal but derived from the roster status: a robot whose reports
  // stopped is Offline, so that alone reads as disconnected.
  const offline = robot.status === 'Offline';
  // A "manual" seen in the list must not vanish in the popup; it is the selected robot's detail and
  // states the same facts. Placed left of the status chip.
  const mark = modeIsTrustworthy(robot.runState) ? modeMark(robot.mode) : null;
  const markColor = mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);
  /**
   * Whether the site keeps this robot enabled (ADR-068). `undefined` = rewind segment recorded before
   * the field existed, read as enabled.
   *
   * **A separate axis from status.** A robot disabled mid-task keeps carrying its load, so it can be
   * `Working` and disabled at once; the chip therefore sits **beside** the status chip rather than
   * replacing it (maintenance is reported by the robot, enabled is decided by a person).
   */
  const inService = robot.enabled !== false;
  const overrideWired = Boolean(onToggleOverride && onSetOverrideReason && onRevertOverride);
  const alarmMark = alarm ? alarmGradeMark(alarm.grade) : null;
  const alarmColor = alarmMark ? theme.palette[alarmMark.tone].main : theme.palette.text.secondary;

  return (
    <Paper elevation={0} sx={{ ...mapPopover, width: 240 }}>
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        spacing={1}
        sx={{ px: 1.5, py: 1.25, bgcolor: 'grey.900', color: 'common.white' }}
      >
        <Typography noWrap sx={{ fontSize: fs.body, fontWeight: 700 }}>
          {robot.serialNumber ?? robot.robotId.slice(0, 8)}
        </Typography>
        <Stack direction="row" alignItems="center" spacing={1}>
          {!inService && (
            <Box
              component="span"
              data-robot-unavailable
              sx={{
                px: 0.625,
                height: 18,
                lineHeight: '18px',
                borderRadius: 0.75,
                fontSize: fs.badge,
                fontWeight: 700,
                whiteSpace: 'nowrap',
                border: '1px dashed',
                borderColor: 'grey.500',
                color: 'grey.300',
              }}
            >
              {t('override.unavailable')}
            </Box>
          )}
          {mark && (
            <Box
              component="span"
              sx={{
                px: 0.625,
                height: 18,
                lineHeight: '18px',
                borderRadius: 0.75,
                fontSize: fs.badge,
                fontWeight: 700,
                whiteSpace: 'nowrap',
                ...(markColor
                  ? { bgcolor: markColor, color: 'common.white' }
                  : { border: '1px dashed', borderColor: 'grey.500', color: 'grey.300' }),
              }}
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
              bgcolor: alpha(
                tone === 'disabled' ? theme.palette.grey[500] : theme.palette[tone].main,
                0.85,
              ),
            }}
          >
            {robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
          </Box>
          <IconButton
            onClick={onClose}
            aria-label={t('popup.close')}
            sx={{ color: 'inherit', p: 0.25 }}
          >
            <CloseIcon sx={{ fontSize: 15 }} />
          </IconButton>
        </Stack>
      </Stack>
      {/*
       * Body in three groups split by rules rather than boxes: what the robot is now (alarm, stop,
       * battery, place, link, anything waiting on a person), its details folded below, then what a
       * person can do to it.
       */}
      <Stack spacing={1.1} sx={{ p: 1.5 }}>
        {/* Why it stopped: the most urgent standing alarm (grade text and reason). */}
        {alarm && (
          <Stack direction="row" alignItems="center" spacing={0.75} data-robot-alarm sx={{ minWidth: 0 }}>
            <Box
              component="span"
              sx={{
                flex: 'none',
                px: 0.625,
                height: 18,
                lineHeight: '16px',
                borderRadius: 0.75,
                fontSize: fs.badge,
                fontWeight: 700,
                color: alarmColor,
                border: `1px solid ${alarmColor}`,
              }}
            >
              {alarmMark ? t(alarmMark.labelKey) : alarm.grade}
            </Box>
            <Tooltip title={alarmSentence(t, alarm.code, alarm.params, alarm.message)}>
              <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, minWidth: 0 }}>
                {alarmSentence(t, alarm.code, alarm.params, alarm.message)}
              </Typography>
            </Tooltip>
          </Stack>
        )}
        {/*
         * Only while an emergency stop is active. The standard names who can release it (VDA5050
         * `activeEmergencyStop`), which decides the operator's next action: releasing on site and
         * releasing remotely are different jobs. The row is hidden otherwise, to avoid a standing worry.
         */}
        {robot.estopRelease && (
          <Stack direction="row" alignItems="center" spacing={1}>
            <Box sx={{ width: 15, flex: 'none' }} />
            <Typography sx={{ fontSize: fs.caption, color: 'error.main', width: 36, flex: 'none' }}>
              {t('popup.estop')}
            </Typography>
            <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 700, ml: 'auto', color: 'error.main' }}>
              {robot.estopRelease === 'Remote' ? t('estop.Remote') : t('estop.Manual')}
            </Typography>
          </Stack>
        )}
        <Stack direction="row" alignItems="center" spacing={1}>
          <BatteryIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', width: 36, flex: 'none' }}>
            {t('popup.battery')}
          </Typography>
          <Box
            sx={{
              flex: 1,
              height: 6,
              borderRadius: 3,
              bgcolor: 'action.disabledBackground',
              overflow: 'hidden',
            }}
          >
            {battery !== null && (
              <Box sx={{ width: `${battery}%`, height: '100%', bgcolor: batteryColor }} />
            )}
          </Box>
          <Typography
            sx={{ fontSize: fs.caption, fontWeight: 600, flex: 'none', fontVariantNumeric: 'tabular-nums' }}
          >
            {battery === null ? '—' : `${battery}%`}
          </Typography>
        </Stack>
        <Stack direction="row" alignItems="center" spacing={1}>
          <ZoneIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', width: 36, flex: 'none' }}>
            {poseKnown ? t('popup.zone') : t('popup.pose')}
          </Typography>
          <Typography
            noWrap
            data-pose-unknown={poseKnown ? undefined : ''}
            sx={{
              fontSize: fs.caption,
              fontWeight: 600,
              ml: 'auto',
              color: poseKnown ? undefined : 'warning.main',
            }}
          >
            {poseKnown ? (zoneLabel ?? '—') : t('popup.poseUnknown')}
          </Typography>
        </Stack>
        <Stack direction="row" alignItems="center" spacing={1}>
          {offline ? (
            <WifiOffIcon sx={{ fontSize: 15, color: 'error.main' }} />
          ) : (
            <WifiIcon sx={{ fontSize: 15, color: 'success.main' }} />
          )}
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', width: 36, flex: 'none' }}>
            {t('popup.link')}
          </Typography>
          <Typography sx={{ fontSize: fs.caption, fontWeight: 600, ml: 'auto' }}>
            {offline ? t('popup.linkLost') : t('popup.linkUp')}
          </Typography>
        </Stack>
        {/* Locked by a held mission: the robot takes no other work until a person acts on it there. */}
        {held && (
          <Tooltip title={onOpenHeld ? t('held.view') : ''}>
            <Stack
              direction="row"
              alignItems="center"
              spacing={1}
              data-popup-held={held.mission_id}
              role={onOpenHeld ? 'button' : undefined}
              onClick={onOpenHeld}
              sx={{ ...popupNotice(theme), cursor: onOpenHeld ? 'pointer' : 'default' }}
            >
              <PackageIcon sx={{ fontSize: 15, color: 'warning.dark', flex: 'none' }} />
              <Typography sx={{ fontSize: fs.caption, fontWeight: 700, color: 'warning.dark', flex: 'none' }}>
                {t('held.lock')}
              </Typography>
              <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, ml: 'auto' }}>
                {held.external_id}
              </Typography>
              {onOpenHeld && <ChevronIcon sx={{ fontSize: 14, color: 'probe.textFaint', flex: 'none' }} />}
            </Stack>
          </Tooltip>
        )}
        {payload && (
          <PayloadSection
            payload={payload}
            blockedReason={payloadBlockedReason}
            onConfirm={onSettlePayload ? setSettling : undefined}
          />
        )}
      </Stack>
      <Divider />
      <Stack spacing={1.1} sx={{ px: 1.5, py: 1.25 }}>
        <SelfCheckSection
          // A fold opened on one robot does not carry over to the next one picked.
          key={robot.robotId}
          check={robot.selfCheck}
          robotId={robot.robotId}
          alarms={alarms}
          onOpenAlarms={onOpenAlarms}
        />
        {/* Keyed apart from the self-check beside it: siblings sharing a key are duplicated on update. */}
        {loadDriveLimits && <DriveLimitsSection key={`drive-${robot.robotId}`} load={loadDriveLimits} />}
      </Stack>
      {(overrideWired || onStartSeeding) && (
        <>
          <Divider />
          <Stack spacing={1} sx={{ p: 1.5 }}>
            {/*
             * Enabled is a different axis from the status chip, so it has its own row: what the robot
             * reports (maintenance, fault) and what a person decided (enabled) stay apart so the operator
             * knows who caused the state.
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
                 * A disabled robot keeps carrying its current load; without saying so the operator would
                 * read "disabled" as "stopped".
                 */}
                {!inService && (
                  <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }} data-robot-off-note>
                    {t('override.robotNote')}
                  </Typography>
                )}
              </Stack>
            )}
            {onStartSeeding && (
              <Stack direction="row" spacing={0.5}>
                <Button
                  variant="outlined" color="inherit"
                  fullWidth
                  disabled={seedBusy}
                  startIcon={<SeedIcon sx={{ fontSize: 15 }} />}
                  onClick={onStartSeeding}
                  sx={{ fontSize: fs.caption }}
                >
                  {t(hasSeed ? 'seed.reassign' : 'seed.assign')}
                </Button>
                {hasSeed && onClearSeed && (
                  <Button
                    color="inherit"
                    disabled={seedBusy}
                    onClick={onClearSeed}
                    sx={{ fontSize: fs.caption, flex: 'none' }}
                  >
                    {t('seed.clear')}
                  </Button>
                )}
              </Stack>
            )}
          </Stack>
        </>
      )}
      {payload && onSettlePayload && settling !== null && (
        <PayloadSettleDialog
          robot={robot.serialNumber ?? robot.robotId.slice(0, 8)}
          payload={payload}
          aboard={settling}
          held={held !== null}
          onSettle={onSettlePayload}
          onOpenHeld={() => onOpenHeld?.()}
          onOpenOrders={() => onOpenOrders?.()}
          onClose={() => setSettling(null)}
        />
      )}
    </Paper>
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
  onConfirm?: (aboard: boolean) => void;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const word = (v: boolean) => t(v ? 'payload.aboard' : 'payload.empty');
  const mismatch = payload.mismatch !== null;
  return (
    <Stack
      spacing={0.75}
      data-popup-payload={payload.mismatch ?? (payload.aboard ? 'laden' : 'empty')}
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
      {payload.mismatch && (
        <Typography sx={{ fontSize: fs.help, fontWeight: 600, color: 'warning.dark' }}>
          {t(payload.mismatch === 'unexpected' ? 'payload.unexpectedLine' : 'payload.missingLine')}
        </Typography>
      )}
      {onConfirm && (
        <Tooltip title={blockedReason ?? t('payload.confirmTip')}>
          <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 0.75 }}>
            {[true, false].map((aboard) => (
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
