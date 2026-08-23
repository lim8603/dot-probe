import { useCallback, useEffect, useMemo, useState } from 'react';
import { Box, Button, Chip, Dialog, IconButton, Stack, Typography } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import {
  Add as AddIcon,
  CheckCircle as CheckIcon,
  Close as CloseIcon,
  History as HistoryIcon,
  Info as InfoIcon,
  Lock as LockIcon,
  Remove as RemoveIcon,
  Rewind as RewindIcon,
  Settings as SettingsIcon,
  Warning as WarnIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { currentAuthToken } from '../../api/client';
import { usePermission } from '../auth/usePermission';
import { getRetention, putRetention } from './fleetOpsHistory';

/** 기본값 — 서버 `RETENTION_DAYS_DEFAULT`(30) / `DEFAULT_REWIND_RETENTION_HOURS`(24)와 같다. */
const DEFAULT_DAYS = 30;
const DEFAULT_HOURS = 24;

export interface RetentionSettingsProps {
  open: boolean;
  onClose: () => void;
  /** fleet HTTP 베이스(`timelineBaseFrom(FLEET_WS_URL)`). null 이면 미연결 → 열지 않는다. */
  base: string | null;
  /** 스코프 줄에 박히는 관제(라이브 솔루션) 이름. */
  solutionName?: string | null;
}

/** 정수 파싱 — 빈 문자열은 NaN. */
function num(v: string): number {
  return v.trim() === '' ? NaN : Number(v.trim());
}
/** 1 이상의 정수가 아니면 잘못된 값. */
function bad(v: string): boolean {
  const n = num(v);
  return !Number.isInteger(n) || n < 1;
}
/** UTC offset(분) → `UTC+09:00` 표기. */
function formatOffset(minutes: number): string {
  const sign = minutes < 0 ? '-' : '+';
  const abs = Math.abs(minutes);
  const hh = String(Math.floor(abs / 60)).padStart(2, '0');
  const mm = String(abs % 60).padStart(2, '0');
  return `UTC${sign}${hh}:${mm}`;
}

/**
 * 보존 설정 다이얼로그 (ADR-056 S4, TASK-172, Master #170).
 *
 * 되감기 바 오른쪽 끝 톱니가 연다. 두 녹화 축(운영현황 이력 30일 · 리와인드 녹화
 * 24시간)의 보존 기간을 **관리자 이상**이 바꾼다 — 저장하면 fleet 이 재시작 없이
 * 즉시 적용하고 영속한다(`PUT /config/retention`). 그 미만 권한은 값만 보고 잠긴다.
 *
 * 값은 **관제(fleet)마다** 다르므로 지금 고치는 대상(라이브 솔루션 이름)을 머리에
 * 세운다. 「오늘」 경계는 달력일·서버 시간대 고정이라 읽기 전용으로만 보여 준다.
 */
export default function RetentionSettings({
  open,
  onClose,
  base,
  solutionName,
}: RetentionSettingsProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const dark = theme.palette.mode === 'dark';
  const canEdit = usePermission('fleet:configRetention');

  const [loading, setLoading] = useState(true);
  const [unavailable, setUnavailable] = useState(false);
  const [hist, setHist] = useState('30');
  const [rec, setRec] = useState('24');
  const [appliedDays, setAppliedDays] = useState(DEFAULT_DAYS);
  const [appliedHours, setAppliedHours] = useState(DEFAULT_HOURS);
  const [offsetMinutes, setOffsetMinutes] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);
  const [banner, setBanner] = useState<'' | 'ok' | 'fail'>('');
  const [stamp, setStamp] = useState('');

  // 열릴 때 현재 값을 한 번 읽는다. 503(녹화 미구성)·실패는 unavailable 로 접는다.
  useEffect(() => {
    if (!open) return;
    setBanner('');
    setSaving(false);
    if (!base) {
      setUnavailable(true);
      setLoading(false);
      return;
    }
    setLoading(true);
    setUnavailable(false);
    const token = currentAuthToken();
    if (!token) {
      setUnavailable(true);
      setLoading(false);
      return;
    }
    let alive = true;
    getRetention(base, token)
      .then((s) => {
        if (!alive) return;
        setHist(String(s.ops_history_retention_days));
        setRec(String(s.rewind_retention_hours));
        setAppliedDays(s.ops_history_retention_days);
        setAppliedHours(s.rewind_retention_hours);
        setOffsetMinutes(s.boundary_utc_offset_minutes);
        setLoading(false);
      })
      .catch(() => {
        if (!alive) return;
        setUnavailable(true);
        setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open, base]);

  const histBad = bad(hist);
  const recBad = bad(rec);
  const anyBad = histBad || recBad;
  const dirtyCount =
    (!histBad && num(hist) !== appliedDays ? 1 : 0) +
    (!recBad && num(rec) !== appliedHours ? 1 : 0) +
    (histBad ? 1 : 0) +
    (recBad ? 1 : 0);
  const dirty = dirtyCount > 0;

  const bump = useCallback(
    (which: 'hist' | 'rec', delta: number) => {
      setBanner('');
      const set = which === 'hist' ? setHist : setRec;
      set((cur) => {
        const n = Number(cur.trim());
        return String(Math.max(1, (Number.isFinite(n) ? n : 0) + delta));
      });
    },
    [],
  );

  const save = useCallback(async () => {
    if (!canEdit || anyBad || !dirty || !base) return;
    const token = currentAuthToken();
    if (!token) {
      setBanner('fail');
      return;
    }
    setSaving(true);
    try {
      const updated = await putRetention(base, token, {
        ops_history_retention_days: num(hist),
        rewind_retention_hours: num(rec),
      });
      setAppliedDays(updated.ops_history_retention_days);
      setAppliedHours(updated.rewind_retention_hours);
      setHist(String(updated.ops_history_retention_days));
      setRec(String(updated.rewind_retention_hours));
      const now = new Date();
      const two = (n: number) => String(n).padStart(2, '0');
      setStamp(`${two(now.getHours())}:${two(now.getMinutes())}:${two(now.getSeconds())}`);
      setBanner('ok');
    } catch {
      setBanner('fail');
    } finally {
      setSaving(false);
    }
  }, [canEdit, anyBad, dirty, base, hist, rec]);

  const fields = useMemo(
    () =>
      [
        {
          key: 'hist' as const,
          Icon: HistoryIcon,
          color: theme.palette.primary.main,
          label: t('retention.history.label'),
          axis: t('retention.history.axis'),
          note: t('retention.history.note'),
          unit: t('retention.unit.days'),
          value: hist,
          err: histBad,
          meta: t('retention.history.meta', { applied: appliedDays }),
        },
        {
          key: 'rec' as const,
          Icon: RewindIcon,
          color: theme.palette.secondary.main,
          label: t('retention.recording.label'),
          axis: t('retention.recording.axis'),
          note: t('retention.recording.note'),
          unit: t('retention.unit.hours'),
          value: rec,
          err: recBad,
          meta: t('retention.recording.meta', { applied: appliedHours }),
        },
      ],
    [theme, t, hist, rec, histBad, recBad, appliedDays, appliedHours],
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth="sm"
      fullWidth
      slotProps={{ paper: { sx: { borderRadius: 3, width: 660, maxWidth: '100%' } } }}
    >
      {/* 헤드 — 톱니 + 제목 + (읽기전용 칩) + 닫기 */}
      <Stack
        direction="row"
        alignItems="flex-start"
        spacing={1.25}
        sx={{ px: 2.25, pt: 1.75, pb: 1.5, borderBottom: '1px solid', borderColor: 'divider' }}
      >
        <SettingsIcon sx={{ fontSize: 18, color: 'text.secondary', mt: 0.25 }} />
        <Box sx={{ minWidth: 0, flex: 1 }}>
          <Typography sx={{ fontSize: 15, fontWeight: 700 }}>{t('retention.title')}</Typography>
          <Typography sx={{ fontSize: 12, color: 'text.secondary' }}>
            {t('retention.subtitle')}
          </Typography>
        </Box>
        {!canEdit && (
          <Chip
            size="small"
            icon={<LockIcon sx={{ fontSize: 12 }} />}
            label={t('retention.readOnly')}
            sx={{ height: 22, fontSize: 11, fontWeight: 700 }}
          />
        )}
        <IconButton
          size="small"
          onClick={onClose}
          aria-label={t('retention.close')}
          sx={{ width: 26, height: 26, borderRadius: '7px', border: '1px solid', borderColor: 'divider' }}
        >
          <CloseIcon sx={{ fontSize: 15 }} />
        </IconButton>
      </Stack>

      <Stack spacing={1.75} sx={{ px: 2.25, py: 2 }}>
        {unavailable ? (
          <Typography sx={{ fontSize: 13, color: 'text.secondary', py: 2, textAlign: 'center' }}>
            {t('retention.unavailable')}
          </Typography>
        ) : loading ? (
          <Typography sx={{ fontSize: 13, color: 'text.secondary', py: 2, textAlign: 'center' }}>
            {t('retention.loading')}
          </Typography>
        ) : (
          <>
            {/* 스코프 — 어느 관제(fleet)를 고치는가 */}
            <Stack
              direction="row"
              spacing={1}
              sx={{
                alignItems: 'flex-start',
                p: 1.25,
                borderRadius: 2,
                border: '1px solid',
                borderColor: 'divider',
                bgcolor: alpha(theme.palette.secondary.main, dark ? 0.1 : 0.06),
              }}
            >
              <InfoIcon sx={{ fontSize: 14, color: 'secondary.main', mt: 0.25, flex: 'none' }} />
              <Box sx={{ minWidth: 0 }}>
                <Typography sx={{ fontSize: 12.5, fontWeight: 600, lineHeight: 1.5 }}>
                  {t('retention.scope', { solution: solutionName || t('retention.scopeFallback') })}
                </Typography>
                <Typography sx={{ fontSize: 11.5, color: 'text.secondary', lineHeight: 1.5 }}>
                  {t('retention.scopeNote')}
                </Typography>
              </Box>
            </Stack>

            {/* 읽기전용 배너 — 관리자 미만 */}
            {!canEdit && (
              <Stack
                direction="row"
                spacing={1}
                sx={{
                  alignItems: 'center',
                  p: 1.25,
                  borderRadius: 2,
                  border: '1px solid',
                  borderColor: 'divider',
                  bgcolor: 'action.hover',
                }}
              >
                <LockIcon sx={{ fontSize: 14, color: 'text.secondary', flex: 'none' }} />
                <Typography sx={{ fontSize: 12.5, color: 'text.secondary' }}>
                  {t('retention.readOnlyBody')}
                </Typography>
              </Stack>
            )}

            {/* 두 보존 축 — 한 카드 두 필드 */}
            <Box
              sx={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fit, minmax(272px, 1fr))',
                gap: 1.5,
              }}
            >
              {fields.map((f) => (
                <Stack
                  key={f.key}
                  spacing={0.875}
                  sx={{ p: 2, borderRadius: 2.25, border: '1px solid', borderColor: 'divider' }}
                >
                  <Stack direction="row" alignItems="center" spacing={0.875}>
                    <f.Icon sx={{ fontSize: 15, color: f.color, flex: 'none' }} />
                    <Typography sx={{ fontSize: 13.5, fontWeight: 700 }}>{f.label}</Typography>
                    <Chip
                      size="small"
                      label={f.axis}
                      sx={{
                        ml: 'auto',
                        height: 18,
                        fontSize: 10.5,
                        fontWeight: 700,
                        color: f.color,
                        bgcolor: alpha(f.color, dark ? 0.16 : 0.1),
                      }}
                    />
                  </Stack>
                  <Typography sx={{ fontSize: 12, color: 'text.secondary', lineHeight: 1.5 }}>
                    {f.note}
                  </Typography>
                  <Stack direction="row" alignItems="center" spacing={0.875} sx={{ mt: 0.25 }}>
                    <IconButton
                      size="small"
                      disabled={!canEdit}
                      onClick={() => bump(f.key, -1)}
                      aria-label={t('retention.decrease')}
                      sx={{ width: 30, height: 34, borderRadius: '7px', border: '1px solid', borderColor: 'divider' }}
                    >
                      <RemoveIcon sx={{ fontSize: 14 }} />
                    </IconButton>
                    <Box
                      component="input"
                      inputMode="numeric"
                      data-retention-field={f.key}
                      disabled={!canEdit}
                      value={f.value}
                      onChange={(e: React.ChangeEvent<HTMLInputElement>) => {
                        setBanner('');
                        (f.key === 'hist' ? setHist : setRec)(e.target.value);
                      }}
                      sx={{
                        width: 74,
                        height: 34,
                        px: 1.25,
                        textAlign: 'right',
                        borderRadius: '7px',
                        border: '1px solid',
                        borderColor: f.err ? 'error.main' : 'divider',
                        bgcolor: 'background.default',
                        color: 'text.primary',
                        font: 'inherit',
                        fontSize: 14.5,
                        fontWeight: 700,
                        fontVariantNumeric: 'tabular-nums',
                        '&:disabled': { color: 'text.secondary', bgcolor: 'action.disabledBackground' },
                      }}
                    />
                    <Typography sx={{ fontSize: 12.5, fontWeight: 700, color: 'text.secondary', flex: 'none' }}>
                      {f.unit}
                    </Typography>
                    <IconButton
                      size="small"
                      disabled={!canEdit}
                      onClick={() => bump(f.key, 1)}
                      aria-label={t('retention.increase')}
                      sx={{ width: 30, height: 34, borderRadius: '7px', border: '1px solid', borderColor: 'divider' }}
                    >
                      <AddIcon sx={{ fontSize: 14 }} />
                    </IconButton>
                  </Stack>
                  <Typography
                    sx={{ fontSize: 11.5, color: 'text.disabled', fontVariantNumeric: 'tabular-nums' }}
                  >
                    {f.meta}
                  </Typography>
                  {f.err && (
                    <Stack direction="row" alignItems="center" spacing={0.75}>
                      <WarnIcon sx={{ fontSize: 13, color: 'error.main' }} />
                      <Typography sx={{ fontSize: 11.5, fontWeight: 700, color: 'error.main' }}>
                        {t('retention.invalid')}
                      </Typography>
                    </Stack>
                  )}
                </Stack>
              ))}
            </Box>

            {/* 왜 두 값이 다른가 */}
            <Stack direction="row" spacing={1} sx={{ alignItems: 'flex-start', px: 0.25 }}>
              <InfoIcon sx={{ fontSize: 14, color: 'text.disabled', mt: 0.125, flex: 'none' }} />
              <Typography sx={{ fontSize: 12, color: 'text.secondary', lineHeight: 1.55 }}>
                {t('retention.why')}
              </Typography>
            </Stack>

            {/* 「오늘」 경계 — 읽기 전용(달력일 고정) */}
            <Stack
              direction="row"
              spacing={1.125}
              sx={{
                alignItems: 'center',
                flexWrap: 'wrap',
                p: 1.375,
                borderRadius: 2,
                border: '1px dashed',
                borderColor: 'divider',
                bgcolor: 'action.hover',
              }}
            >
              <LockIcon sx={{ fontSize: 13, color: 'text.disabled', flex: 'none' }} />
              <Typography sx={{ fontSize: 12, fontWeight: 700, color: 'text.secondary' }}>
                {t('retention.boundary.label')}
              </Typography>
              <Typography
                sx={{ fontSize: 12.5, fontWeight: 700, fontVariantNumeric: 'tabular-nums' }}
              >
                {t('retention.boundary.value', {
                  offset: offsetMinutes == null ? '' : formatOffset(offsetMinutes),
                })}
              </Typography>
              <Typography sx={{ fontSize: 11.5, color: 'text.disabled' }}>
                {t('retention.boundary.note')}
              </Typography>
            </Stack>
          </>
        )}
      </Stack>

      {/* 푸터 — 상태 + 취소/저장 */}
      {!unavailable && !loading && (
        <Stack
          direction="row"
          alignItems="center"
          spacing={1.25}
          sx={{ px: 2.25, py: 1.5, borderTop: '1px solid', borderColor: 'divider' }}
        >
          {banner === 'ok' && (
            <Chip
              size="small"
              color="success"
              data-retention-applied
              icon={<CheckIcon sx={{ fontSize: 13 }} />}
              label={t('retention.applied', { stamp })}
              sx={{ height: 26, fontSize: 12, fontWeight: 700, color: '#fff' }}
            />
          )}
          {banner === 'fail' && (
            <Chip
              size="small"
              icon={<WarnIcon sx={{ fontSize: 13 }} />}
              label={t('retention.saveFailed')}
              sx={{
                height: 26,
                fontSize: 12,
                fontWeight: 700,
                color: 'error.main',
                bgcolor: alpha(theme.palette.error.main, dark ? 0.14 : 0.08),
              }}
            />
          )}
          {banner === '' && dirty && (
            <Typography
              sx={{ fontSize: 12, fontWeight: 600, color: anyBad ? 'error.main' : 'text.secondary' }}
            >
              {anyBad ? t('retention.fixToSave') : t('retention.unsaved', { count: dirtyCount })}
            </Typography>
          )}
          <Box sx={{ flex: 1 }} />
          <Button variant="outlined" size="small" onClick={onClose} sx={{ borderRadius: 2 }}>
            {t('retention.cancel')}
          </Button>
          <Button
            variant="contained"
            size="small"
            disabled={!canEdit || !dirty || anyBad || saving}
            onClick={save}
            sx={{ borderRadius: 2 }}
          >
            {t('retention.save')}
          </Button>
        </Stack>
      )}
    </Dialog>
  );
}
