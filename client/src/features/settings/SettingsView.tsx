import { useEffect, useMemo, useState } from 'react';
import { Alert, Box, Button, Chip, Divider, Paper, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Lock } from '../../components/icons';
import PageGuide from '../../components/layout/PageGuide';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { usePermission } from '../auth/usePermission';
import { type BatchKind, SETTING_KEYS, useSettings } from './useSettings';
import { MONO_FONT } from '../../theme/theme';
import { unitAdornment } from '../../components/master/withUnit';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';
import { fs } from '../../theme/tokens';

const PREFIX_FIELDS: Array<{ kind: BatchKind; key: string }> = [
  { kind: 'robot', key: SETTING_KEYS.batchPrefixRobot },
  { kind: 'equipment', key: SETTING_KEYS.batchPrefixEquipment },
  { kind: 'payload', key: SETTING_KEYS.batchPrefixPayload },
];

const RATIO_KEY = SETTING_KEYS.gateChargerRatio;

/** Section card grid; both sections use cards of the same shape and width. */
const CARD_GRID_SX = { display: 'grid', gridTemplateColumns: { xs: '1fr', md: 'repeat(3, minmax(0, 1fr))' }, gap: 1.5 } as const;
const CARD_SX = { p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1, bgcolor: 'probe.bgSubtle' } as const;

/**
 * Contract key: whoever sets the same value through the API reads the name here. Both
 * sections place it in the same spot.
 */
function ContractKey({ name }: { name: string }) {
  return (
    <Typography variant="caption" color="probe.textFaint" sx={{ fontFamily: MONO_FONT, display: 'block', mt: 0.75 }}>
      {name}
    </Typography>
  );
}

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
 * The same frame as master data: a header (title and one scope line), the section for
 * batch-create prefix defaults (a preview and a contract key per field), the promotion gate
 * section (charger ratio) and a bottom bar with one reason line and one save button. Below
 * administrator the screen is read-only: a banner, locked fields and a locked save. An
 * empty prefix or an out-of-range ratio locks save and puts the reason on the bar.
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
  const [saved, setSaved] = useState(false);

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
  const note = !canWrite
    ? t('settings.note.readOnly')
    : anyEmpty
      ? t('settings.note.empty')
      : ratioInvalid
        ? t('settings.gate.invalid')
        : saved && changedCount === 0
          ? t('settings.note.saved')
          : t('settings.note.idle');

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
      setSaved(true);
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
          {/* Header: the same piece as the master-data list header, with title, scope tag and help. */}
          <Stack direction="row" alignItems="center" spacing={1}>
            <Typography variant="h5" component="h1">
              {t('settings.title')}
            </Typography>
            <Chip label={t('settings.scope')} sx={{ height: 22, fontSize: fs.tag }} />
            <PageGuide page="settings" />
          </Stack>
        </Box>
        <Divider />
        {!canWrite && (
          <Alert severity="info" icon={<Lock fontSize="inherit" />} sx={{ mx: 3, mt: 2, py: 0.5 }}>
            <Typography variant="body2" sx={{ fontWeight: 600 }}>
              {t('settings.readOnlyBanner')}
            </Typography>
            <Typography variant="caption" color="text.secondary">
              {t('settings.readOnlyDetail')}
            </Typography>
          </Alert>
        )}
        {settings.error && (
          <Alert severity="error" sx={{ mx: 3, mt: 2 }}>
            {settings.error}
          </Alert>
        )}
        <Box sx={{ px: 3, py: 2.5, flex: 1 }}>
          <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 0.5 }}>
            <Typography variant="subtitle2" component="h2">
              {t('settings.batchPrefix.title')}
            </Typography>
            <Chip label={t('settings.sectionMeta')} sx={{ height: 20, fontSize: fs.tag }} />
          </Stack>
          <Typography variant="body2" color="text.secondary" sx={{ mb: 2 }}>
            {t('settings.batchPrefix.why')}
          </Typography>
          {/* Prefixes: three-column cards, each with a preview chip and a contract key. */}
          <Box sx={CARD_GRID_SX}>
            {PREFIX_FIELDS.map(({ kind, key }) => {
              const value = draft[key] ?? '';
              return (
                <Box key={key} sx={CARD_SX}>
                  <TextField
                    label={t(`settings.batchPrefix.${kind}`)}
                    value={value}
                    onChange={(e) => {
                      setSaved(false);
                      setDraft((d) => ({ ...d, [key]: e.target.value }));
                    }}
                    disabled={!canWrite || settings.loading}
                    required
                    fullWidth
                    error={!value.trim()}
                    helperText={!value.trim() ? t('settings.validation.required') : undefined}
                  />
                  {value.trim() && (
                    <Stack direction="row" alignItems="center" spacing={1} sx={{ mt: 1 }}>
                      <Typography variant="caption" color="text.secondary">
                        {t('settings.previewLabel')}
                      </Typography>
                      <Chip label={`${value.trim()}001`} sx={{ height: 22, fontWeight: 700 }} />
                    </Stack>
                  )}
                  <ContractKey name={key} />
                </Box>
              );
            })}
          </Box>
          {/*
           * Promotion gate: the same card shape and width as the previous section, so a two-digit
           * number does not get a wide field. The help drawer explains the ratio.
           */}
          <Stack direction="row" alignItems="center" spacing={1} sx={{ mt: 4, mb: 1.5 }}>
            <Typography variant="subtitle2" component="h2">
              {t('settings.gate.title')}
            </Typography>
            <Chip label={t('settings.sectionMeta')} sx={{ height: 20, fontSize: fs.tag }} />
          </Stack>
          <Box sx={CARD_GRID_SX}>
            <Box sx={CARD_SX}>
              <TextField
                label={t('settings.gate.chargerRatio')}
                value={draft[RATIO_KEY] ?? ''}
                onChange={(e) => {
                  setSaved(false);
                  setDraft((d) => ({ ...d, [RATIO_KEY]: e.target.value }));
                }}
                disabled={!canWrite || settings.loading}
                fullWidth
                error={ratioInvalid}
                helperText={ratioInvalid ? t('settings.gate.invalid') : undefined}
                slotProps={{
                  htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'numeric' },
                  input: { endAdornment: unitAdornment(t('settings.gate.unit')) },
                }}
              />
              <ContractKey name={RATIO_KEY} />
            </Box>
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
