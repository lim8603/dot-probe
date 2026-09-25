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
import { Add as AddIcon, ArrowDownward as ArrowDownwardIcon, ArrowUpward as ArrowUpwardIcon, DeleteOutline as DeleteOutlineIcon } from '../../components/icons';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';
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
  /** Selectable work instructions (head ids), the options for PackRef steps. */
  packs: PackOption[];
  /** A save was attempted, so errors show on untouched steps too. */
  showErrors?: boolean;
}

/**
 * Mission skeleton step editor: a sequential list (ADR-021).
 *
 * Each step picks a kind (Primitive or PackRef) and edits the matching field (action text or work
 * instruction select). Reordering uses up/down buttons like `InstructionStepEditor`, which need no
 * extra dependency and stay accessible and e2e-testable. A visual DAG (branches, syncs,
 * compensation) is not supported yet.
 */
export default function MissionSkeletonEditor({ steps, onChange, packs, showErrors = false }: Props) {
  const { t } = useTranslation('solution');
  const nextKey = useRef(0);
  // Errors show on steps the user has touched (focus left), so a just-added empty step is not red before input.
  const [touched, setTouched] = useState<ReadonlySet<string>>(new Set());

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
      <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1 }}>
        <Typography variant="subtitle2">{t('jobTemplates.steps.title')}</Typography>
        <Chip
          label={steps.length}
          color="primary"
          variant="outlined"
          sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }}
        />
        <Box sx={{ flex: 1 }} />
        <Button variant="outlined" color="inherit" startIcon={<AddIcon />} onClick={addStep}>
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
            color: 'probe.textFaint',
          }}
        >
          <Typography variant="body2">{t('jobTemplates.steps.empty')}</Typography>
        </Box>
      ) : (
        <Stack spacing={1.5}>
          {steps.map((step, index) => {
            const shown = showErrors || touched.has(step.key);
            const invalid = shown && !isStepValid(step);
            const targetInvalid = shown && targetHasEmptyPlaceholder(step.target);
            return (
              <Box
                key={step.key}
                onBlur={(e) => {
                  if (!e.currentTarget.contains(e.relatedTarget as Node | null) && !touched.has(step.key)) {
                    setTouched(new Set(touched).add(step.key));
                  }
                }}
                sx={{
                  border: '1px solid',
                  borderColor: invalid ? 'error.main' : 'divider',
                  borderRadius: 1,
                  p: 1.5,
                }}
              >
                <Stack direction="row" spacing={1} alignItems="center">
                  <Chip label={index + 1} sx={{ fontWeight: 700 }} />
                  <TextField
                    select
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
                      label={t('jobTemplates.steps.action')}
                      value={step.action}
                      onChange={(e) => patchStep(index, { action: e.target.value })}
                      error={invalid && !targetInvalid}
                      sx={{ flex: 1 }}
                    />
                  ) : (
                    <TextField
                      select
                      label={t('jobTemplates.steps.pack')}
                      value={step.pack_id}
                      onChange={(e) => patchStep(index, { pack_id: e.target.value })}
                      error={invalid && !targetInvalid}
                      helperText={
                        packs.length === 0 ? t('jobTemplates.steps.noPacks') : undefined
                      }
                      sx={{ flex: 1 }}
                    >
                      {packs.map((p) => (
                        <MenuItem key={p.id} value={p.id}>
                          {p.name}
                        </MenuItem>
                      ))}
                    </TextField>
                  )}

                  <RowIconButton title={t('jobTemplates.steps.moveUp')} disabled={index === 0} onClick={() => move(index, -1)}>
                    <ArrowUpwardIcon />
                  </RowIconButton>
                  <RowIconButton
                    title={t('jobTemplates.steps.moveDown')}
                    disabled={index === steps.length - 1}
                    onClick={() => move(index, 1)}
                  >
                    <ArrowDownwardIcon />
                  </RowIconButton>
                  <RowIconButton title={t('jobTemplates.steps.delete')} color="error" onClick={() => removeStep(index)}>
                    <DeleteOutlineIcon />
                  </RowIconButton>
                </Stack>

                {/* Node: a node name or a `{placeholder}` the order fills in. An empty placeholder `{}` is rejected. */}
                <TextField
                  fullWidth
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

      <Typography variant="caption" color="probe.textFaint" sx={{ display: 'block', mt: 1.5 }}>
        {t('jobTemplates.steps.countCaption', { count: steps.length })}
      </Typography>
    </Box>
  );
}
