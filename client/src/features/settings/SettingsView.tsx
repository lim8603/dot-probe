import { useEffect, useMemo, useState } from 'react';
import { Alert, Box, Button, Divider, Paper, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Lock } from '../../components/icons';
import PageGuide from '../../components/layout/PageGuide';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { usePermission } from '../auth/usePermission';
import { type BatchKind, SETTING_KEYS, useSettings } from './useSettings';
import { unitAdornment } from '../../components/master/withUnit';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';

const PREFIX_FIELDS: Array<{ kind: BatchKind; key: string }> = [
  { kind: 'robot', key: SETTING_KEYS.batchPrefixRobot },
  { kind: 'equipment', key: SETTING_KEYS.batchPrefixEquipment },
  { kind: 'payload', key: SETTING_KEYS.batchPrefixPayload },
];

const RATIO_KEY = SETTING_KEYS.gateChargerRatio;

/**
 * Field grid; both sections use the same columns, so a two-digit ratio does not get a field as
 * wide as the page.
 */
const FIELD_GRID_SX = { display: 'grid', gridTemplateColumns: { xs: '1fr', md: 'repeat(3, minmax(0, 1fr))' }, gap: 2 } as const;

/** The server holds 0..=1 and the screen shows a percentage; the draft is a string in screen units. */
function ratioToDraft(value: unknown): string {
  return typeof value === 'number' ? String(Math.round(value * 100)) : '';
}

function draftToRatio(draft: string): number | null {
  const percent = Number(draft.trim());
  if (draft.trim() === '' || !Number.isFinite(percent) || percent < 0 || percent > 100) return null;
  return percent / 100;
}

/**
 * Solution server-wide settings.
 *
 * The same frame as master data: a header (title and help), the section for batch-create prefix
 * defaults (each field previews the first serial), the promotion gate section (charger ratio) and
 * a bottom bar with one save button. The bar speaks only when save is locked by what was typed (an
 * empty prefix, an out-of-range ratio); what the values do and that they apply server-wide is in
 * the help drawer. Below administrator the screen is read-only: a banner, locked fields and a
 * locked save.
 *
 * Fleet values such as operations history retention do not live here: they differ per
 * fleet server, so the gear dialog on the rewind bar holds them.
 */
export default function SettingsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('settings:write');
  const settings = useSettings();
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (settings.loading) return;
    setDraft({
      ...Object.fromEntries(
        PREFIX_FIELDS.map(({ key }) => [key, typeof settings.values[key] === 'string' ? (settings.values[key] as string) : '']),
      ),
      [RATIO_KEY]: ratioToDraft(settings.values[RATIO_KEY]),
    });
  }, [settings.loading, settings.values]);

  const changedPrefixes = useMemo(
    () => PREFIX_FIELDS.filter(({ key }) => (draft[key] ?? '') !== (settings.values[key] ?? '')),
    [draft, settings.values],
  );
  const ratioChanged = (draft[RATIO_KEY] ?? '') !== ratioToDraft(settings.values[RATIO_KEY]);
  const ratioInvalid = ratioChanged && draftToRatio(draft[RATIO_KEY] ?? '') === null;
  const changedCount = changedPrefixes.length + (ratioChanged ? 1 : 0);
  const anyEmpty = PREFIX_FIELDS.some(({ key }) => !(draft[key] ?? '').trim());
  // The read-only banner already says why save is locked, and a save is confirmed by its toast.
  const note = canWrite && anyEmpty ? t('settings.note.empty') : canWrite && ratioInvalid ? t('settings.gate.invalid') : '';

  const onSave = async () => {
    setBusy(true);
    try {
      for (const { key } of changedPrefixes) {
        await settings.save(key, draft[key].trim());
      }
      const ratio = draftToRatio(draft[RATIO_KEY] ?? '');
      if (ratioChanged && ratio !== null) {
        await settings.save(RATIO_KEY, ratio);
      }
      dispatch(notificationEnqueued(t('settings.saved'), 'success'));
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box', overflow: 'auto' }}>
      <Paper
        variant="outlined"
        sx={{ minHeight: 640, display: 'flex', flexDirection: 'column', borderRadius: 2.5 }}
      >
        <Box sx={{ px: 3, pt: 2.5, pb: 2 }}>
          <Stack direction="row" alignItems="center" spacing={1}>
            <Typography variant="h5" component="h1">
              {t('settings.title')}
            </Typography>
            <PageGuide page="settings" />
          </Stack>
        </Box>
        <Divider />
        {!canWrite && (
          <Alert severity="info" icon={<Lock fontSize="inherit" />} sx={{ mx: 3, mt: 2, py: 0.5 }}>
            {t('settings.readOnlyBanner')}
          </Alert>
        )}
        {settings.error && (
          <Alert severity="error" sx={{ mx: 3, mt: 2 }}>
            {settings.error}
          </Alert>
        )}
        <Box sx={{ px: 3, py: 2.5, flex: 1 }}>
          <Typography variant="subtitle2" component="h2" sx={{ mb: 1.5 }}>
            {t('settings.batchPrefix.title')}
          </Typography>
          <Box sx={FIELD_GRID_SX}>
            {PREFIX_FIELDS.map(({ kind, key }) => {
              const value = draft[key] ?? '';
              return (
                <TextField
                  key={key}
                  label={t(`settings.batchPrefix.${kind}`)}
                  value={value}
                  onChange={(e) => setDraft((d) => ({ ...d, [key]: e.target.value }))}
                  disabled={!canWrite || settings.loading}
                  required
                  fullWidth
                  error={!value.trim()}
                  helperText={
                    value.trim()
                      ? t('settings.preview', { sample: `${value.trim()}001` })
                      : t('settings.validation.required')
                  }
                />
              );
            })}
          </Box>
          <Typography variant="subtitle2" component="h2" sx={{ mt: 4, mb: 1.5 }}>
            {t('settings.gate.title')}
          </Typography>
          <Box sx={FIELD_GRID_SX}>
            <TextField
              label={t('settings.gate.chargerRatio')}
              value={draft[RATIO_KEY] ?? ''}
              onChange={(e) => setDraft((d) => ({ ...d, [RATIO_KEY]: e.target.value }))}
              disabled={!canWrite || settings.loading}
              fullWidth
              error={ratioInvalid}
              helperText={ratioInvalid ? t('settings.gate.invalid') : undefined}
              slotProps={{
                htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'numeric' },
                input: { endAdornment: unitAdornment(t('settings.gate.unit')) },
              }}
            />
          </Box>
        </Box>
        <Divider />
        <Stack direction="row" alignItems="center" spacing={2} sx={{ px: 3, py: 1.5 }}>
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
            {note}
          </Typography>
          <Button
            variant="contained"
            onClick={() => void onSave()}
            disabled={!canWrite || busy || anyEmpty || ratioInvalid || changedCount === 0}
          >
            {t('settings.save')}
          </Button>
        </Stack>
      </Paper>
    </Box>
  );
}
