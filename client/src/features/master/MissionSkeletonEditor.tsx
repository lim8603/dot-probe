import { useRef } from 'react';
import {
  Box,
  Button,
  Chip,
  IconButton,
  MenuItem,
  Stack,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { Add as AddIcon, ArrowDownward as ArrowDownwardIcon, ArrowUpward as ArrowUpwardIcon, DeleteOutline as DeleteOutlineIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import {
  type SkeletonStep,
  type StepKind,
  isStepValid,
  targetHasEmptyPlaceholder,
} from './jobTemplateMeta';

export interface PackOption {
  id: string;
  name: string;
}

interface Props {
  steps: SkeletonStep[];
  onChange: (steps: SkeletonStep[]) => void;
  /** 선택 가능한 Approved 작업지시서 — PackRef 스텝의 셀렉트 옵션. */
  approvedPacks: PackOption[];
}

/**
 * 임무 골격 스텝 편집기 — tracer 순차 리스트 (TASK-137 후속 잔여, ADR-021).
 *
 * 각 스텝은 kind(Primitive|PackRef) 선택 + 활성 필드(action 텍스트 / 작업지시서
 * 셀렉트). 재정렬은 #095 `InstructionStepEditor` 와 동일하게 위/아래 이동 버튼
 * (의존성 없이 접근 가능·E2E 가능). 시각적 DAG(분기·동기·보상)는 TASK-146 이월.
 */
export default function MissionSkeletonEditor({ steps, onChange, approvedPacks }: Props) {
  const { t } = useTranslation('solution');
  const nextKey = useRef(0);

  const addStep = () => {
    nextKey.current += 1;
    onChange([
      ...steps,
      { key: `new-${nextKey.current}`, kind: 'Primitive', action: '', pack_id: '', target: '', raw: {} },
    ]);
  };

  const patchStep = (index: number, patch: Partial<SkeletonStep>) => {
    onChange(steps.map((s, i) => (i === index ? { ...s, ...patch } : s)));
  };

  const removeStep = (index: number) => {
    onChange(steps.filter((_, i) => i !== index));
  };

  const move = (index: number, delta: number) => {
    const target = index + delta;
    if (target < 0 || target >= steps.length) return;
    const next = [...steps];
    [next[index], next[target]] = [next[target], next[index]];
    onChange(next);
  };

  return (
    <Box>
      <Stack direction="row" alignItems="center" justifyContent="space-between" sx={{ mb: 1 }}>
        <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
          {t('jobTemplates.steps.title')}
        </Typography>
        <Button size="small" variant="outlined" startIcon={<AddIcon />} onClick={addStep}>
          {t('jobTemplates.steps.add')}
        </Button>
      </Stack>

      {steps.length === 0 ? (
        <Box
          sx={{
            border: '1px dashed',
            borderColor: 'divider',
            borderRadius: 1,
            p: 4,
            textAlign: 'center',
            color: 'text.disabled',
          }}
        >
          <Typography variant="body2">{t('jobTemplates.steps.empty')}</Typography>
        </Box>
      ) : (
        <Stack spacing={1.5}>
          {steps.map((step, index) => {
            const invalid = !isStepValid(step);
            const targetInvalid = targetHasEmptyPlaceholder(step.target);
            return (
              <Box
                key={step.key}
                sx={{
                  border: '1px solid',
                  borderColor: invalid ? 'error.main' : 'divider',
                  borderRadius: 1,
                  p: 1.5,
                }}
              >
                <Stack direction="row" spacing={1} alignItems="center">
                  <Chip size="small" label={index + 1} sx={{ fontWeight: 700 }} />
                  <TextField
                    select
                    size="small"
                    label={t('jobTemplates.steps.kind')}
                    value={step.kind}
                    onChange={(e) => patchStep(index, { kind: e.target.value as StepKind })}
                    sx={{ minWidth: 150 }}
                  >
                    <MenuItem value="Primitive">{t('jobTemplates.steps.kinds.Primitive')}</MenuItem>
                    <MenuItem value="PackRef">{t('jobTemplates.steps.kinds.PackRef')}</MenuItem>
                  </TextField>

                  {step.kind === 'Primitive' ? (
                    <TextField
                      size="small"
                      label={t('jobTemplates.steps.action')}
                      placeholder={t('jobTemplates.steps.actionPlaceholder')}
                      value={step.action}
                      onChange={(e) => patchStep(index, { action: e.target.value })}
                      error={invalid && !targetInvalid}
                      sx={{ flex: 1 }}
                    />
                  ) : (
                    <TextField
                      select
                      size="small"
                      label={t('jobTemplates.steps.pack')}
                      value={step.pack_id}
                      onChange={(e) => patchStep(index, { pack_id: e.target.value })}
                      error={invalid && !targetInvalid}
                      helperText={
                        approvedPacks.length === 0 ? t('jobTemplates.steps.noPacks') : undefined
                      }
                      sx={{ flex: 1 }}
                    >
                      {approvedPacks.map((p) => (
                        <MenuItem key={p.id} value={p.id}>
                          {p.name}
                        </MenuItem>
                      ))}
                    </TextField>
                  )}

                  <Tooltip title={t('jobTemplates.steps.moveUp')}>
                    <span>
                      <IconButton
                        size="small"
                        disabled={index === 0}
                        onClick={() => move(index, -1)}
                      >
                        <ArrowUpwardIcon fontSize="inherit" />
                      </IconButton>
                    </span>
                  </Tooltip>
                  <Tooltip title={t('jobTemplates.steps.moveDown')}>
                    <span>
                      <IconButton
                        size="small"
                        disabled={index === steps.length - 1}
                        onClick={() => move(index, 1)}
                      >
                        <ArrowDownwardIcon fontSize="inherit" />
                      </IconButton>
                    </span>
                  </Tooltip>
                  <Tooltip title={t('jobTemplates.steps.delete')}>
                    <IconButton size="small" color="error" onClick={() => removeStep(index)}>
                      <DeleteOutlineIcon fontSize="inherit" />
                    </IconButton>
                  </Tooltip>
                </Stack>

                {/* 노드 — 리터럴 id 이거나 `{자리}`(오더가 채운다). 빈 자리 `{}` 는 막는다. */}
                <TextField
                  fullWidth
                  size="small"
                  label={t('jobTemplates.steps.target')}
                  placeholder={t('jobTemplates.steps.targetPlaceholder')}
                  value={step.target}
                  onChange={(e) => patchStep(index, { target: e.target.value })}
                  error={targetInvalid}
                  helperText={
                    targetInvalid
                      ? t('jobTemplates.steps.targetEmptySlot')
                      : t('jobTemplates.steps.targetHint')
                  }
                  slotProps={{ htmlInput: { 'data-step-target': index } }}
                  sx={{ mt: 1 }}
                />
              </Box>
            );
          })}
        </Stack>
      )}

      <Typography variant="caption" color="text.disabled" sx={{ display: 'block', mt: 1.5 }}>
        {t('jobTemplates.steps.countCaption', { count: steps.length })}
      </Typography>
    </Box>
  );
}
