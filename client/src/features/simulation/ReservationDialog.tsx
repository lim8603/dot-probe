import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { SimulationReservation, UpsertReservation } from './useScenario';

/**
 * 예약 행 추가/편집 다이얼로그 (TASK-158 ③ — 시안 `OrderSimulation.dc.html`
 * 예약 다이얼로그의 계약 있는 부분).
 *
 * 시안의 발행 모드 B/C(작업양식·작업지시서)와 기한은 이 다이얼로그의 **계약
 * 앞선 자리**다 — steps 는 계약에 있으나 편집 UI 는 후속이고(B5 모델 상세화와
 * 같은 자리), 편집 시 기존 행의 steps·extra_json·limit 은 **그대로 실어**
 * 보낸다: PUT 은 전체 교체라, 여기서 빼먹으면 필드를 안 보여 준 것이 아니라
 * 지운 것이 된다.
 */
export default function ReservationDialog({
  open,
  row,
  saving,
  error,
  onSave,
  onClose,
}: {
  open: boolean;
  /** `null` = 행 추가. */
  row: SimulationReservation | null;
  saving: boolean;
  error: string | null;
  onSave: (body: UpsertReservation) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  return (
    <Dialog open={open} onClose={saving ? undefined : onClose} maxWidth="sm" fullWidth>
      <DialogTitle>
        {row ? t('dialog.editTitle', { name: row.name }) : t('dialog.addTitle')}
      </DialogTitle>
      {/* key 가 폼 상태를 리셋한다 — 열릴 때마다 대상 행으로 새로 마운트되고,
          닫힘 애니메이션 동안은 마지막 값이 남는다(effect 리셋의 캐스케이드 없이). */}
      <ReservationForm
        key={open ? (row?.id ?? 'new') : 'closed'}
        row={row}
        saving={saving}
        error={error}
        onSave={onSave}
        onClose={onClose}
      />
    </Dialog>
  );
}

function ReservationForm({
  row,
  saving,
  error,
  onSave,
  onClose,
}: {
  row: SimulationReservation | null;
  saving: boolean;
  error: string | null;
  onSave: (body: UpsertReservation) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  const [name, setName] = useState(row?.name ?? '');
  const [origin, setOrigin] = useState(row?.origin ?? '');
  const [destination, setDestination] = useState(row?.destination ?? '');
  const [payloadType, setPayloadType] = useState(row?.payload_type ?? '');
  const [periodSecs, setPeriodSecs] = useState(String(row?.period_secs ?? 600));
  const [jitterSecs, setJitterSecs] = useState(String(row?.jitter_secs ?? 0));
  const [priority, setPriority] = useState(row?.priority ?? 0);
  const [paused, setPaused] = useState(row?.paused ?? false);

  const period = Number(periodSecs);
  const jitter = Number(jitterSecs);
  // 서버 422 를 미리 글로 — 저장이 거부될 값은 버튼이 눌리지 않는 것이 아니라
  // 왜인지가 보여야 한다. 최종 판정은 서버다.
  const incomplete =
    !name.trim() || !origin.trim() || !destination.trim() || !payloadType.trim();
  const badPeriod = !Number.isFinite(period) || period <= 0;
  const badJitter = !Number.isFinite(jitter) || jitter < 0;

  const submit = () => {
    onSave({
      name: name.trim(),
      origin: origin.trim(),
      destination: destination.trim(),
      payload_type: payloadType.trim(),
      period_secs: period,
      jitter_secs: jitter,
      priority,
      paused,
      // 편집이 보여 주지 않는 필드는 원본 그대로 — 전체 교체 계약(위 doc).
      limit: row?.limit ?? null,
      extra_json: row?.extra_json ?? null,
      steps: row?.steps ?? [],
      position: null,
    });
  };

  return (
    <>
      <DialogContent>
        <Stack sx={{ gap: 2, mt: 0.5 }}>
          <TextField
            size="small"
            label={t('dialog.name')}
            value={name}
            onChange={(e) => setName(e.target.value)}
            autoFocus
          />
          <Stack direction="row" sx={{ gap: 2 }}>
            <TextField
              size="small"
              fullWidth
              label={t('dialog.origin')}
              value={origin}
              onChange={(e) => setOrigin(e.target.value)}
            />
            <TextField
              size="small"
              fullWidth
              label={t('dialog.destination')}
              value={destination}
              onChange={(e) => setDestination(e.target.value)}
            />
          </Stack>
          <Stack direction="row" sx={{ gap: 2 }}>
            <TextField
              size="small"
              fullWidth
              label={t('dialog.period')}
              value={periodSecs}
              onChange={(e) => setPeriodSecs(e.target.value)}
              error={periodSecs !== '' && badPeriod}
              helperText={periodSecs !== '' && badPeriod ? t('dialog.periodInvalid') : undefined}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
            />
            <TextField
              size="small"
              fullWidth
              label={t('dialog.jitter')}
              value={jitterSecs}
              onChange={(e) => setJitterSecs(e.target.value)}
              error={jitterSecs !== '' && badJitter}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
            />
          </Stack>
          <Stack direction="row" sx={{ gap: 2 }}>
            <TextField
              size="small"
              fullWidth
              label={t('dialog.payload')}
              value={payloadType}
              onChange={(e) => setPayloadType(e.target.value)}
            />
            <TextField
              size="small"
              fullWidth
              select
              label={t('dialog.priority')}
              value={priority}
              onChange={(e) => setPriority(Number(e.target.value))}
            >
              {[0, 1, 2, 3].map((p) => (
                <MenuItem key={p} value={p}>
                  {t(`dialog.priorityLevel.${p}` as `dialog.priorityLevel.${0 | 1 | 2 | 3}`)}
                </MenuItem>
              ))}
            </TextField>
          </Stack>
          <FormControlLabel
            control={<Switch checked={paused} onChange={(e) => setPaused(e.target.checked)} />}
            label={t('dialog.paused')}
          />
          {error && (
            <Typography sx={{ fontSize: 12, color: 'error.main' }}>{error}</Typography>
          )}
        </Stack>
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button onClick={onClose} disabled={saving} color="inherit" variant="outlined">
          {t('dialog.cancel')}
        </Button>
        <Button
          onClick={submit}
          variant="contained"
          disabled={saving || incomplete || badPeriod || badJitter}
        >
          {row ? t('dialog.save') : t('dialog.add')}
        </Button>
      </DialogActions>
    </>
  );
}
