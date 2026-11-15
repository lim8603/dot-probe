import { useRef, useState } from 'react';
import {
  Box,
  Button,
  Chip,
  MenuItem,
  Stack,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { Add as AddIcon, AttachFile as AttachFileIcon, ArrowDownward as ArrowDownwardIcon, ArrowUpward as ArrowUpwardIcon, DeleteOutline as DeleteOutlineIcon, Edit as EditIcon } from '../../components/icons';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { useTranslation } from 'react-i18next';
import { STEP_CATEGORIES, categoryChipColor, stepCategoryOf, type InstructionEditStep } from './workInstructionMeta';
import { fs } from '../../theme/tokens';

interface Props {
  steps: InstructionEditStep[];
  onChange: (steps: InstructionEditStep[]) => void;
}

/**
 * Step sequence editor for a work instruction, used while the card is in edit mode.
 *
 * Each step's body is a natural-language instruction (multi-line); `step_type` is an optional
 * descriptive category. Order is the sequence, so reordering changes the content hash.
 *
 * The mockup reorders with drag handles; up/down buttons are used instead, which need no extra
 * dependency and stay accessible and e2e-testable.
 *
 * Steps render collapsed to one line (number, category, body summary) and only the one whose pencil
 * was clicked expands; expanding all would fill the screen with three or four steps. A newly added
 * step starts expanded.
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
      <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1 }}>
        <Typography variant="subtitle2">{t('workInstructions.steps.title')}</Typography>
        <Chip
          label={steps.length}
          color="primary"
          variant="outlined"
          sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }}
        />
        <Box sx={{ flex: 1 }} />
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
                {/* Collapsed row: number, category, body summary, edit, move, delete. */}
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
                      label={t(`workInstructions.steps.categories.${stepCategoryOf(step.step_type)}`, step.step_type)}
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

                    {/* Attachments are designed but have no server contract yet (rule 30). */}
                    <Stack direction="row" spacing={1} alignItems="center">
                      {/* Attachments are not built yet: the chip stays disabled and says so on hover. */}
                      <Tooltip title={t('workInstructions.steps.attachHint')}>
                        <span>
                          <Chip
                            variant="outlined"
                            icon={<AttachFileIcon />}
                            label={t('workInstructions.steps.attach')}
                            disabled
                          />
                        </span>
                      </Tooltip>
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
