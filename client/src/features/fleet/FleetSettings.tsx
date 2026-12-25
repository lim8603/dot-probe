import { useCallback, useEffect, useMemo, useState } from 'react';
import { Alert, Box, Divider, IconButton, Stack, TextField, Typography } from '@mui/material';
import {
  Add as AddIcon,
  Info as InfoIcon,
  Lock as LockIcon,
  Remove as RemoveIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { currentFleetToken } from '../../api/client';
import { usePermission } from '../auth/usePermission';
import {
  getClockTolerance,
  getComms,
  getDriveStall,
  getLayoutRollout,
  getRetention,
  getSwUpdate,
  putClockTolerance,
  putComms,
  putDriveStall,
  putLayoutRollout,
  putRetention,
  putSwUpdate,
} from './fleetOpsHistory';
import { fleetFailureOf, type FleetFailure } from './fleetRest';
import { isRecordingOff } from './fleetRewind';
import { fs } from '../../theme/tokens';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { unitAdornment } from '../../components/master/withUnit';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';
import HintLabel from '../../components/master/HintLabel';
import { CardRow, CardValue } from '../../components/master/CardRow';

/** Stepper buttons: outlined squares as tall as the input. */
const STEP_SX = { width: 34, height: 34, border: 1, borderColor: 'divider', borderRadius: 1 } as const;

/** Label column wide enough for the longest setting name, so every stepper lines up on the right. */
const LABEL_WIDTH = 200;

/** Defaults, equal to the server's `RETENTION_DAYS_DEFAULT` (30) and `DEFAULT_REWIND_RETENTION_HOURS` (24). */
const DEFAULT_DAYS = 30;
const DEFAULT_HOURS = 24;

type FieldKey =
  | 'hist'
  | 'rec'
  | 'offline'
  | 'danger'
  | 'restartClaim'
  | 'swUpdate'
  | 'driveStall'
  | 'takeLimit'
  | 'fetchesAtOnce'
  | 'clockWarn'
  | 'clockError';

/** The clock thresholds' stepper step, ms: the smallest threshold the fleet takes is 100 ms. */
const CLOCK_STEP_MS = 100;

/** The restart wait's stepper step, seconds: its range runs to half an hour. */
const RESTART_CLAIM_STEP_S = 10;

export interface FleetSettingsProps {
  open: boolean;
  onClose: () => void;
  /** Fleet HTTP base (`timelineBaseFrom` of the active fleet); null reports the server as unreachable. */
  base: string | null;
  /** Name of the live solution being configured, shown in the scope line. */
  solutionName?: string | null;
}

/** Parses a number; an empty string is NaN. */
function num(v: string): number {
  return v.trim() === '' ? NaN : Number(v.trim());
}
/** True unless the value is an integer within `min..=max`. */
function bad(v: string, min: number, max = Infinity): boolean {
  const n = num(v);
  return !Number.isInteger(n) || n < min || n > max;
}
/** Formats a UTC offset in minutes as `UTC+09:00`. */
function formatOffset(minutes: number): string {
  const sign = minutes < 0 ? '-' : '+';
  const abs = Math.abs(minutes);
  const hh = String(Math.floor(abs / 60)).padStart(2, '0');
  const mm = String(abs % 60).padStart(2, '0');
  return `UTC${sign}${hh}:${mm}`;
}

interface Field {
  key: FieldKey;
  label: string;
  /** What the setting does; shown on hover over its name with `range`. */
  note: string;
  /** Default and allowed range, in words. */
  range: string;
  unit: string;
  value: string;
  /** The value the fleet runs with now. */
  applied: number;
  err: boolean;
  invalid: string;
  min: number;
  max: number;
  /** How far one press of a stepper moves the value. */
  step: number;
  canEdit: boolean;
}

/**
 * Fleet settings dialog, opened from the gear on the rewind bar. Every value here belongs to one
 * fleet and applies without a restart.
 *
 * - Retention of both recordings (operations history, default 30 days; rewind recording, default
 *   24 hours). See ADR-056. A fleet with recording off has none, and says so in place.
 * - How long a robot may stay silent before it reads as offline (default 10 seconds). The fleet
 *   then raises `robot_comms_lost` and keeps the robot's work waiting for it.
 * - How long such a robot may stay silent while it holds work (default 5 minutes). The alarm then
 *   turns Danger, and the fleet still hands neither the work nor the ground it holds to another
 *   robot; a person decides. Saved with the offline threshold.
 * - How long a restarted fleet waits for a robot it has not heard yet (default 2 minutes). The work
 *   it restored for that robot then fails or is held for a person. Saved with the offline threshold,
 *   and waits already running go by the new value. It is sent only when changed, as a value sent
 *   replaces the one the fleet's host set, which alone may lie outside the range.
 * - How long a robot held for a software update may wait for an outcome (default 20 minutes). The
 *   fleet then raises `sw_update_overdue`; the robot keeps waiting for a person.
 * - How long a robot holding a move may make no progress (default 30 seconds). The fleet then
 *   raises `robot_drive_stalled`; it clears by itself once the robot moves again.
 * - How the robots fetch a reserved world's layout: how long a swap waits for the connected robots
 *   to hold it (default 120 seconds; a robot still without it then raises `robot_layout_not_taken`
 *   and takes no new work), and how many fetch at once (default 8), which bounds the wireless load.
 *   Both go in one save.
 * - How far a robot's clock may stand from the fleet's (ms): past the warning threshold (default
 *   1 s) the fleet raises an alarm and keeps giving work; past the error threshold (default 5 s) for
 *   three minutes on end it gives the robot no new work. The fleet's reading includes the frame's
 *   travel time. The warning may not be past the error; both go in one save.
 *
 * Administrators and above save; lower roles see the values locked. The header names the live
 * solution whose fleet is being changed.
 */
export default function FleetSettings({ open, onClose, base, solutionName }: FleetSettingsProps) {
  const { t } = useTranslation('fleet');
  const canEditRetention = usePermission('fleet:configRetention');
  const canEditComms = usePermission('fleet:configComms');
  const canEditSwUpdate = usePermission('fleet:configSwUpdate');
  const canEditDriveStall = usePermission('fleet:configDriveStall');
  const canEditLayoutRollout = usePermission('fleet:configLayoutRollout');
  const canEditClock = usePermission('fleet:configClockTolerance');
  const canEditAny =
    canEditRetention || canEditComms || canEditSwUpdate || canEditDriveStall || canEditLayoutRollout || canEditClock;

  const [loading, setLoading] = useState(true);
  /** No connection to the fleet: nothing can be shown. */
  /** Why the current values could not be read; null when they were. */
  const [readFailure, setReadFailure] = useState<FleetFailure | null>(null);
  /** Recording is off on this fleet (503), so it has no retention; the other values still show. */
  const [retentionOff, setRetentionOff] = useState(false);
  const [hist, setHist] = useState('30');
  const [rec, setRec] = useState('24');
  const [appliedDays, setAppliedDays] = useState(DEFAULT_DAYS);
  const [appliedHours, setAppliedHours] = useState(DEFAULT_HOURS);
  const [offsetMinutes, setOffsetMinutes] = useState<number | null>(null);
  const [offline, setOffline] = useState('10');
  const [appliedOffline, setAppliedOffline] = useState(10);
  const [offlineRange, setOfflineRange] = useState({ min: 3, max: 300, def: 10 });
  const [danger, setDanger] = useState('5');
  const [appliedDanger, setAppliedDanger] = useState(5);
  const [dangerRange, setDangerRange] = useState({ min: 1, max: 60, def: 5 });
  const [restartClaim, setRestartClaim] = useState('120');
  const [appliedRestartClaim, setAppliedRestartClaim] = useState(120);
  const [restartClaimRange, setRestartClaimRange] = useState({ min: 30, max: 1800, def: 120 });
  const [swUpdate, setSwUpdate] = useState('20');
  const [appliedSwUpdate, setAppliedSwUpdate] = useState(20);
  const [swUpdateRange, setSwUpdateRange] = useState({ min: 5, max: 240, def: 20 });
  const [driveStall, setDriveStall] = useState('30');
  const [appliedDriveStall, setAppliedDriveStall] = useState(30);
  const [driveStallRange, setDriveStallRange] = useState({ min: 10, max: 600, def: 30 });
  const [takeLimit, setTakeLimit] = useState('120');
  const [appliedTakeLimit, setAppliedTakeLimit] = useState(120);
  const [takeLimitRange, setTakeLimitRange] = useState({ min: 30, max: 900, def: 120 });
  const [fetchesAtOnce, setFetchesAtOnce] = useState('8');
  const [appliedFetchesAtOnce, setAppliedFetchesAtOnce] = useState(8);
  const [fetchesAtOnceRange, setFetchesAtOnceRange] = useState({ min: 1, max: 32, def: 8 });
  const [clockWarn, setClockWarn] = useState('1000');
  const [appliedClockWarn, setAppliedClockWarn] = useState(1000);
  const [clockError, setClockError] = useState('5000');
  const [appliedClockError, setAppliedClockError] = useState(5000);
  const [clockRange, setClockRange] = useState({ min: 100, max: 3_600_000, defWarn: 1000, defError: 5000 });
  const [saving, setSaving] = useState(false);
  /** How the last save went; `''` once anything changed after it. */
  const [banner, setBanner] = useState<'' | 'ok' | FleetFailure>('');
  const [stamp, setStamp] = useState('');

  // Read the current values once on open. Retention answering 503 means recording is off; any
  // other failure is a connection problem, and the two are kept apart.
  useEffect(() => {
    if (!open) return;
    setBanner('');
    setSaving(false);
    const token = currentFleetToken();
    if (!base || !token) {
      setReadFailure({ kind: base ? 'noSession' : 'noAnswer' });
      setLoading(false);
      return;
    }
    setLoading(true);
    setReadFailure(null);
    setRetentionOff(false);
    let alive = true;
    void Promise.allSettled([
      getRetention(base, token),
      getComms(base, token),
      getSwUpdate(base, token),
      getDriveStall(base, token),
      getLayoutRollout(base, token),
      getClockTolerance(base, token),
    ]).then(([retention, comms, update, stall, rollout, clock]) => {
      if (!alive) return;
      if (
        comms.status === 'rejected' ||
        update.status === 'rejected' ||
        stall.status === 'rejected' ||
        rollout.status === 'rejected' ||
        clock.status === 'rejected'
      ) {
        const failed = [comms, update, stall, rollout, clock].find((read) => read.status === 'rejected');
        setReadFailure(fleetFailureOf(failed?.reason));
        setLoading(false);
        return;
      }
      const c = comms.value;
      setOffline(String(c.offline_after_secs));
      setAppliedOffline(c.offline_after_secs);
      setOfflineRange({
        min: c.min_offline_after_secs,
        max: c.max_offline_after_secs,
        def: c.default_offline_after_secs,
      });
      setDanger(String(c.danger_after_mins));
      setAppliedDanger(c.danger_after_mins);
      setDangerRange({ min: c.min_danger_after_mins, max: c.max_danger_after_mins, def: c.default_danger_after_mins });
      setRestartClaim(String(c.restart_claim_secs));
      setAppliedRestartClaim(c.restart_claim_secs);
      setRestartClaimRange({
        min: c.min_restart_claim_secs,
        max: c.max_restart_claim_secs,
        def: c.default_restart_claim_secs,
      });
      const u = update.value;
      setSwUpdate(String(u.timeout_mins));
      setAppliedSwUpdate(u.timeout_mins);
      setSwUpdateRange({ min: u.min_timeout_mins, max: u.max_timeout_mins, def: u.default_timeout_mins });
      const d = stall.value;
      setDriveStall(String(d.timeout_s));
      setAppliedDriveStall(d.timeout_s);
      setDriveStallRange({ min: d.min_timeout_s, max: d.max_timeout_s, def: d.default_timeout_s });
      const r = rollout.value;
      setTakeLimit(String(r.take_limit_s));
      setAppliedTakeLimit(r.take_limit_s);
      setTakeLimitRange({ min: r.min_take_limit_s, max: r.max_take_limit_s, def: r.default_take_limit_s });
      setFetchesAtOnce(String(r.fetches_at_once));
      setAppliedFetchesAtOnce(r.fetches_at_once);
      setFetchesAtOnceRange({ min: r.min_fetches_at_once, max: r.max_fetches_at_once, def: r.default_fetches_at_once });
      const k = clock.value;
      setClockWarn(String(k.warn_ms));
      setAppliedClockWarn(k.warn_ms);
      setClockError(String(k.error_ms));
      setAppliedClockError(k.error_ms);
      setClockRange({ min: k.min_ms, max: k.max_ms, defWarn: k.default_warn_ms, defError: k.default_error_ms });
      if (retention.status === 'fulfilled') {
        const s = retention.value;
        setHist(String(s.ops_history_retention_days));
        setRec(String(s.rewind_retention_hours));
        setAppliedDays(s.ops_history_retention_days);
        setAppliedHours(s.rewind_retention_hours);
        setOffsetMinutes(s.boundary_utc_offset_minutes);
      } else {
        const reason: unknown = retention.reason;
        const off = isRecordingOff(reason);
        setRetentionOff(off);
        setReadFailure(off ? null : fleetFailureOf(reason));
      }
      setLoading(false);
    });
    return () => {
      alive = false;
    };
  }, [open, base]);

  const histBad = !retentionOff && bad(hist, 1);
  const recBad = !retentionOff && bad(rec, 1);
  const offlineBad = bad(offline, offlineRange.min, offlineRange.max);
  const dangerBad = bad(danger, dangerRange.min, dangerRange.max);
  // The host may have set a value outside the range: left alone, it must not lock saving the others.
  const restartClaimDirty = num(restartClaim) !== appliedRestartClaim;
  const restartClaimBad = restartClaimDirty && bad(restartClaim, restartClaimRange.min, restartClaimRange.max);
  const swUpdateBad = bad(swUpdate, swUpdateRange.min, swUpdateRange.max);
  const driveStallBad = bad(driveStall, driveStallRange.min, driveStallRange.max);
  const takeLimitBad = bad(takeLimit, takeLimitRange.min, takeLimitRange.max);
  const fetchesAtOnceBad = bad(fetchesAtOnce, fetchesAtOnceRange.min, fetchesAtOnceRange.max);
  const clockWarnBad = bad(clockWarn, clockRange.min, clockRange.max);
  const clockErrorBad = bad(clockError, clockRange.min, clockRange.max);
  // The fleet refuses a warning past the error; said on the error row once both are in range.
  const clockOrderBad = !clockWarnBad && !clockErrorBad && num(clockWarn) > num(clockError);
  const anyBad =
    histBad ||
    recBad ||
    offlineBad ||
    dangerBad ||
    restartClaimBad ||
    swUpdateBad ||
    driveStallBad ||
    takeLimitBad ||
    fetchesAtOnceBad ||
    clockWarnBad ||
    clockErrorBad ||
    clockOrderBad;
  const retentionDirty = !retentionOff && (num(hist) !== appliedDays || num(rec) !== appliedHours);
  const offlineDirty = num(offline) !== appliedOffline;
  const dangerDirty = num(danger) !== appliedDanger;
  const swUpdateDirty = num(swUpdate) !== appliedSwUpdate;
  const driveStallDirty = num(driveStall) !== appliedDriveStall;
  const takeLimitDirty = num(takeLimit) !== appliedTakeLimit;
  const fetchesAtOnceDirty = num(fetchesAtOnce) !== appliedFetchesAtOnce;
  const clockWarnDirty = num(clockWarn) !== appliedClockWarn;
  const clockErrorDirty = num(clockError) !== appliedClockError;
  const dirtyCount =
    (!retentionOff && num(hist) !== appliedDays ? 1 : 0) +
    (!retentionOff && num(rec) !== appliedHours ? 1 : 0) +
    (offlineDirty ? 1 : 0) +
    (dangerDirty ? 1 : 0) +
    (restartClaimDirty ? 1 : 0) +
    (swUpdateDirty ? 1 : 0) +
    (driveStallDirty ? 1 : 0) +
    (takeLimitDirty ? 1 : 0) +
    (fetchesAtOnceDirty ? 1 : 0) +
    (clockWarnDirty ? 1 : 0) +
    (clockErrorDirty ? 1 : 0);
  const dirty = dirtyCount > 0;

  const setters: Record<FieldKey, (update: (cur: string) => string) => void> = useMemo(
    () => ({
      hist: setHist,
      rec: setRec,
      offline: setOffline,
      danger: setDanger,
      restartClaim: setRestartClaim,
      swUpdate: setSwUpdate,
      driveStall: setDriveStall,
      takeLimit: setTakeLimit,
      fetchesAtOnce: setFetchesAtOnce,
      clockWarn: setClockWarn,
      clockError: setClockError,
    }),
    [],
  );

  const bump = useCallback(
    (key: FieldKey, delta: number, min: number, max: number) => {
      setBanner('');
      setters[key]((cur) => {
        const n = Number(cur.trim());
        return String(Math.min(max, Math.max(min, (Number.isFinite(n) ? n : 0) + delta)));
      });
    },
    [setters],
  );

  const save = useCallback(async () => {
    if (!canEditAny || anyBad || !dirty || !base) return;
    const token = currentFleetToken();
    if (!token) {
      setBanner({ kind: 'noSession' });
      return;
    }
    setSaving(true);
    try {
      if (retentionDirty && canEditRetention) {
        const updated = await putRetention(base, token, {
          ops_history_retention_days: num(hist),
          rewind_retention_hours: num(rec),
        });
        setAppliedDays(updated.ops_history_retention_days);
        setAppliedHours(updated.rewind_retention_hours);
        setHist(String(updated.ops_history_retention_days));
        setRec(String(updated.rewind_retention_hours));
      }
      // One PUT carries the three comms values; the danger threshold and the restart wait go only
      // when changed, as the fleet keeps a left-out value as it is.
      if ((offlineDirty || dangerDirty || restartClaimDirty) && canEditComms) {
        const updated = await putComms(base, token, {
          offline_after_secs: num(offline),
          ...(dangerDirty ? { danger_after_mins: num(danger) } : {}),
          ...(restartClaimDirty ? { restart_claim_secs: num(restartClaim) } : {}),
        });
        setAppliedOffline(updated.offline_after_secs);
        setOffline(String(updated.offline_after_secs));
        setAppliedDanger(updated.danger_after_mins);
        setDanger(String(updated.danger_after_mins));
        setAppliedRestartClaim(updated.restart_claim_secs);
        setRestartClaim(String(updated.restart_claim_secs));
      }
      if (swUpdateDirty && canEditSwUpdate) {
        const updated = await putSwUpdate(base, token, { timeout_mins: num(swUpdate) });
        setAppliedSwUpdate(updated.timeout_mins);
        setSwUpdate(String(updated.timeout_mins));
      }
      if (driveStallDirty && canEditDriveStall) {
        const updated = await putDriveStall(base, token, { timeout_s: num(driveStall) });
        setAppliedDriveStall(updated.timeout_s);
        setDriveStall(String(updated.timeout_s));
      }
      // The fleet takes both rollout values in one PUT.
      if ((takeLimitDirty || fetchesAtOnceDirty) && canEditLayoutRollout) {
        const updated = await putLayoutRollout(base, token, {
          take_limit_s: num(takeLimit),
          fetches_at_once: num(fetchesAtOnce),
        });
        setAppliedTakeLimit(updated.take_limit_s);
        setTakeLimit(String(updated.take_limit_s));
        setAppliedFetchesAtOnce(updated.fetches_at_once);
        setFetchesAtOnce(String(updated.fetches_at_once));
      }
      // The fleet takes both clock thresholds in one PUT, so it can check one against the other.
      if ((clockWarnDirty || clockErrorDirty) && canEditClock) {
        const updated = await putClockTolerance(base, token, { warn_ms: num(clockWarn), error_ms: num(clockError) });
        setAppliedClockWarn(updated.warn_ms);
        setClockWarn(String(updated.warn_ms));
        setAppliedClockError(updated.error_ms);
        setClockError(String(updated.error_ms));
      }
      const now = new Date();
      const two = (n: number) => String(n).padStart(2, '0');
      setStamp(`${two(now.getHours())}:${two(now.getMinutes())}:${two(now.getSeconds())}`);
      setBanner('ok');
    } catch (error) {
      setBanner(fleetFailureOf(error));
    } finally {
      setSaving(false);
    }
  }, [canEditAny, canEditRetention, canEditComms, canEditSwUpdate, canEditDriveStall, canEditLayoutRollout, canEditClock, anyBad, dirty, base, retentionDirty, offlineDirty, dangerDirty, restartClaimDirty, swUpdateDirty, driveStallDirty, takeLimitDirty, fetchesAtOnceDirty, clockWarnDirty, clockErrorDirty, hist, rec, offline, danger, restartClaim, swUpdate, driveStall, takeLimit, fetchesAtOnce, clockWarn, clockError]);

  const retentionFields: Field[] = useMemo(
    () => [
      {
        key: 'hist',
        label: t('fleetSettings.history.label'),
        note: t('fleetSettings.history.note'),
        range: t('fleetSettings.history.range'),
        unit: t('fleetSettings.unit.days'),
        value: hist,
        applied: appliedDays,
        err: histBad,
        invalid: t('fleetSettings.invalid'),
        min: 1,
        max: Infinity,
        step: 1,
        canEdit: canEditRetention,
      },
      {
        key: 'rec',
        label: t('fleetSettings.recording.label'),
        note: t('fleetSettings.recording.note'),
        range: t('fleetSettings.recording.range'),
        unit: t('fleetSettings.unit.hours'),
        value: rec,
        applied: appliedHours,
        err: recBad,
        invalid: t('fleetSettings.invalid'),
        min: 1,
        max: Infinity,
        step: 1,
        canEdit: canEditRetention,
      },
    ],
    [t, hist, rec, histBad, recBad, appliedDays, appliedHours, canEditRetention],
  );

  /** A bounded field: its range and its invalid line both come from the fleet's own limits. */
  const bounded = (
    key: FieldKey,
    name: 'comms' | 'commsDanger' | 'restartClaim' | 'swUpdate' | 'driveStall' | 'takeLimit' | 'fetchesAtOnce' | 'clockWarn' | 'clockError',
    unit: string,
    value: string,
    applied: number,
    err: boolean,
    range: { min: number; max: number; def: number },
    canEdit: boolean,
    step = 1,
  ): Field => ({
    key,
    label: t(`fleetSettings.${name}.label`),
    note: t(`fleetSettings.${name}.note`),
    range: t(`fleetSettings.${name}.range`, { default: range.def, min: range.min, max: range.max }),
    unit,
    value,
    applied,
    err,
    invalid: t(`fleetSettings.${name}.invalid`, { min: range.min, max: range.max }),
    min: range.min,
    max: range.max,
    step,
    canEdit,
  });

  const alarmFields: Field[] = [
    bounded('offline', 'comms', t('fleetSettings.unit.seconds'), offline, appliedOffline, offlineBad, offlineRange, canEditComms),
    bounded('danger', 'commsDanger', t('fleetSettings.unit.minutes'), danger, appliedDanger, dangerBad, dangerRange, canEditComms),
    bounded('restartClaim', 'restartClaim', t('fleetSettings.unit.seconds'), restartClaim, appliedRestartClaim, restartClaimBad, restartClaimRange, canEditComms, RESTART_CLAIM_STEP_S),
    bounded('swUpdate', 'swUpdate', t('fleetSettings.unit.minutes'), swUpdate, appliedSwUpdate, swUpdateBad, swUpdateRange, canEditSwUpdate),
    bounded('driveStall', 'driveStall', t('fleetSettings.unit.seconds'), driveStall, appliedDriveStall, driveStallBad, driveStallRange, canEditDriveStall),
  ];

  const rolloutFields: Field[] = [
    bounded('takeLimit', 'takeLimit', t('fleetSettings.unit.seconds'), takeLimit, appliedTakeLimit, takeLimitBad, takeLimitRange, canEditLayoutRollout),
    bounded('fetchesAtOnce', 'fetchesAtOnce', t('fleetSettings.unit.robots'), fetchesAtOnce, appliedFetchesAtOnce, fetchesAtOnceBad, fetchesAtOnceRange, canEditLayoutRollout),
  ];

  const clockFields: Field[] = [
    bounded('clockWarn', 'clockWarn', t('fleetSettings.unit.ms'), clockWarn, appliedClockWarn, clockWarnBad, { min: clockRange.min, max: clockRange.max, def: clockRange.defWarn }, canEditClock, CLOCK_STEP_MS),
    {
      ...bounded('clockError', 'clockError', t('fleetSettings.unit.ms'), clockError, appliedClockError, clockErrorBad || clockOrderBad, { min: clockRange.min, max: clockRange.max, def: clockRange.defError }, canEditClock, CLOCK_STEP_MS),
      ...(clockOrderBad ? { invalid: t('fleetSettings.clockError.order', { warn: num(clockWarn) }) } : {}),
    },
  ];

  // One setting per row: its name on the left (what it does and its range on hover), the stepper on
  // the right. The line under it appears only when there is something to say now: the value cannot
  // be saved, or it differs from the one in effect.
  const row = (f: Field) => {
    const changed = !f.err && num(f.value) !== f.applied;
    return (
      <Box key={f.key}>
        <CardRow
          labelWidth={LABEL_WIDTH}
          label={
            <HintLabel
              label={f.label}
              hint={
                <>
                  {f.note}
                  <br />
                  {f.range}
                </>
              }
            />
          }
        >
          <Stack direction="row" alignItems="center" spacing={0.75}>
            <IconButton disabled={!f.canEdit} onClick={() => bump(f.key, -f.step, f.min, f.max)} aria-label={t('fleetSettings.decrease', { name: f.label, step: f.step })} sx={STEP_SX}>
              <RemoveIcon sx={{ fontSize: 16 }} />
            </IconButton>
            <TextField
              value={f.value}
              disabled={!f.canEdit}
              error={f.err}
              onChange={(e) => {
                setBanner('');
                const next = e.target.value;
                setters[f.key](() => next);
              }}
              sx={{ width: 132 }}
              slotProps={{
                htmlInput: {
                  ...RIGHT_INPUT.htmlInput,
                  inputMode: 'numeric',
                  'aria-label': f.label,
                  'data-settings-field': f.key,
                },
                input: { endAdornment: unitAdornment(f.unit) },
              }}
            />
            <IconButton disabled={!f.canEdit} onClick={() => bump(f.key, f.step, f.min, f.max)} aria-label={t('fleetSettings.increase', { name: f.label, step: f.step })} sx={STEP_SX}>
              <AddIcon sx={{ fontSize: 16 }} />
            </IconButton>
          </Stack>
        </CardRow>
        {(f.err || changed) && (
          <Typography
            sx={{ textAlign: 'right', fontSize: fs.help, color: f.err ? 'probe.errorText' : 'text.secondary', fontVariantNumeric: 'tabular-nums' }}
          >
            {f.err ? f.invalid : t('fleetSettings.inEffect', { applied: f.applied, unit: f.unit })}
          </Typography>
        )}
      </Box>
    );
  };

  const sectionTitle = (title: string) => (
    <Typography variant="subtitle2" sx={{ pt: 0.5 }}>
      {title}
    </Typography>
  );

  // Footer caption: the current state (save result, what to fix, or unsaved changes).
  const footerCaption =
    banner === 'ok' ? (
      <Box component="span" data-settings-applied sx={{ color: 'success.main', fontWeight: 700 }}>
        {t('fleetSettings.applied', { stamp })}
      </Box>
    ) : banner !== '' ? (
      <Box component="span" role="alert" data-settings-save-failed sx={{ color: 'probe.errorText', fontWeight: 700 }}>
        {banner.kind === 'refused'
          ? t('fleetSettings.saveFailed', { detail: banner.detail })
          : t(banner.kind === 'noSession' ? 'fleetSettings.noSession' : 'fleetSettings.saveNoAnswer')}
      </Box>
    ) : dirty || anyBad ? (
      <Box component="span" sx={{ color: anyBad ? 'probe.errorText' : 'text.secondary', fontWeight: 600 }}>
        {anyBad ? t('fleetSettings.fixToSave') : t('fleetSettings.unsaved', { count: dirtyCount })}
      </Box>
    ) : undefined;

  return (
    <FormDialogFrame
      open={open}
      title={t('fleetSettings.title')}
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
      onClose={onClose}
      busy={saving}
      footerCaption={footerCaption}
      cancelLabel={t('fleetSettings.cancel')}
      submitLabel={t('fleetSettings.save')}
      submitDisabled={!canEditAny || !dirty || anyBad || readFailure !== null || loading}
    >
      {readFailure ? (
        <Typography sx={{ fontSize: fs.body, color: 'text.secondary', py: 3, textAlign: 'center' }} data-settings-unavailable="unreachable">
          {readFailure.kind === 'refused'
            ? t('fleetSettings.readFailed', { detail: readFailure.detail })
            : t(readFailure.kind === 'noSession' ? 'fleetSettings.noSession' : 'fleetSettings.unreachable')}
        </Typography>
      ) : loading ? (
        <Typography sx={{ fontSize: fs.body, color: 'text.secondary', py: 3, textAlign: 'center' }}>
          {t('fleetSettings.loading')}
        </Typography>
      ) : (
        <>
          {/* Scope: which Fleet is being changed; without permission, why it is locked. */}
          <Alert severity="info" icon={<InfoIcon fontSize="inherit" />} sx={{ py: 0.5 }}>
            <Typography sx={{ fontSize: fs.label, fontWeight: 600 }}>
              {t('fleetSettings.scope', { solution: solutionName || t('fleetSettings.scopeFallback') })}
            </Typography>
          </Alert>
          {!canEditAny && (
            <Alert severity="warning" icon={<LockIcon fontSize="inherit" />} sx={{ py: 0.5 }}>
              {t('fleetSettings.readOnlyBody')}
            </Alert>
          )}

          {sectionTitle(t('fleetSettings.section.records'))}
          {retentionOff ? (
            <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }} data-settings-unavailable="retention">
              {t('fleetSettings.unavailable')}
            </Typography>
          ) : (
            <Stack spacing={0.5}>
              {retentionFields.map(row)}
              {/* The "today" boundary is fixed to the calendar day: a value to read, not a setting. */}
              <CardRow labelWidth={LABEL_WIDTH} label={<HintLabel label={t('fleetSettings.boundary.label')} hint={t('fleetSettings.boundary.note')} />}>
                <CardValue>
                  {t('fleetSettings.boundary.value', { offset: offsetMinutes == null ? '' : formatOffset(offsetMinutes) })}
                </CardValue>
              </CardRow>
            </Stack>
          )}

          <Divider />
          {sectionTitle(t('fleetSettings.section.alarms'))}
          <Stack spacing={0.5}>{alarmFields.map(row)}</Stack>
          <Divider />
          {sectionTitle(t('fleetSettings.section.robotClock'))}
          <Stack spacing={0.5}>{clockFields.map(row)}</Stack>
          <Divider />
          {sectionTitle(t('fleetSettings.section.layoutRollout'))}
          <Stack spacing={0.5}>{rolloutFields.map(row)}</Stack>
        </>
      )}
    </FormDialogFrame>
  );
}
