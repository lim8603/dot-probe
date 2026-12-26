import { useEffect, useMemo, useRef, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import {
  Alert,
  Box,
  Button,
  Divider,
  List,
  ListItem,
  ListItemButton,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Cancel, Lock, WarningAmber } from '../../components/icons';
import PageGuide from '../../components/layout/PageGuide';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { usePermission } from '../auth/usePermission';
import { type BatchKind, type Setting, SETTING_KEYS, useSettings } from './useSettings';
import { apiClient } from '../../api/client';
import type { HostClocks } from './useHostClocks';
import { useHostClocks } from './useHostClocks';
import {
  type SettingsCategory,
  type SettingsDraft,
  MAX_SERVER_NAME,
  SETTINGS_CATEGORIES,
  blockersOf,
  changesOf,
  clockBadge,
  draftOf,
  draftToRatio,
} from './settingsDraft';
import ClockSettings from './ClockSettings';
import HostClockTable from './HostClockTable';
import LoginSettings from './LoginSettings';
import { unitAdornment } from '../../components/master/withUnit';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';
import { fs, size } from '../../theme/tokens';

const PREFIX_FIELDS: Array<{ kind: BatchKind; key: string }> = [
  { kind: 'robot', key: SETTING_KEYS.batchPrefixRobot },
  { kind: 'equipment', key: SETTING_KEYS.batchPrefixEquipment },
  { kind: 'payload', key: SETTING_KEYS.batchPrefixPayload },
];

/** Width of the category list: categories stack, so a new one never widens it. */
const CATEGORY_LIST_PX = 188;

/**
 * Field grid; every section uses the same columns, so a two-digit ratio does not get a field as
 * wide as the page.
 */
const FIELD_GRID_SX = { display: 'grid', gridTemplateColumns: { xs: '1fr', md: 'repeat(3, minmax(0, 1fr))' }, gap: 2 } as const;

/**
 * Solution server-wide settings.
 *
 * The same frame as master data: a header (title and help), then a category list on the left
 * (the picked one kept in the address) and the picked category on the right with one save bar under
 * it. The categories edit one draft, so moving between them keeps what was typed and one save sends
 * whatever changed in any. The bar speaks only when save is held by what was typed, naming the
 * other category when the field is there. The time sync entry counts the
 * hosts at warning or error, with an icon beside the number, so the count is seen from General too.
 * Below administrator the screen is read-only: a banner, locked fields and a locked save.
 *
 * Fleet values such as operations history retention do not live here: they differ per fleet
 * server, so the gear dialog on the rewind bar holds them.
 */
export default function SettingsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('settings:write');
  const settings = useSettings();
  const hostClocks = useHostClocks();
  const [search, setSearch] = useSearchParams();
  const category: SettingsCategory = SETTINGS_CATEGORIES.find((key) => key === search.get('tab')) ?? 'general';
  const [base, setBase] = useState<SettingsDraft | null>(null);
  const [draft, setDraft] = useState<SettingsDraft | null>(null);
  const [busy, setBusy] = useState(false);
  /** Why the settings could not be read back after a failed save; null while what is saved is known. */
  const [savedUnknown, setSavedUnknown] = useState<string | null>(null);
  const seeded = useRef(false);

  // Seeded once both reads have answered; the clock read refreshes every half minute and must not
  // overwrite what is being typed. After a save the saved draft becomes the new base.
  useEffect(() => {
    if (seeded.current || settings.loading || (!hostClocks.clocks && !hostClocks.error)) return;
    seeded.current = true;
    const initial = draftOf(settings.values, hostClocks.clocks);
    setBase(initial);
    setDraft(initial);
  }, [settings.loading, settings.values, hostClocks.clocks, hostClocks.error]);

  const changes = useMemo(() => (draft && base ? changesOf(draft, base) : []), [draft, base]);
  const blockers = useMemo(() => (draft && base ? blockersOf(draft, base, settings.ranges) : []), [draft, base, settings.ranges]);
  const badge = clockBadge(hostClocks.clocks?.hosts ?? []);
  const patch = (next: Partial<SettingsDraft>) => setDraft((d) => (d ? { ...d, ...next } : d));
  const locked = !canWrite || !draft;

  // The read-only banner already says why save is locked, and a save is confirmed by its toast.
  const first = blockers[0];
  const note =
    canWrite && first
      ? first.category === category
        ? t(`settings.note.${first.reason}`, { max: MAX_SERVER_NAME })
        : `${t(`settings.category.${first.category}`)} — ${t(`settings.note.${first.reason}`, { max: MAX_SERVER_NAME })}`
      : '';

  // A save cut part way leaves its earlier writes on the server, and the failed one may have landed
  // with only its answer lost, so the base becomes what the server holds, read again. Unread, what is
  // saved is not known: the page says so and save stays held until a read answers.
  const reread = async () => {
    try {
      const [rows, clocks] = await Promise.all([
        apiClient.get<Setting[]>('/settings'),
        apiClient.get<HostClocks>('/host-clocks'),
      ]);
      setBase(draftOf(Object.fromEntries(rows.map((r) => [r.key, r.value])), clocks));
      setSavedUnknown(null);
    } catch (error) {
      setSavedUnknown(error instanceof Error ? error.message : String(error));
    }
  };

  const onSave = async () => {
    if (!draft || !base) return;
    setBusy(true);
    try {
      for (const { key, value } of changes) await settings.save(key, value);
      setBase(draft);
      hostClocks.refresh();
      dispatch(notificationEnqueued(t('settings.saved'), 'success'));
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      await reread();
    } finally {
      setBusy(false);
    }
  };

  const retryReread = async () => {
    setBusy(true);
    await reread();
    setBusy(false);
  };

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box', overflow: 'auto' }}>
      <Paper variant="outlined" sx={{ minHeight: 640, display: 'flex', flexDirection: 'column', borderRadius: 2.5, overflow: 'hidden' }}>
        <Box sx={{ px: 3, pt: 2.5, pb: 2 }}>
          <Stack direction="row" alignItems="center" spacing={1}>
            <Typography variant="h5" component="h1">
              {t('settings.title')}
            </Typography>
            <PageGuide page="settings" />
          </Stack>
        </Box>
        <Divider />
        <Box sx={{ display: 'flex', flex: 1, minHeight: 0 }}>
          <Box
            component="nav"
            aria-label={t('settings.category.label')}
            sx={{ width: CATEGORY_LIST_PX, flex: 'none', bgcolor: 'probe.bgSubtle', borderRight: 1, borderColor: 'divider' }}
          >
            <List disablePadding sx={{ p: 1.25, display: 'flex', flexDirection: 'column', gap: 0.25 }}>
              {SETTINGS_CATEGORIES.map((key) => (
                <ListItem key={key} disablePadding>
                  <ListItemButton
                    selected={category === key}
                    data-settings-category={key}
                    aria-current={category === key ? 'page' : undefined}
                    onClick={() => setSearch(key === 'general' ? {} : { tab: key }, { replace: true })}
                    sx={{ minHeight: 36, px: 1.25, fontSize: fs.body, fontWeight: category === key ? 600 : 500 }}
                  >
                    <Box component="span" sx={{ flex: 1, minWidth: 0 }}>
                      {t(`settings.category.${key}`)}
                    </Box>
                    {key === 'clock' && badge.worst && (
                      <Stack
                        component="span"
                        direction="row"
                        alignItems="center"
                        spacing={0.375}
                        data-settings-clock-badge={badge.worst}
                        aria-label={t(`settings.category.badge.${badge.worst}`, { count: badge.count })}
                        sx={{
                          height: size['tag-height'],
                          px: 0.75,
                          borderRadius: 10,
                          fontSize: fs.badge,
                          fontWeight: 700,
                          fontVariantNumeric: 'tabular-nums',
                          bgcolor: badge.worst === 'error' ? 'error.main' : 'probe.fillWarning',
                          color: badge.worst === 'error' ? 'error.contrastText' : 'warning.contrastText',
                        }}
                      >
                        {badge.worst === 'error' ? <Cancel sx={{ fontSize: 11 }} /> : <WarningAmber sx={{ fontSize: 11 }} />}
                        <span>{badge.count}</span>
                      </Stack>
                    )}
                  </ListItemButton>
                </ListItem>
              ))}
            </List>
          </Box>

          <Stack sx={{ flex: 1, minWidth: 0 }}>
            <Stack spacing={2.5} sx={{ flex: 1, px: 3, py: 2.5, overflowY: 'auto' }}>
              {!canWrite && (
                <Alert severity="info" icon={<Lock fontSize="inherit" />} sx={{ py: 0.5 }}>
                  {t('settings.readOnlyBanner')}
                </Alert>
              )}
              {savedUnknown !== null && (
                <Alert
                  severity="error"
                  data-settings-save-unknown
                  action={
                    <Button color="inherit" size="small" disabled={busy} onClick={() => void retryReread()}>
                      {tc('error.retry')}
                    </Button>
                  }
                >
                  {t('settings.saveUnknown', { detail: savedUnknown })}
                </Alert>
              )}
              {settings.error && <Alert severity="error">{settings.error}</Alert>}
              {category === 'clock' && hostClocks.error && (
                <Alert severity="error">{t('settings.clock.readFailed', { detail: hostClocks.error })}</Alert>
              )}
              {draft && category === 'general' && (
                <>
                  <Box>
                    <Typography variant="subtitle2" component="h2" sx={{ mb: 1.5 }}>
                      {t('settings.server.title')}
                    </Typography>
                    <Box sx={FIELD_GRID_SX}>
                      <TextField
                        label={t('settings.server.name')}
                        value={draft.serverName}
                        placeholder={t('settings.server.namePlaceholder')}
                        onChange={(e) => patch({ serverName: e.target.value })}
                        disabled={locked}
                        fullWidth
                        error={blockers.some((b) => b.reason === 'serverNameEmpty' || b.reason === 'serverNameLong')}
                      />
                    </Box>
                  </Box>
                  <Box>
                    <Typography variant="subtitle2" component="h2" sx={{ mb: 1.5 }}>
                      {t('settings.batchPrefix.title')}
                    </Typography>
                    <Box sx={FIELD_GRID_SX}>
                      {PREFIX_FIELDS.map(({ kind, key }) => {
                        const value = draft.prefixes[key] ?? '';
                        return (
                          <TextField
                            key={key}
                            label={t(`settings.batchPrefix.${kind}`)}
                            value={value}
                            onChange={(e) => patch({ prefixes: { ...draft.prefixes, [key]: e.target.value } })}
                            disabled={locked}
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
                  </Box>
                  <Box>
                    <Typography variant="subtitle2" component="h2" sx={{ mb: 1.5 }}>
                      {t('settings.gate.title')}
                    </Typography>
                    <Box sx={FIELD_GRID_SX}>
                      <TextField
                        label={t('settings.gate.chargerRatio')}
                        value={draft.ratio}
                        onChange={(e) => patch({ ratio: e.target.value })}
                        disabled={locked}
                        fullWidth
                        error={draft.ratio !== base?.ratio && draftToRatio(draft.ratio) === null}
                        helperText={
                          draft.ratio !== base?.ratio && draftToRatio(draft.ratio) === null ? t('settings.gate.invalid') : undefined
                        }
                        slotProps={{
                          htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'numeric' },
                          input: { endAdornment: unitAdornment(t('settings.gate.unit')) },
                        }}
                      />
                    </Box>
                  </Box>
                </>
              )}
              {draft && category === 'login' && (
                <LoginSettings draft={draft} base={base} ranges={settings.ranges} onChange={patch} readOnly={locked} />
              )}
              {draft && category === 'clock' && <ClockSettings draft={draft} onChange={patch} readOnly={locked} />}
              {draft && category === 'clock' && (
                <HostClockTable clocks={hostClocks.clocks} canWrite={canWrite} onChanged={hostClocks.refresh} />
              )}
            </Stack>
            <Divider />
            <Stack direction="row" alignItems="center" spacing={2} sx={{ px: 3, py: 1.5, bgcolor: 'probe.bgSubtle' }}>
              <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }} data-settings-note>
                {note}
              </Typography>
              <Button
                variant="contained"
                onClick={() => void onSave()}
                disabled={locked || busy || savedUnknown !== null || blockers.length > 0 || changes.length === 0}
              >
                {t('settings.save')}
              </Button>
            </Stack>
          </Stack>
        </Box>
      </Paper>
    </Box>
  );
}
