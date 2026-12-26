import { Box, Button, MenuItem, Stack, TextField, Typography } from '@mui/material';
import { useRef } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Add as AddIcon,
  ArrowDownward as DownIcon,
  ArrowUpward as UpIcon,
  DeleteOutline as DeleteIcon,
} from '../../components/icons';
import CountChip from '../../components/CountChip';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import HintLabel from '../../components/master/HintLabel';
import PickField from '../../components/master/PickField';
import { fs } from '../../theme/tokens';
import { stepListEdits } from '../master/stepListEdits';
import { STEP_KINDS, dropsBeforePicking, type ReservationStep, type StepKind } from './reservationSteps';

/**
 * The dictated sequence of a reservation, one line per step. The list scrolls inside its own frame,
 * so a long sequence does not make the dialog around it scroll.
 */
export default function ReservationStepsField({
  steps,
  onChange,
  places,
}: {
  steps: ReservationStep[];
  onChange: (next: ReservationStep[]) => void;
  /** Ids the solution's map offers; any other id can be typed. */
  places: readonly string[];
}) {
  const { t } = useTranslation('simulation');
  const { t: tc } = useTranslation('common');
  const nextKey = useRef(0);
  const { patch, remove, move } = stepListEdits(steps, onChange);
  const options = places.map((id) => ({ id, label: id }));

  const add = () => {
    nextKey.current += 1;
    onChange([...steps, { key: `new-${nextKey.current}`, kind: 'move', target: '', raw: {} }]);
  };

  return (
    <Stack data-testid="reservation-steps" sx={{ gap: 1, minWidth: 0 }}>
      <Stack direction="row" alignItems="center" sx={{ gap: 1 }}>
        <Typography variant="subtitle2" component="h3">
          <HintLabel label={t('steps.title')} hint={t('steps.hint')} />
        </Typography>
        <CountChip count={steps.length} />
        <Button variant="outlined" color="inherit" startIcon={<AddIcon />} onClick={add} sx={{ ml: 'auto' }}>
          {t('steps.add')}
        </Button>
      </Stack>
      <Stack sx={{ gap: 1, maxHeight: 320, overflowY: 'auto' }}>
        {steps.map((step, index) => {
          const n = index + 1;
          return (
            <Stack key={step.key} direction="row" alignItems="center" sx={{ gap: 0.75, flex: 'none' }}>
              <Box
                sx={{ width: 18, flex: 'none', textAlign: 'right', fontSize: fs.caption, color: 'text.secondary', fontVariantNumeric: 'tabular-nums' }}
              >
                {n}
              </Box>
              <TextField
                select
                value={step.kind}
                onChange={(e) => patch(index, { kind: e.target.value as StepKind })}
                sx={{ width: 116, flex: 'none' }}
                slotProps={{ select: { SelectDisplayProps: { 'aria-label': t('steps.kindOf', { n }) } } }}
              >
                {STEP_KINDS.map((kind) => (
                  <MenuItem key={kind} value={kind}>
                    {t(`steps.kind.${kind}`)}
                  </MenuItem>
                ))}
              </TextField>
              <PickField
                freeSolo
                value={step.target}
                onChange={(target) => patch(index, { target })}
                options={options}
                name={t('steps.targetOf', { n })}
                placeholder={tc('crud.choose')}
              />
              <Stack direction="row" sx={{ flex: 'none', gap: 0.5 }}>
                <RowIconButton title={t('steps.up', { n })} disabled={index === 0} onClick={() => move(index, -1)}>
                  <UpIcon />
                </RowIconButton>
                <RowIconButton
                  title={t('steps.down', { n })}
                  disabled={index === steps.length - 1}
                  onClick={() => move(index, 1)}
                >
                  <DownIcon />
                </RowIconButton>
                <RowIconButton title={t('steps.delete', { n })} color="error" onClick={() => remove(index)}>
                  <DeleteIcon />
                </RowIconButton>
              </Stack>
            </Stack>
          );
        })}
      </Stack>
      {steps.length === 0 && (
        <Typography sx={{ fontSize: fs.caption, color: 'error.main' }}>{t('steps.empty')}</Typography>
      )}
      {dropsBeforePicking(steps) && (
        <Typography sx={{ fontSize: fs.caption, color: 'probe.warningText' }}>{t('steps.dropFirst')}</Typography>
      )}
    </Stack>
  );
}
