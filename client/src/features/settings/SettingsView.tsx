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

/** 절 카드 격자 — 두 절이 같은 꼴 · 같은 폭의 카드를 쓴다(시안 접두어 카드). */
const CARD_GRID_SX = { display: 'grid', gridTemplateColumns: { xs: '1fr', md: 'repeat(3, minmax(0, 1fr))' }, gap: 1.5 } as const;
const CARD_SX = { p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1, bgcolor: 'probe.bgSubtle' } as const;

/** 계약 키 — API 로 같은 값을 쓰는 사람이 여기서 이름을 읽는다. 두 절이 같은 자리에 둔다. */
function ContractKey({ name }: { name: string }) {
  return (
    <Typography variant="caption" color="probe.textFaint" sx={{ fontFamily: MONO_FONT, display: 'block', mt: 0.75 }}>
      {name}
    </Typography>
  );
}

/** 서버는 0..=1 을 들고, 화면은 백분율로 보인다 — 드래프트는 화면 단위 문자열이다. */
function ratioToDraft(value: unknown): string {
  return typeof value === 'number' ? String(Math.round(value * 100)) : '';
}

function draftToRatio(draft: string): number | null {
  const percent = Number(draft.trim());
  if (draft.trim() === '' || !Number.isFinite(percent) || percent < 0 || percent > 100) return null;
  return percent / 100;
}

/**
 * 솔루션 서버 전역 설정 (TASK-176 ⑨ · Master #190 판정 8 · 시안 `SettingsView` #191).
 *
 * 기준정보와 같은 프레임 하나 — 머리(「설정」 + 범위 한 줄) → 절 「일괄 추가 접두어 기본값」
 * (칸마다 미리보기 + 계약 키) → 절 「승격 게이트」(충전기 비율, TASK-165 S1) → 하단 막대(사유
 * 한 줄 + 저장 한 버튼). administrator 미만은 읽기 전용 배너 + 잠긴 칸 + 잠긴 저장. 빈 접두어 ·
 * 범위 밖 비율은 저장이 잠기고 사유가 막대에 선다.
 *
 * ⚠ 관제(fleet) 값(운영현황 보존)은 여기 오지 않는다 — 관제마다 다른 값이라 되감기 바
 * 톱니 다이얼로그가 든다(#170 Master 결정). 「?」 안내 드로어는 공통 조각(TASK-176 뒤)에서.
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
          {/* 머리 = 기준정보 목록 머리와 같은 조각 — 제목 + 범위 태그 + 「?」 한 줄(디자인 답 7ⓑ). */}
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
          {/* 접두어 = 3열 카드(시안) — 입력은 식별자라 고정폭(답 7ⓒ) · 미리보기 칩 · 계약 키. */}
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
                    slotProps={{ htmlInput: { style: { fontFamily: MONO_FONT } } }}
                  />
                  {value.trim() && (
                    <Stack direction="row" alignItems="center" spacing={1} sx={{ mt: 1 }}>
                      <Typography variant="caption" color="text.secondary">
                        {t('settings.previewLabel')}
                      </Typography>
                      <Chip label={`${value.trim()}001`} sx={{ height: 22, fontFamily: MONO_FONT, fontWeight: 700 }} />
                    </Stack>
                  )}
                  <ContractKey name={key} />
                </Box>
              );
            })}
          </Box>
          {/* 승격 게이트 = 앞 절과 같은 카드 꼴 · 같은 폭(두 자리 숫자에 넓은 칸을 주지 않는다). 비율의 뜻은 「?」 안내가 든다. */}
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
