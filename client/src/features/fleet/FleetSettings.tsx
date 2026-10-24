import { useCallback, useEffect, useMemo, useState } from 'react';
import { Alert, Box, Chip, IconButton, Stack, TextField, Typography } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import {
  Add as AddIcon,
  History as HistoryIcon,
  HourglassEmpty as HourglassEmptyIcon,
  Info as InfoIcon,
  Lock as LockIcon,
  Remove as RemoveIcon,
  Rewind as RewindIcon,
  SystemUpdateAlt as SystemUpdateAltIcon,
  WifiOff as WifiOffIcon,
  type SvgIconComponent,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { currentFleetToken } from '../../api/client';
import { usePermission } from '../auth/usePermission';
import {
  getComms,
  getDriveStall,
  getRetention,
  getSwUpdate,
  putComms,
  putDriveStall,
  putRetention,
  putSwUpdate,
} from './fleetOpsHistory';
import { fs } from '../../theme/tokens';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { unitAdornment } from '../../components/master/withUnit';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';

/** Stepper buttons: outlined squares as tall as the input. */
const STEP_SX = { width: 34, height: 34, border: 1, borderColor: 'divider', borderRadius: 1 } as const;

/** Defaults, equal to the server's `RETENTION_DAYS_DEFAULT` (30) and `DEFAULT_REWIND_RETENTION_HOURS` (24). */
const DEFAULT_DAYS = 30;
const DEFAULT_HOURS = 24;

type FieldKey = 'hist' | 'rec' | 'offline' | 'swUpdate' | 'driveStall';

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
  Icon: SvgIconComponent;
  color: string;
  label: string;
  axis: string;
  note: string;
  unit: string;
  value: string;
  err: boolean;
  meta: string;
  invalid: string;
  min: number;
  max: number;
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
 * - How long a robot held for a software update may wait for an outcome (default 20 minutes). The
 *   fleet then raises `sw_update_overdue`; the robot keeps waiting for a person.
 * - How long a robot holding a move may make no progress (default 30 seconds). The fleet then
 *   raises `robot_drive_stalled`; it clears by itself once the robot moves again.
 *
 * Administrators and above save; lower roles see the values locked. The header names the live
 * solution whose fleet is being changed.
 */
export default function FleetSettings({ open, onClose, base, solutionName }: FleetSettingsProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const dark = theme.palette.mode === 'dark';
  const canEditRetention = usePermission('fleet:configRetention');
  const canEditComms = usePermission('fleet:configComms');
  const canEditSwUpdate = usePermission('fleet:configSwUpdate');
  const canEditDriveStall = usePermission('fleet:configDriveStall');
  const canEditAny = canEditRetention || canEditComms || canEditSwUpdate || canEditDriveStall;

  const [loading, setLoading] = useState(true);
  /** No connection to the fleet: nothing can be shown. */
  const [unreachable, setUnreachable] = useState(false);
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
  const [swUpdate, setSwUpdate] = useState('20');
  const [appliedSwUpdate, setAppliedSwUpdate] = useState(20);
  const [swUpdateRange, setSwUpdateRange] = useState({ min: 5, max: 240, def: 20 });
  /** The fleet does not serve the update limit (an older fleet): its field is left out. */
  const [swUpdateOff, setSwUpdateOff] = useState(false);
  const [driveStall, setDriveStall] = useState('30');
  const [appliedDriveStall, setAppliedDriveStall] = useState(30);
  const [driveStallRange, setDriveStallRange] = useState({ min: 10, max: 600, def: 30 });
  /** The fleet does not serve the drive-stall limit (an older fleet): its field is left out. */
  const [driveStallOff, setDriveStallOff] = useState(false);
  const [saving, setSaving] = useState(false);
  const [banner, setBanner] = useState<'' | 'ok' | 'fail'>('');
  const [stamp, setStamp] = useState('');

  // Read the current values once on open. Retention answering 503 means recording is off; any
  // other failure is a connection problem, and the two are kept apart.
  useEffect(() => {
    if (!open) return;
    setBanner('');
    setSaving(false);
    const token = currentFleetToken();
    if (!base || !token) {
      setUnreachable(true);
      setLoading(false);
      return;
    }
    setLoading(true);
    setUnreachable(false);
    setRetentionOff(false);
    let alive = true;
    void Promise.allSettled([
      getRetention(base, token),
      getComms(base, token),
      getSwUpdate(base, token),
      getDriveStall(base, token),
    ]).then(([retention, comms, update, stall]) => {
      if (!alive) return;
      if (comms.status === 'rejected') {
        setUnreachable(true);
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
      setSwUpdateOff(update.status === 'rejected');
      if (update.status === 'fulfilled') {
        const u = update.value;
        setSwUpdate(String(u.timeout_mins));
        setAppliedSwUpdate(u.timeout_mins);
        setSwUpdateRange({ min: u.min_timeout_mins, max: u.max_timeout_mins, def: u.default_timeout_mins });
      }
      setDriveStallOff(stall.status === 'rejected');
      if (stall.status === 'fulfilled') {
        const d = stall.value;
        setDriveStall(String(d.timeout_s));
        setAppliedDriveStall(d.timeout_s);
        setDriveStallRange({ min: d.min_timeout_s, max: d.max_timeout_s, def: d.default_timeout_s });
      }
      if (retention.status === 'fulfilled') {
        const s = retention.value;
        setHist(String(s.ops_history_retention_days));
        setRec(String(s.rewind_retention_hours));
        setAppliedDays(s.ops_history_retention_days);
        setAppliedHours(s.rewind_retention_hours);
        setOffsetMinutes(s.boundary_utc_offset_minutes);
      } else {
        // `getRetention` reports `retention:<code>`; a refused connection has no code.
        const reason: unknown = retention.reason;
        const off = reason instanceof Error && reason.message === 'retention:503';
        setRetentionOff(off);
        setUnreachable(!off);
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
  const swUpdateBad = !swUpdateOff && bad(swUpdate, swUpdateRange.min, swUpdateRange.max);
  const driveStallBad = !driveStallOff && bad(driveStall, driveStallRange.min, driveStallRange.max);
  const anyBad = histBad || recBad || offlineBad || swUpdateBad || driveStallBad;
  const retentionDirty = !retentionOff && (num(hist) !== appliedDays || num(rec) !== appliedHours);
  const commsDirty = num(offline) !== appliedOffline;
  const swUpdateDirty = !swUpdateOff && num(swUpdate) !== appliedSwUpdate;
  const driveStallDirty = !driveStallOff && num(driveStall) !== appliedDriveStall;
  const dirtyCount =
    (!retentionOff && num(hist) !== appliedDays ? 1 : 0) +
    (!retentionOff && num(rec) !== appliedHours ? 1 : 0) +
    (commsDirty ? 1 : 0) +
    (swUpdateDirty ? 1 : 0) +
    (driveStallDirty ? 1 : 0);
  const dirty = dirtyCount > 0;

  const setters: Record<FieldKey, (update: (cur: string) => string) => void> = useMemo(
    () => ({ hist: setHist, rec: setRec, offline: setOffline, swUpdate: setSwUpdate, driveStall: setDriveStall }),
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
      setBanner('fail');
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
      if (commsDirty && canEditComms) {
        const updated = await putComms(base, token, { offline_after_secs: num(offline) });
        setAppliedOffline(updated.offline_after_secs);
        setOffline(String(updated.offline_after_secs));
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
      const now = new Date();
      const two = (n: number) => String(n).padStart(2, '0');
      setStamp(`${two(now.getHours())}:${two(now.getMinutes())}:${two(now.getSeconds())}`);
      setBanner('ok');
    } catch {
      setBanner('fail');
    } finally {
      setSaving(false);
    }
  }, [canEditAny, canEditRetention, canEditComms, canEditSwUpdate, canEditDriveStall, anyBad, dirty, base, retentionDirty, commsDirty, swUpdateDirty, driveStallDirty, hist, rec, offline, swUpdate, driveStall]);

  const retentionFields: Field[] = useMemo(
    () => [
      {
        key: 'hist',
        Icon: HistoryIcon,
        color: theme.palette.primary.main,
        label: t('fleetSettings.history.label'),
        axis: t('fleetSettings.history.axis'),
        note: t('fleetSettings.history.note'),
        unit: t('fleetSettings.unit.days'),
        value: hist,
        err: histBad,
        meta: t('fleetSettings.history.meta', { applied: appliedDays }),
        invalid: t('fleetSettings.invalid'),
        min: 1,
        max: Infinity,
        canEdit: canEditRetention,
      },
      {
        key: 'rec',
        Icon: RewindIcon,
        color: theme.palette.secondary.main,
        label: t('fleetSettings.recording.label'),
        axis: t('fleetSettings.recording.axis'),
        note: t('fleetSettings.recording.note'),
        unit: t('fleetSettings.unit.hours'),
        value: rec,
        err: recBad,
        meta: t('fleetSettings.recording.meta', { applied: appliedHours }),
        invalid: t('fleetSettings.invalid'),
        min: 1,
        max: Infinity,
        canEdit: canEditRetention,
      },
    ],
    [theme, t, hist, rec, histBad, recBad, appliedDays, appliedHours, canEditRetention],
  );

  const commsField: Field = {
    key: 'offline',
    Icon: WifiOffIcon,
    color: theme.palette.warning.main,
    label: t('fleetSettings.comms.label'),
    axis: t('fleetSettings.comms.axis'),
    note: t('fleetSettings.comms.note'),
    unit: t('fleetSettings.unit.seconds'),
    value: offline,
    err: offlineBad,
    meta: t('fleetSettings.comms.meta', {
      applied: appliedOffline,
      default: offlineRange.def,
      min: offlineRange.min,
      max: offlineRange.max,
    }),
    invalid: t('fleetSettings.comms.invalid', { min: offlineRange.min, max: offlineRange.max }),
    min: offlineRange.min,
    max: offlineRange.max,
    canEdit: canEditComms,
  };

  const swUpdateField: Field = {
    key: 'swUpdate',
    Icon: SystemUpdateAltIcon,
    color: theme.palette.info.main,
    label: t('fleetSettings.swUpdate.label'),
    axis: t('fleetSettings.swUpdate.axis'),
    note: t('fleetSettings.swUpdate.note'),
    unit: t('fleetSettings.unit.minutes'),
    value: swUpdate,
    err: swUpdateBad,
    meta: t('fleetSettings.swUpdate.meta', {
      applied: appliedSwUpdate,
      default: swUpdateRange.def,
      min: swUpdateRange.min,
      max: swUpdateRange.max,
    }),
    invalid: t('fleetSettings.swUpdate.invalid', { min: swUpdateRange.min, max: swUpdateRange.max }),
    min: swUpdateRange.min,
    max: swUpdateRange.max,
    canEdit: canEditSwUpdate,
  };

  const driveStallField: Field = {
    key: 'driveStall',
    Icon: HourglassEmptyIcon,
    color: theme.palette.error.main,
    label: t('fleetSettings.driveStall.label'),
    axis: t('fleetSettings.driveStall.axis'),
    note: t('fleetSettings.driveStall.note'),
    unit: t('fleetSettings.unit.seconds'),
    value: driveStall,
    err: driveStallBad,
    meta: t('fleetSettings.driveStall.meta', {
      applied: appliedDriveStall,
      default: driveStallRange.def,
      min: driveStallRange.min,
      max: driveStallRange.max,
    }),
    invalid: t('fleetSettings.driveStall.invalid', { min: driveStallRange.min, max: driveStallRange.max }),
    min: driveStallRange.min,
    max: driveStallRange.max,
    canEdit: canEditDriveStall,
  };

  const card = (f: Field) => (
    <Stack key={f.key} spacing={0.875} sx={{ p: 1.75, borderRadius: 1, border: 1, borderColor: 'divider' }}>
      <Stack direction="row" alignItems="center" spacing={0.875}>
        <f.Icon sx={{ fontSize: 15, color: f.color, flex: 'none' }} />
        <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 700 }}>{f.label}</Typography>
        <Chip
          label={f.axis}
          sx={{ ml: 'auto', height: 18, fontSize: fs.badge, fontWeight: 700, color: f.color, bgcolor: alpha(f.color, dark ? 0.16 : 0.1) }}
        />
      </Stack>
      <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', lineHeight: 1.5 }}>{f.note}</Typography>
      <Stack direction="row" alignItems="center" spacing={0.75} sx={{ pt: 0.25 }}>
        <IconButton disabled={!f.canEdit} onClick={() => bump(f.key, -1, f.min, f.max)} aria-label={t('fleetSettings.decrease')} sx={STEP_SX}>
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
        <IconButton disabled={!f.canEdit} onClick={() => bump(f.key, 1, f.min, f.max)} aria-label={t('fleetSettings.increase')} sx={STEP_SX}>
          <AddIcon sx={{ fontSize: 16 }} />
        </IconButton>
      </Stack>
      <Typography sx={{ fontSize: fs.help, color: f.err ? 'error.main' : 'probe.textFaint', fontVariantNumeric: 'tabular-nums' }}>
        {f.err ? f.invalid : f.meta}
      </Typography>
    </Stack>
  );

  // Footer caption: the current state (save result, what to fix, or unsaved changes).
  const footerCaption =
    banner === 'ok' ? (
      <Box component="span" data-settings-applied sx={{ color: 'success.main', fontWeight: 700 }}>
        {t('fleetSettings.applied', { stamp })}
      </Box>
    ) : banner === 'fail' ? (
      <Box component="span" sx={{ color: 'error.main', fontWeight: 700 }}>
        {t('fleetSettings.saveFailed')}
      </Box>
    ) : dirty || anyBad ? (
      <Box component="span" sx={{ color: anyBad ? 'error.main' : 'text.secondary', fontWeight: 600 }}>
        {anyBad ? t('fleetSettings.fixToSave') : t('fleetSettings.unsaved', { count: dirtyCount })}
      </Box>
    ) : undefined;

  return (
    <FormDialogFrame
      open={open}
      title={t('fleetSettings.title')}
      subtitle={t('fleetSettings.subtitle')}
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
      onClose={onClose}
      busy={saving}
      footerCaption={footerCaption}
      cancelLabel={t('fleetSettings.cancel')}
      submitLabel={t('fleetSettings.save')}
      submitDisabled={!canEditAny || !dirty || anyBad || unreachable || loading}
    >
      {unreachable ? (
        <Typography sx={{ fontSize: fs.body, color: 'text.secondary', py: 3, textAlign: 'center' }} data-settings-unavailable="unreachable">
          {t('fleetSettings.unreachable')}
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
            <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('fleetSettings.scopeNote')}</Typography>
          </Alert>
          {!canEditAny && (
            <Alert severity="warning" icon={<LockIcon fontSize="inherit" />} sx={{ py: 0.5 }}>
              {t('fleetSettings.readOnlyBody')}
            </Alert>
          )}

          {retentionOff ? (
            <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }} data-settings-unavailable="retention">
              {t('fleetSettings.unavailable')}
            </Typography>
          ) : (
            <>
              {/* The two retention values as two identical cards. */}
              <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))', gap: 1.5 }}>
                {retentionFields.map(card)}
              </Box>

              {/* The "today" boundary, read-only (fixed to the calendar day). */}
              <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap sx={{ px: 1.5, py: 1.25, borderRadius: 1, bgcolor: 'probe.bgSubtle' }}>
                <LockIcon sx={{ fontSize: 13, color: 'probe.textFaint', flex: 'none' }} />
                <Typography sx={{ fontSize: fs.caption, fontWeight: 700, color: 'text.secondary' }}>{t('fleetSettings.boundary.label')}</Typography>
                <Typography sx={{ fontSize: fs.label, fontWeight: 700, fontVariantNumeric: 'tabular-nums' }}>
                  {t('fleetSettings.boundary.value', { offset: offsetMinutes == null ? '' : formatOffset(offsetMinutes) })}
                </Typography>
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('fleetSettings.boundary.note')}</Typography>
              </Stack>
              <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{t('fleetSettings.why')}</Typography>
            </>
          )}

          {card(commsField)}
          {!swUpdateOff && card(swUpdateField)}
          {!driveStallOff && card(driveStallField)}
        </>
      )}
    </FormDialogFrame>
  );
}
