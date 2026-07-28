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
import AddIcon from '@mui/icons-material/Add';
import ArrowUpwardIcon from '@mui/icons-material/ArrowUpward';
import ArrowDownwardIcon from '@mui/icons-material/ArrowDownward';
import DeleteOutlineIcon from '@mui/icons-material/DeleteOutline';
import AttachFileIcon from '@mui/icons-material/AttachFile';
import { useTranslation } from 'react-i18next';
import { STEP_CATEGORIES, type InstructionEditStep } from './workInstructionMeta';

interface Props {
  steps: InstructionEditStep[];
  onChange: (steps: InstructionEditStep[]) => void;
}

/**
 * 리치 스텝 시퀀스 편집기 — Draft 전용 (W1 시안 `InstructionStepEditor` v2,
 * TASK-137 / brief §3 v2).
 *
 * 각 스텝의 본체 = 자연어 지시 본문(멀티라인). `step_type` 은 선택적 서술
 * 카테고리(§F). 순서 = sequence 라 재정렬(위/아래 이동)이 곧 해시를 바꾼다.
 * 첨부(사진/도면)는 이월(스코프 A 블롭) — placeholder 힌트만.
 *
 * 시안은 drag 핸들로 재정렬을 표현하나, 의존성 없이 접근 가능·E2E 가능한
 * 위/아래 이동 버튼으로 구현한다(순서 재배정이 곧 목적).
 */
export default function InstructionStepEditor({ steps, onChange }: Props) {
  const { t } = useTranslation('solution');
  const nextKey = useRef(0);

  const addStep = () => {
    nextKey.current += 1;
    onChange([...steps, { key: `new-${nextKey.current}`, step_type: '', body: '' }]);
  };

  const patchStep = (index: number, patch: Partial<InstructionEditStep>) => {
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
          {t('workInstructions.steps.title')}
        </Typography>
        <Button size="small" variant="outlined" startIcon={<AddIcon />} onClick={addStep}>
          {t('workInstructions.steps.add')}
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
          <Typography variant="body2">{t('workInstructions.steps.empty')}</Typography>
        </Box>
      ) : (
        <Stack spacing={1.5}>
          {steps.map((step, index) => (
            <Box
              key={step.key}
              sx={{
                border: '1px solid',
                borderColor: 'divider',
                borderRadius: 1,
                p: 1.5,
              }}
            >
              <Stack direction="row" spacing={1} alignItems="center" sx={{ mb: 1 }}>
                <Chip size="small" label={index + 1} sx={{ fontWeight: 700 }} />
                <TextField
                  select
                  size="small"
                  label={t('workInstructions.steps.category')}
                  value={step.step_type}
                  onChange={(e) => patchStep(index, { step_type: e.target.value })}
                  sx={{ minWidth: 160 }}
                >
                  <MenuItem value="">
                    <em>{t('workInstructions.steps.categoryNone')}</em>
                  </MenuItem>
                  {STEP_CATEGORIES.map((c) => (
                    <MenuItem key={c} value={c}>
                      {t(`workInstructions.steps.categories.${c}`)}
                    </MenuItem>
                  ))}
                </TextField>
                <Box sx={{ flex: 1 }} />
                <Tooltip title={t('workInstructions.steps.moveUp')}>
                  <span>
                    <IconButton size="small" disabled={index === 0} onClick={() => move(index, -1)}>
                      <ArrowUpwardIcon fontSize="inherit" />
                    </IconButton>
                  </span>
                </Tooltip>
                <Tooltip title={t('workInstructions.steps.moveDown')}>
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
                <Tooltip title={t('workInstructions.steps.delete')}>
                  <IconButton size="small" color="error" onClick={() => removeStep(index)}>
                    <DeleteOutlineIcon fontSize="inherit" />
                  </IconButton>
                </Tooltip>
              </Stack>

              <TextField
                fullWidth
                multiline
                minRows={2}
                required
                label={t('workInstructions.steps.body')}
                placeholder={t('workInstructions.steps.bodyPlaceholder')}
                value={step.body}
                onChange={(e) => patchStep(index, { body: e.target.value })}
                helperText={t('workInstructions.steps.charCount', { count: step.body.length })}
              />

              <Stack direction="row" spacing={1} alignItems="center" sx={{ mt: 1 }}>
                <Chip
                  size="small"
                  variant="outlined"
                  icon={<AttachFileIcon />}
                  label={t('workInstructions.steps.attach')}
                  disabled
                />
                <Typography variant="caption" color="text.disabled">
                  {t('workInstructions.steps.attachHint')}
                </Typography>
              </Stack>
            </Box>
          ))}
        </Stack>
      )}

      <Typography variant="caption" color="text.disabled" sx={{ display: 'block', mt: 1.5 }}>
        {t('workInstructions.steps.countCaption', { count: steps.length })}
      </Typography>
    </Box>
  );
}
