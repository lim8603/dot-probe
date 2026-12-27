import { Fragment, useEffect, useState } from 'react';
import { Alert, Box, Divider, IconButton, Stack, TextField, Typography } from '@mui/material';
import { Add as AddIcon, Lock as LockIcon, Remove as RemoveIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { currentFleetToken } from '../../api/client';
import { usePermission } from '../auth/usePermission';
import { getFleetConfig, putFleetConfig } from './fleetOpsHistory';
import { fleetFailureOf, type FleetFailure } from './fleetRest';
import { fetchRewindManifest, isRecordingOff } from './fleetRewind';
import {
  CONFIG_PARTS,
  ORDERED_AGAINST,
  SETTING_COLUMNS,
  SETTING_FIELDS,
  appliedOf,
  boundsOf,
  changedOnly,
  readSettings,
  stepped,
  textOf,
  updateOf,
  withoutPart,
  type HeldConfig,
  type SettingField,
  type Typed,
} from './fleetSettingsForm';
import type { FleetConfigPart } from './fleetTypes';
import { fs } from '../../theme/tokens';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { unitAdornment } from '../../components/master/withUnit';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';
import HintLabel from '../../components/master/HintLabel';
import { CardRow, CardValue } from '../../components/master/CardRow';

/** Stepper buttons: outlined squares as tall as the input. */
const STEP_SX = { width: 34, height: 34, border: 1, borderColor: 'divider', borderRadius: 1 } as const;

/** Label column wide enough for the longest setting name, so every stepper lines up on the right. */
const LABEL_WIDTH = 188;

export interface FleetSettingsProps {
  open: boolean;
  onClose: () => void;
  /** Fleet HTTP base (`timelineBaseFrom` of the active fleet); null reports the server as unreachable. */
  base: string | null;
  /** Name of the live solution being configured, shown under the title. */
  solutionName?: string | null;
}

/** Formats a UTC offset in minutes as `UTC+09:00`. */
function formatOffset(minutes: number): string {
  const sign = minutes < 0 ? '-' : '+';
  const abs = Math.abs(minutes);
  const hh = String(Math.floor(abs / 60)).padStart(2, '0');
  const mm = String(abs % 60).padStart(2, '0');
  return `UTC${sign}${hh}:${mm}`;
}

/** Whether the role in use may save each part. */
function useConfigPermissions(): Record<FleetConfigPart, boolean> {
  return {
    retention: usePermission('fleet:configRetention'),
    intake: usePermission('fleet:configIntake'),
    network: usePermission('fleet:configNetwork'),
    comms: usePermission('fleet:configComms'),
    'sw-update': usePermission('fleet:configSwUpdate'),
    'drive-stall': usePermission('fleet:configDriveStall'),
    'layout-rollout': usePermission('fleet:configLayoutRollout'),
    'clock-tolerance': usePermission('fleet:configClockTolerance'),
  };
}

/**
 * Fleet settings dialog, opened from the gear on the rewind bar. Every value here belongs to one
 * fleet and applies without a restart; which they are, and what a save sends, is in
 * `fleetSettingsForm`.
 *
 * Two columns, so that all of it shows without scrolling. A fleet with recording off has no
 * retention, and says so in place of those fields.
 *
 * Shortening a retention asks first, naming the periods it shortens: the fleet deletes what is
 * older, and nothing brings it back.
 *
 * Administrators and above save; lower roles see the values locked. The line under the title names
 * the live solution whose fleet is being changed.
 */
export default function FleetSettings({ open, onClose, base, solutionName }: FleetSettingsProps) {
  const { t } = useTranslation('fleet');
  const canEdit = useConfigPermissions();
  const canEditAny = Object.values(canEdit).some(Boolean);

  /** The values in force; null until read. */
  const [config, setConfig] = useState<HeldConfig | null>(null);
  const [typed, setTyped] = useState<Typed>({});
  /** The fleet records nothing, though it keeps the retention for when it does again. */
  const [notRecording, setNotRecording] = useState(false);
  /** Why the current values could not be read; null when they were. */
  const [readFailure, setReadFailure] = useState<FleetFailure | null>(null);
  const [saving, setSaving] = useState(false);
  /** The question before a save that deletes records is up. */
  const [asking, setAsking] = useState(false);
  /** How the last save went; `''` once anything changed after it. */
  const [banner, setBanner] = useState<'' | 'ok' | FleetFailure>('');
  /** How many of the changes a save that failed had put in force. */
  const [savedBefore, setSavedBefore] = useState(0);
  const [stamp, setStamp] = useState('');

  // Read the current values once on open. Retention answering that recording is off leaves the
  // others to show; any other failure leaves nothing to set.
  useEffect(() => {
    if (!open) return;
    setBanner('');
    setSaving(false);
    setAsking(false);
    setConfig(null);
    setTyped({});
    const token = currentFleetToken();
    if (!base || !token) {
      setReadFailure({ kind: base ? 'noSession' : 'noAnswer' });
      return;
    }
    setReadFailure(null);
    setNotRecording(false);
    let alive = true;
    void fetchRewindManifest(`${base}/rewind`, token).catch((error: unknown) => {
      if (alive) setNotRecording(isRecordingOff(error));
    });
    void Promise.allSettled(CONFIG_PARTS.map((part) => getFleetConfig(base, token, part))).then((reads) => {
      if (!alive) return;
      const held: Partial<Record<FleetConfigPart, unknown>> = {};
      for (const [i, read] of reads.entries()) {
        const part = CONFIG_PARTS[i];
        if (read.status === 'fulfilled') {
          held[part] = read.value;
        } else if (part === 'retention' && isRecordingOff(read.reason)) {
          held[part] = null;
        } else {
          setReadFailure(fleetFailureOf(read.reason));
          return;
        }
      }
      setConfig(held as unknown as HeldConfig);
    });
    return () => {
      alive = false;
    };
  }, [open, base]);

  const reading = config ? readSettings(config, typed) : null;
  const anyBad = reading !== null && Object.keys(reading.problems).length > 0;
  const changedCount = reading?.changed.size ?? 0;
  const held = !canEditAny || !reading || changedCount === 0 || anyBad;

  const type = (field: SettingField, text: string) => {
    setBanner('');
    setTyped((cur) => ({ ...cur, [field.key]: text }));
  };

  const save = async () => {
    setAsking(false);
    if (held || !reading || !config || !base) return;
    const token = currentFleetToken();
    setSavedBefore(0);
    if (!token) {
      setBanner({ kind: 'noSession' });
      return;
    }
    setSaving(true);
    const applied = () => {
      const now = new Date();
      const two = (n: number) => String(n).padStart(2, '0');
      setStamp(`${two(now.getHours())}:${two(now.getMinutes())}:${two(now.getSeconds())}`);
      setBanner('ok');
    };
    let inEffect = config;
    let left = changedOnly(typed, reading.changed);
    const inForce = (part: FleetConfigPart, value: unknown) => {
      inEffect = { ...inEffect, [part]: value } as HeldConfig;
      setConfig(inEffect);
    };
    let sending: FleetConfigPart | null = null;
    try {
      // One part at a time: those saved before a failure are in force, and the rest stays typed.
      for (const { part } of reading.updates) {
        if (!canEdit[part]) continue;
        sending = part;
        // Read again, as another person may have saved the values that go along unchanged.
        const now = { ...inEffect, [part]: await getFleetConfig(base, token, part) } as HeldConfig;
        inForce(part, await putFleetConfig(base, token, part, updateOf(now, left, part).body));
        left = withoutPart(left, part);
        setTyped(left);
      }
      applied();
    } catch (error) {
      // A save whose answer was lost may be in force all the same: the part is read again, and what
      // is typed counts as not saved only where it still differs. A refusal is taken at its word: a
      // retention the fleet applied but could not save reads as in force too.
      const failure = fleetFailureOf(error);
      if (sending !== null && failure.kind === 'noAnswer') {
        const part = sending;
        await getFleetConfig(base, token, part).then(
          (value) => inForce(part, value),
          () => undefined,
        );
      }
      const unsaved = readSettings(inEffect, left).changed.size;
      setSavedBefore(changedCount - unsaved);
      if (unsaved === 0) applied();
      else setBanner(failure);
    } finally {
      setSaving(false);
    }
  };

  const wordsOf = (field: SettingField) => field.words ?? (field.key as Exclude<SettingField['key'], 'hist' | 'rec' | 'offline' | 'danger'>);

  /** The value in force, as the line under a changed field says it. */
  const inForce = (held: HeldConfig, field: SettingField): string => {
    const applied = appliedOf(held, field);
    return applied === null
      ? t('fleetSettings.auto', { value: held.intake.applied_max_live_orders })
      : String(applied);
  };

  /** Why a field out of order with another cannot be saved, naming the other's value. */
  const orderText = (held: HeldConfig, key: keyof typeof ORDERED_AGAINST): string => {
    const against = SETTING_FIELDS.find((f) => f.key === ORDERED_AGAINST[key])!;
    const limit = textOf(held, typed, against).trim();
    return t(key === 'offline' ? 'fleetSettings.comms.order' : `fleetSettings.${key}.order`, { limit });
  };

  // One setting per row: its name on the left (what it does and its range on hover), the stepper on
  // the right. The line under it appears only when there is something to say now: the value cannot
  // be saved, or it differs from the one in effect.
  const row = (held: HeldConfig, field: SettingField) => {
    const words = wordsOf(field);
    const label = t(`fleetSettings.${words}.label`);
    const unit = t(`fleetSettings.unit.${field.unit}`);
    const { min, max, def } = boundsOf(held, field);
    const problem = reading?.problems[field.key];
    const changed = reading?.changed.has(field.key);
    const locked = !canEdit[field.part];
    const invalid =
      problem === 'order'
        ? orderText(held, field.key as keyof typeof ORDERED_AGAINST)
        : max === Infinity
          ? t('fleetSettings.invalid')
          : t(field.decimal ? 'fleetSettings.invalidNumber' : 'fleetSettings.invalidRange', { min, max });
    return (
      <Box key={field.key}>
        <CardRow
          labelWidth={LABEL_WIDTH}
          label={
            <HintLabel
              label={label}
              hint={
                <>
                  {t(`fleetSettings.${words}.note`)}
                  <br />
                  {t(`fleetSettings.${words}.range`, { default: def, min, max })}
                </>
              }
            />
          }
        >
          <Stack direction="row" alignItems="center" spacing={0.75}>
            <IconButton
              disabled={locked}
              onClick={() => type(field, stepped(held, typed, field, -1))}
              aria-label={t('fleetSettings.decrease', { name: label, step: field.step })}
              sx={STEP_SX}
            >
              <RemoveIcon sx={{ fontSize: 16 }} />
            </IconButton>
            <TextField
              value={textOf(held, typed, field)}
              disabled={locked}
              error={problem !== undefined}
              placeholder={field.emptyable ? t('fleetSettings.auto', { value: def }) : undefined}
              onChange={(e) => type(field, e.target.value)}
              sx={{ width: 144 }}
              slotProps={{
                htmlInput: {
                  ...RIGHT_INPUT.htmlInput,
                  // The number keypads of some devices have no minus sign.
                  inputMode: min < 0 ? 'text' : field.decimal ? 'decimal' : 'numeric',
                  'aria-label': label,
                  'data-settings-field': field.key,
                },
                input: { endAdornment: unitAdornment(unit) },
              }}
            />
            <IconButton
              disabled={locked}
              onClick={() => type(field, stepped(held, typed, field, 1))}
              aria-label={t('fleetSettings.increase', { name: label, step: field.step })}
              sx={STEP_SX}
            >
              <AddIcon sx={{ fontSize: 16 }} />
            </IconButton>
          </Stack>
        </CardRow>
        {(problem || changed) && (
          <Typography
            sx={{ textAlign: 'right', fontSize: fs.help, color: problem ? 'probe.errorText' : 'text.secondary', fontVariantNumeric: 'tabular-nums' }}
          >
            {problem ? invalid : t('fleetSettings.inEffect', { applied: inForce(held, field), unit })}
          </Typography>
        )}
      </Box>
    );
  };

  /** The records' fields and the day boundary, or why there are none. */
  const records = (held: HeldConfig, fields: readonly SettingField[]) =>
    held.retention === null ? (
      <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }} data-settings-unavailable="retention">
        {t('fleetSettings.unavailable')}
      </Typography>
    ) : (
      <>
        {fields.map((f) => (
          <Fragment key={f.key}>
            {row(held, f)}
            {/* Below the two periods of the recording; the orders' is kept in the fleet database. */}
            {f.key === 'rec' && notRecording && (
              <Typography data-settings-no-recording sx={{ fontSize: fs.help, color: 'probe.warningText' }}>
                {t('fleetSettings.noRecording')}
              </Typography>
            )}
          </Fragment>
        ))}
        {/* The "today" boundary is fixed to the calendar day: a value to read, not a setting. */}
        <CardRow
          labelWidth={LABEL_WIDTH}
          label={<HintLabel label={t('fleetSettings.boundary.label')} hint={t('fleetSettings.boundary.note')} />}
        >
          <CardValue>
            {t('fleetSettings.boundary.value', { offset: formatOffset(held.retention.boundary_utc_offset_minutes) })}
          </CardValue>
        </CardRow>
      </>
    );

  // Footer caption: the current state (save result, what to fix, or unsaved changes).
  const footerCaption =
    banner === 'ok' ? (
      <Box component="span" data-settings-applied sx={{ color: 'success.main', fontWeight: 700 }}>
        {t('fleetSettings.applied', { stamp })}
      </Box>
    ) : banner !== '' ? (
      <Box component="span" role="alert" data-settings-save-failed sx={{ color: 'probe.errorText', fontWeight: 700 }}>
        {savedBefore > 0
          ? t('fleetSettings.savedPart', {
              count: savedBefore,
              detail: banner.kind === 'refused' ? banner.detail : t('fleetSettings.saveSilent'),
            })
          : banner.kind === 'refused'
            ? t('fleetSettings.saveFailed', { detail: banner.detail })
            : t(banner.kind === 'noSession' ? 'fleetSettings.noSession' : 'fleetSettings.saveNoAnswer')}
      </Box>
    ) : changedCount > 0 ? (
      <Box component="span" sx={{ color: anyBad ? 'probe.errorText' : 'text.secondary', fontWeight: 600 }}>
        {anyBad ? t('fleetSettings.fixToSave') : t('fleetSettings.unsaved', { count: changedCount })}
      </Box>
    ) : undefined;

  return (
    <>
      <FormDialogFrame
        open={open}
        wide
        title={t('fleetSettings.title')}
        subtitle={t('fleetSettings.scope', { solution: solutionName || t('fleetSettings.scopeFallback') })}
        onSubmit={(e) => {
          e.preventDefault();
          if (held) return;
          if (reading && reading.deletes.length > 0) setAsking(true);
          else void save();
        }}
        onClose={onClose}
        busy={saving}
        footerCaption={footerCaption}
        cancelLabel={t('fleetSettings.cancel')}
        submitLabel={t('fleetSettings.save')}
        submitDisabled={held}
      >
        {readFailure ? (
          <Typography sx={{ fontSize: fs.body, color: 'text.secondary', py: 3, textAlign: 'center' }} data-settings-unavailable="unreachable">
            {readFailure.kind === 'refused'
              ? t('fleetSettings.readFailed', { detail: readFailure.detail })
              : t(readFailure.kind === 'noSession' ? 'fleetSettings.noSession' : 'fleetSettings.unreachable')}
          </Typography>
        ) : !config ? (
          <Typography sx={{ fontSize: fs.body, color: 'text.secondary', py: 3, textAlign: 'center' }}>
            {t('fleetSettings.loading')}
          </Typography>
        ) : (
          <>
            {!canEditAny && (
              <Alert severity="warning" icon={<LockIcon fontSize="inherit" />} sx={{ py: 0.5 }}>
                {t('fleetSettings.readOnlyBody')}
              </Alert>
            )}
            <Box sx={{ display: 'grid', gridTemplateColumns: { xs: '1fr', md: 'repeat(2, minmax(0, 1fr))' }, columnGap: 4, rowGap: 2 }}>
              {SETTING_COLUMNS.map((sections) => (
                <Stack key={sections[0].section} spacing={1.5} divider={<Divider />}>
                  {sections.map(({ section, fields }) => (
                    <Stack key={section} spacing={0.5} data-settings-section={section}>
                      <Typography variant="subtitle2">{t(`fleetSettings.section.${section}`)}</Typography>
                      {section === 'records' ? records(config, fields) : fields.map((f) => row(config, f))}
                    </Stack>
                  ))}
                </Stack>
              ))}
            </Box>
          </>
        )}
      </FormDialogFrame>
      {/* Beside the form, not in it: a submit of this one must not reach the other's. */}
      <FormDialogFrame
        open={asking}
        narrow
        title={t('fleetSettings.shrink.title')}
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
        onClose={() => setAsking(false)}
        cancelLabel={t('fleetSettings.cancel')}
        submitLabel={t('fleetSettings.shrink.save')}
        submitColor="error"
      >
        <Stack spacing={0.5} data-settings-shrink>
          {reading?.deletes.map(({ field, from, to }) => (
            <CardRow key={field.key} labelWidth={LABEL_WIDTH} label={t(`fleetSettings.${wordsOf(field)}.label`)}>
              <CardValue dim={false}>
                {t('fleetSettings.shrink.change', { from, to, unit: t(`fleetSettings.unit.${field.unit}`) })}
              </CardValue>
            </CardRow>
          ))}
        </Stack>
        <Typography sx={{ fontSize: fs.body }}>{t('fleetSettings.shrink.body')}</Typography>
      </FormDialogFrame>
    </>
  );
}
