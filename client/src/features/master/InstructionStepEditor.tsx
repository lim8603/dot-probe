import { useRef, useState } from 'react';
import {
  Box,
  Button,
  Chip,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { Add as AddIcon, ArrowDownward as ArrowDownwardIcon, ArrowUpward as ArrowUpwardIcon, AttachFile as AttachFileIcon, DeleteOutline as DeleteOutlineIcon, Edit as EditIcon } from '../../components/icons';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { useTranslation } from 'react-i18next';
import { STEP_CATEGORIES, categoryChipColor, type InstructionEditStep } from './workInstructionMeta';
import { fs } from '../../theme/tokens';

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
 *
 * 스텝은 **접힌 한 줄**(번호 · 카테고리 · 본문 요약)로 서고, 연필을 누른 한 장만 펼쳐진다(시안) —
 * 모두 펼치면 스텝 서넛에 화면이 찬다. 새로 추가한 스텝은 펼친 채로 선다.
 */
export default function InstructionStepEditor({ steps, onChange }: Props) {
  const { t } = useTranslation('solution');
  const nextKey = useRef(0);
  const [openKey, setOpenKey] = useState<string | null>(null);

  const addStep = () => {
    nextKey.current += 1;
    const key = `new-${nextKey.current}`;
    onChange([...steps, { key, step_type: '', body: '' }]);
    setOpenKey(key);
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
        <Button variant="outlined" color="inherit" startIcon={<AddIcon />} onClick={addStep}>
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
            color: 'probe.textFaint',
          }}
        >
          <Typography variant="body2">{t('workInstructions.steps.empty')}</Typography>
        </Box>
      ) : (
        <Stack spacing={1}>
          {steps.map((step, index) => {
            const open = openKey === step.key;
            return (
              <Box
                key={step.key}
                sx={{ border: 1, borderColor: open ? 'primary.main' : 'divider', borderRadius: 1.5, overflow: 'hidden' }}
              >
                {/* 접힌 한 줄 — 번호 · 카테고리 · 본문 요약 · 편집 · 이동 · 삭제. */}
                <Stack direction="row" spacing={1} alignItems="center" sx={{ px: 1.5, minHeight: 48 }}>
                  <Box
                    sx={{
                      flex: 'none',
                      width: 22,
                      height: 22,
                      borderRadius: '50%',
                      bgcolor: 'action.selected',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      fontSize: fs.tag,
                      fontWeight: 700,
                    }}
                  >
                    {index + 1}
                  </Box>
                  {step.step_type && (
                    <Chip
                      color={categoryChipColor(step.step_type)}
                      label={t(`workInstructions.steps.categories.${step.step_type}`, step.step_type)}
                      sx={{ flex: 'none', height: 20, fontSize: fs.tag }}
                    />
                  )}
                  <Typography
                    variant="body2"
                    noWrap
                    color={step.body.trim() ? 'text.primary' : 'warning.main'}
                    sx={{ flex: 1, minWidth: 0 }}
                  >
                    {step.body.trim() ? step.body : t('workInstructions.steps.bodyEmpty')}
                  </Typography>
                  <RowIconButton
                    title={open ? t('workInstructions.steps.collapse') : t('workInstructions.steps.edit')}
                    aria-expanded={open}
                    onClick={() => setOpenKey(open ? null : step.key)}
                  >
                    <EditIcon />
                  </RowIconButton>
                  <RowIconButton title={t('workInstructions.steps.moveUp')} disabled={index === 0} onClick={() => move(index, -1)}>
                    <ArrowUpwardIcon />
                  </RowIconButton>
                  <RowIconButton
                    title={t('workInstructions.steps.moveDown')}
                    disabled={index === steps.length - 1}
                    onClick={() => move(index, 1)}
                  >
                    <ArrowDownwardIcon />
                  </RowIconButton>
                  <RowIconButton title={t('workInstructions.steps.delete')} color="error" onClick={() => removeStep(index)}>
                    <DeleteOutlineIcon />
                  </RowIconButton>
                </Stack>

                {open && (
                  <Stack spacing={1.5} sx={{ px: 1.5, py: 1.5, borderTop: 1, borderColor: 'divider', bgcolor: 'probe.bgSubtle' }}>
                    <TextField
                      select
                      label={t('workInstructions.steps.category')}
                      value={step.step_type}
                      onChange={(e) => patchStep(index, { step_type: e.target.value })}
                      sx={{ width: 200 }}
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

                    <TextField
                      fullWidth
                      multiline
                      minRows={2}
                      required
                      autoFocus
                      label={t('workInstructions.steps.body')}
                      placeholder={t('workInstructions.steps.bodyPlaceholder')}
                      value={step.body}
                      onChange={(e) => patchStep(index, { body: e.target.value })}
                      helperText={t('workInstructions.steps.charCount', { count: step.body.length })}
                    />

                    <Stack direction="row" spacing={1} alignItems="center">
                      <Chip
                        variant="outlined"
                        icon={<AttachFileIcon />}
                        label={t('workInstructions.steps.attach')}
                        disabled
                      />
                      <Typography variant="caption" color="probe.textFaint">
                        {t('workInstructions.steps.attachHint')}
                      </Typography>
                    </Stack>
                  </Stack>
                )}
              </Box>
            );
          })}
        </Stack>
      )}

      <Typography variant="caption" color="probe.textFaint" sx={{ display: 'block', mt: 1.5 }}>
        {t('workInstructions.steps.countCaption', { count: steps.length })}
      </Typography>
    </Box>
  );
}
