import { useCallback, useEffect, useMemo, useState } from 'react';
import { Alert, Box, Chip, IconButton, Stack, TextField, Typography } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import {
  Add as AddIcon,
  History as HistoryIcon,
  Info as InfoIcon,
  Lock as LockIcon,
  Remove as RemoveIcon,
  Rewind as RewindIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { currentAuthToken } from '../../api/client';
import { usePermission } from '../auth/usePermission';
import { getRetention, putRetention } from './fleetOpsHistory';
import { fs } from '../../theme/tokens';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { unitAdornment } from '../../components/master/withUnit';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';

/** ± 버튼 — 입력칸과 같은 높이의 외곽선 사각. */
const STEP_SX = { width: 34, height: 34, border: 1, borderColor: 'divider', borderRadius: 1 } as const;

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
  /** 값을 못 읽은 까닭 — `off` = 녹화가 꺼진 관제(503) · `unreachable` = 관제 서버에 닿지 않음. */
  const [unavailable, setUnavailable] = useState<'off' | 'unreachable' | null>(null);
  const [hist, setHist] = useState('30');
  const [rec, setRec] = useState('24');
  const [appliedDays, setAppliedDays] = useState(DEFAULT_DAYS);
  const [appliedHours, setAppliedHours] = useState(DEFAULT_HOURS);
  const [offsetMinutes, setOffsetMinutes] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);
  const [banner, setBanner] = useState<'' | 'ok' | 'fail'>('');
  const [stamp, setStamp] = useState('');

  // 열릴 때 현재 값을 한 번 읽는다. 503 만 「녹화 꺼짐」이고, 나머지 실패는 연결 문제다 — 둘을 섞지 않는다.
  useEffect(() => {
    if (!open) return;
    setBanner('');
    setSaving(false);
    if (!base) {
      setUnavailable('unreachable');
      setLoading(false);
      return;
    }
    setLoading(true);
    setUnavailable(null);
    const token = currentAuthToken();
    if (!token) {
      setUnavailable('unreachable');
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
      .catch((error: unknown) => {
        if (!alive) return;
        // `getRetention` 은 상태 코드를 `retention:<code>` 로 싣는다 — 연결 거부는 코드가 없다.
        setUnavailable(error instanceof Error && error.message === 'retention:503' ? 'off' : 'unreachable');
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

  // 푸터 왼쪽 한 줄 — 지금 이 순간의 사유(저장 결과 · 고칠 것 · 저장 안 한 변경).
  const footerCaption =
    banner === 'ok' ? (
      <Box component="span" data-retention-applied sx={{ color: 'success.main', fontWeight: 700 }}>
        {t('retention.applied', { stamp })}
      </Box>
    ) : banner === 'fail' ? (
      <Box component="span" sx={{ color: 'error.main', fontWeight: 700 }}>
        {t('retention.saveFailed')}
      </Box>
    ) : dirty ? (
      <Box component="span" sx={{ color: anyBad ? 'error.main' : 'text.secondary', fontWeight: 600 }}>
        {anyBad ? t('retention.fixToSave') : t('retention.unsaved', { count: dirtyCount })}
      </Box>
    ) : undefined;

  return (
    <FormDialogFrame
      open={open}
      title={t('retention.title')}
      subtitle={t('retention.subtitle')}
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
      onClose={onClose}
      busy={saving}
      footerCaption={footerCaption}
      cancelLabel={t('retention.cancel')}
      submitLabel={t('retention.save')}
      submitDisabled={!canEdit || !dirty || anyBad || unavailable !== null || loading}
    >
      {unavailable ? (
        <Typography sx={{ fontSize: fs.body, color: 'text.secondary', py: 3, textAlign: 'center' }} data-retention-unavailable={unavailable}>
          {unavailable === 'off' ? t('retention.unavailable') : t('retention.unreachable')}
        </Typography>
      ) : loading ? (
        <Typography sx={{ fontSize: fs.body, color: 'text.secondary', py: 3, textAlign: 'center' }}>
          {t('retention.loading')}
        </Typography>
      ) : (
        <>
          {/* 스코프 — 어느 관제를 고치는가. 권한이 없으면 같은 자리에서 잠긴 까닭을 말한다. */}
          <Alert severity="info" icon={<InfoIcon fontSize="inherit" />} sx={{ py: 0.5 }}>
            <Typography sx={{ fontSize: fs.label, fontWeight: 600 }}>
              {t('retention.scope', { solution: solutionName || t('retention.scopeFallback') })}
            </Typography>
            <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('retention.scopeNote')}</Typography>
          </Alert>
          {!canEdit && (
            <Alert severity="warning" icon={<LockIcon fontSize="inherit" />} sx={{ py: 0.5 }}>
              {t('retention.readOnlyBody')}
            </Alert>
          )}

          {/* 두 보존 축 — 같은 꼴의 카드 둘 */}
          <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))', gap: 1.5 }}>
            {fields.map((f) => (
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
                  <IconButton disabled={!canEdit} onClick={() => bump(f.key, -1)} aria-label={t('retention.decrease')} sx={STEP_SX}>
                    <RemoveIcon sx={{ fontSize: 16 }} />
                  </IconButton>
                  <TextField
                    value={f.value}
                    disabled={!canEdit}
                    error={f.err}
                    onChange={(e) => {
                      setBanner('');
                      (f.key === 'hist' ? setHist : setRec)(e.target.value);
                    }}
                    sx={{ width: 132 }}
                    slotProps={{
                      htmlInput: {
                        ...RIGHT_INPUT.htmlInput,
                        inputMode: 'numeric',
                        'aria-label': f.label,
                        'data-retention-field': f.key,
                      },
                      input: { endAdornment: unitAdornment(f.unit) },
                    }}
                  />
                  <IconButton disabled={!canEdit} onClick={() => bump(f.key, 1)} aria-label={t('retention.increase')} sx={STEP_SX}>
                    <AddIcon sx={{ fontSize: 16 }} />
                  </IconButton>
                </Stack>
                <Typography sx={{ fontSize: fs.help, color: f.err ? 'error.main' : 'probe.textFaint', fontVariantNumeric: 'tabular-nums' }}>
                  {f.err ? t('retention.invalid') : f.meta}
                </Typography>
              </Stack>
            ))}
          </Box>

          {/* 「오늘」 경계 — 읽기 전용(달력일 고정). */}
          <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap sx={{ px: 1.5, py: 1.25, borderRadius: 1, bgcolor: 'probe.bgSubtle' }}>
            <LockIcon sx={{ fontSize: 13, color: 'probe.textFaint', flex: 'none' }} />
            <Typography sx={{ fontSize: fs.caption, fontWeight: 700, color: 'text.secondary' }}>{t('retention.boundary.label')}</Typography>
            <Typography sx={{ fontSize: fs.label, fontWeight: 700, fontVariantNumeric: 'tabular-nums' }}>
              {t('retention.boundary.value', { offset: offsetMinutes == null ? '' : formatOffset(offsetMinutes) })}
            </Typography>
            <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('retention.boundary.note')}</Typography>
          </Stack>
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{t('retention.why')}</Typography>
        </>
      )}
    </FormDialogFrame>
  );
}
