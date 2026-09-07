import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Divider,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import InstructionStepEditor from './InstructionStepEditor';
import {
  categoryChipColor,
  stepBody,
  toEditSteps,
  toStepInputs,
  type InstructionEditStep,
} from './workInstructionMeta';

type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type InstructionStep = components['schemas']['InstructionStep'];
type PackDetail = components['schemas']['PackDetail'];
type UpsertPack = components['schemas']['UpsertPack'];

interface Props {
  /** 선택된 팩(목록 행) — id 로 상세를 조회한다. 부모가 key={pack.id} 로 렌더. */
  pack: WorkInstructionPack;
  canWrite: boolean;
  /** 목록에 반영될 변화(명칭 · 버전 · 해시) 후 — 부모가 목록을 재조회. */
  onChanged: () => void;
  /** 삭제 성공 — 부모가 선택 해제 + 재조회. */
  onDeleted: () => void;
}

/** 읽기 전용 스텝 시퀀스 — 승인·검토·비활성 상태에서 리치 본문을 보여준다. */
function StepReadList({ steps }: { steps: InstructionStep[] }) {
  const { t } = useTranslation('solution');
  if (steps.length === 0) {
    return (
      <Typography variant="body2" color="text.disabled">
        {t('workInstructions.steps.emptyRead')}
      </Typography>
    );
  }
  return (
    <Stack spacing={1.5}>
      {steps.map((step, index) => (
        <Box key={step.id} sx={{ border: '1px solid', borderColor: 'divider', borderRadius: 1, p: 1.5 }}>
          <Stack direction="row" spacing={1} alignItems="center">
            <Chip size="small" label={index + 1} sx={{ fontWeight: 700 }} />
            {step.step_type && (
              <Chip
                size="small"
                color={categoryChipColor(step.step_type)}
                label={t(`workInstructions.steps.categories.${step.step_type}`, step.step_type)}
              />
            )}
          </Stack>
          <Typography variant="body2" sx={{ mt: 1, whiteSpace: 'pre-wrap', lineHeight: 1.6 }}>
            {stepBody(step.parameters)}
          </Typography>
        </Box>
      ))}
    </Stack>
  );
}

/**
 * 작업지시서 상세 패널 — 승인 헤더 + 스텝(Draft 편집 / 그 외 읽기) (TASK-137).
 *
 * 상세는 `PackDetail`(팩 + 순차 스텝)로 별도 조회하며, ETag 를 낙관적 잠금
 * (If-Match) 에 쓴다. 편집(명칭·스텝)은 Draft 에서만 — 저장 시 서버가 해시를
 * 재계산한다. 승인 워크플로우(submit/approve/reject/clone)는 서버 상태머신을
 * 호출하고, 성공 후 상세를 재조회한다. 삭제는 Approved 를 제외한 상태에서만.
 */
export default function WorkInstructionDetailPanel({ pack, canWrite, onChanged, onDeleted }: Props) {
  const { t, i18n } = useTranslation('solution');
  const dispatch = useAppDispatch();

  const [detail, setDetail] = useState<PackDetail | null>(null);
  const [etag, setEtag] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [name, setName] = useState('');
  const [steps, setSteps] = useState<InstructionEditStep[]>([]);
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const applyDetail = useCallback((data: PackDetail, nextEtag: string | null) => {
    setDetail(data);
    setEtag(nextEtag);
    setName(data.pack.name);
    setSteps(toEditSteps(data.steps));
    setDirty(false);
  }, []);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await apiClient.getWithMeta<PackDetail>(`/work-instructions/${pack.id}`);
      applyDetail(res.data, res.etag);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [pack.id, applyDetail]);

  useEffect(() => {
    void load();
  }, [load]);

  const toastError = useCallback(
    (e: unknown) => {
      dispatch(notificationEnqueued(e instanceof Error ? e.message : String(e), 'error'));
    },
    [dispatch],
  );

  // 머리는 언제나 편집된다(ADR-065): 핀한 솔루션이 있으면 서버가 저장을 새 버전으로
  // 만들고, 없으면 제자리다. 「핀 n → v{n+1}」 안내 막대는 S1(편집 토글)의 몫.
  const save = async () => {
    if (!canWrite) return;
    setBusy(true);
    try {
      const body: UpsertPack = {
        name: name.trim(),
        steps: toStepInputs(steps),
        organization_id: detail?.pack.organization_id ?? null,
      };
      const res = await apiClient.putWithMeta<PackDetail>(`/work-instructions/${pack.id}`, body, {
        ifMatch: etag ?? undefined,
      });
      applyDetail(res.data, res.etag);
      dispatch(notificationEnqueued(t('workInstructions.detail.saved'), 'success'));
      onChanged();
    } catch (e) {
      if (e instanceof ApiError && e.status === 412) {
        dispatch(notificationEnqueued(t('workInstructions.detail.conflict'), 'warning'));
        await load();
      } else {
        toastError(e);
      }
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    setBusy(true);
    try {
      await apiClient.del(`/work-instructions/${pack.id}`, { ifMatch: etag ?? undefined });
      setConfirmDelete(false);
      dispatch(notificationEnqueued(t('workInstructions.detail.deleted'), 'success'));
      onDeleted();
    } catch (e) {
      if (e instanceof ApiError && e.status === 412) {
        dispatch(notificationEnqueued(t('workInstructions.detail.conflict'), 'warning'));
        setConfirmDelete(false);
        await load();
      } else {
        toastError(e);
      }
    } finally {
      setBusy(false);
    }
  };

  if (loading) {
    return (
      <Box sx={{ display: 'flex', justifyContent: 'center', p: 4 }}>
        <CircularProgress />
      </Box>
    );
  }
  if (error) {
    return <Alert severity="error">{error}</Alert>;
  }
  if (!detail) return null;

  return (
    <Box>
      {/* 머리 — 이름 + `v{n}`. 해시는 화면에 없다(ADR-065 결정 4). */}
      <Stack direction="row" alignItems="center" spacing={1} sx={{ minWidth: 0 }}>
        <Typography variant="h6" noWrap sx={{ fontWeight: 700 }}>
          {detail.pack.name}
        </Typography>
        <Chip size="small" color="primary" label={`v${detail.pack.version}`} />
        {detail.pack.referenced_by_count > 0 && (
          <Chip
            size="small"
            variant="outlined"
            label={t('workInstructions.detail.pinnedBy', { count: detail.pack.referenced_by_count })}
          />
        )}
      </Stack>

      <Divider sx={{ my: 2 }} />

      {canWrite ? (
        <Stack spacing={2}>
          <TextField
            label={t('workInstructions.detail.name')}
            required
            value={name}
            onChange={(e) => {
              setName(e.target.value);
              setDirty(true);
            }}
          />
          <InstructionStepEditor
            steps={steps}
            onChange={(next) => {
              setSteps(next);
              setDirty(true);
            }}
          />
          <Stack direction="row" justifyContent="space-between" alignItems="center">
            <Button color="error" onClick={() => setConfirmDelete(true)} disabled={busy}>
              {t('workInstructions.detail.delete')}
            </Button>
            <Button
              variant="contained"
              onClick={() => void save()}
              disabled={!dirty || busy || !name.trim()}
            >
              {t('workInstructions.detail.save')}
            </Button>
          </Stack>
        </Stack>
      ) : (
        <Stack spacing={2}>
          <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
            {t('workInstructions.steps.title')}
          </Typography>
          <StepReadList steps={detail.steps} />
          <Typography variant="caption" color="text.disabled">
            {t('workInstructions.detail.readonlyViewer')}
          </Typography>
        </Stack>
      )}

      <Typography variant="caption" color="text.disabled" sx={{ display: 'block', mt: 2 }}>
        {t('workInstructions.detail.lastEdited', {
          when: new Date(detail.pack.updated_at).toLocaleString(i18n.language),
        })}
      </Typography>

      <ConfirmDeleteDialog
        open={confirmDelete}
        targetName={detail.pack.name}
        onConfirm={() => void remove()}
        onClose={() => setConfirmDelete(false)}
        deleting={busy}
      />
    </Box>
  );
}
