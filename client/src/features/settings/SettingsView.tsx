import { useEffect, useMemo, useState } from 'react';
import { Alert, Box, Button, Chip, Paper, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { usePermission } from '../auth/usePermission';
import { type BatchKind, SETTING_KEYS, useSettings } from './useSettings';

const PREFIX_FIELDS: Array<{ kind: BatchKind; key: string }> = [
  { kind: 'robot', key: SETTING_KEYS.batchPrefixRobot },
  { kind: 'equipment', key: SETTING_KEYS.batchPrefixEquipment },
  { kind: 'payload', key: SETTING_KEYS.batchPrefixPayload },
];

/**
 * 솔루션 서버 전역 설정 (TASK-176 ⑨ · Master #190 판정 8) — 시안 요청 중인 골격의
 * tracer. 첫 절 = 일괄 추가 접두어 기본값 3칸. 관리자 이상만 고치고 그 미만은 값만 본다.
 *
 * ⚠ 관제(fleet) 값(운영현황 보존)은 여기 오지 않는다 — 관제마다 다른 값이라 되감기 바
 * 톱니 다이얼로그가 든다(#170 Master 결정).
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
    setDraft(
      Object.fromEntries(
        PREFIX_FIELDS.map(({ key }) => [key, typeof settings.values[key] === 'string' ? (settings.values[key] as string) : '']),
      ),
    );
  }, [settings.loading, settings.values]);

  const changed = useMemo(
    () => PREFIX_FIELDS.filter(({ key }) => (draft[key] ?? '') !== (settings.values[key] ?? '')),
    [draft, settings.values],
  );
  const invalid = PREFIX_FIELDS.some(({ key }) => !(draft[key] ?? '').trim());

  const onSave = async () => {
    setBusy(true);
    try {
      for (const { key } of changed) {
        await settings.save(key, draft[key].trim());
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
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box', overflow: 'auto' }}>
      <Stack direction="row" alignItems="center" spacing={1.5} sx={{ mb: 0.5 }}>
        <Typography component="h1" sx={{ fontSize: 22, fontWeight: 600 }}>
          {t('settings.title')}
        </Typography>
        {!canWrite && <Chip size="small" variant="outlined" label={t('settings.readOnly')} />}
      </Stack>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 2 }}>
        {t('settings.subtitle')}
      </Typography>
      {settings.error && (
        <Alert severity="error" sx={{ mb: 2 }}>
          {settings.error}
        </Alert>
      )}
      <Paper variant="outlined" sx={{ p: 2.5, maxWidth: 720 }}>
        <Typography component="h2" sx={{ fontSize: 16, fontWeight: 600, mb: 0.5 }}>
          {t('settings.batchPrefix.title')}
        </Typography>
        <Typography variant="body2" color="text.secondary" sx={{ mb: 2 }}>
          {t('settings.batchPrefix.caption')}
        </Typography>
        <Stack spacing={2}>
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
                error={!value.trim()}
                helperText={
                  !value.trim()
                    ? t('settings.validation.required')
                    : t('settings.preview', { sample: `${value.trim()}001` })
                }
                slotProps={{ input: { sx: { fontFamily: 'monospace' } } }}
              />
            );
          })}
        </Stack>
        {canWrite && (
          <Stack direction="row" justifyContent="flex-end" sx={{ mt: 2 }}>
            <Button
              variant="contained"
              onClick={() => void onSave()}
              disabled={busy || invalid || changed.length === 0}
            >
              {t('settings.save')}
            </Button>
          </Stack>
        )}
      </Paper>
    </Box>
  );
}
