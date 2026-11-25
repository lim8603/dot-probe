import { useState } from 'react';
import { TextField, ToggleButton, ToggleButtonGroup, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { CardRow } from '../../components/master/CardRow';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';
import { unitAdornment } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import type { LayoutTransform } from './nodeMoves';

type Pivot = 'centre' | 'origin';

/**
 * Shifts and turns the picked nodes, or with none picked the whole layout, by numbers: the edit
 * made on site when the drawn layout sits off the floor as built. The background stays where it is.
 *
 * Fields are plain text while typing and read as numbers on applying, so Enter applies what was
 * typed. Empty counts as zero. The pivot is asked only when there is a turn.
 */
export default function TransformDialog({
  pickedCount,
  wholeCounts,
  centre,
  onApply,
  onClose,
}: {
  /** Nodes picked; 0 = the whole layout moves. */
  pickedCount: number;
  /** What the whole layout holds, said when nothing is picked. */
  wholeCounts: { nodes: number; equipments: number; zones: number };
  /** The middle of what moves, site metres. */
  centre: { x: number; y: number };
  onApply: (transform: LayoutTransform) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  const [dx, setDx] = useState('');
  const [dy, setDy] = useState('');
  const [angle, setAngle] = useState('');
  const [pivot, setPivot] = useState<Pivot>('centre');

  const read = (text: string) => (text.trim() === '' ? 0 : Number(text));
  const values = { dx: read(dx), dy: read(dy), deg: read(angle) };
  const invalid = !Object.values(values).every(Number.isFinite);
  const still = !invalid && values.dx === 0 && values.dy === 0 && values.deg === 0;
  const why = invalid ? t('layoutEditor.transform.notNumber') : still ? t('layoutEditor.transform.nothing') : null;
  const at = (p: { x: number; y: number }) => `(${p.x.toFixed(2)}, ${p.y.toFixed(2)})`;

  const field = (label: string, value: string, set: (next: string) => void, unit: string, testId: string) => (
    <CardRow label={label}>
      <TextField
        fullWidth
        value={value}
        placeholder="0"
        onChange={(event) => set(event.target.value)}
        slotProps={{
          htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'decimal', 'aria-label': label, 'data-testid': testId },
          input: { endAdornment: unitAdornment(unit) },
        }}
      />
    </CardRow>
  );

  return (
    <FormDialogFrame
      open
      narrow
      title={t('layoutEditor.transform.title')}
      subtitle={
        pickedCount > 0
          ? t('layoutEditor.transform.scopePicked', { n: pickedCount })
          : t('layoutEditor.transform.scopeAll', wholeCounts)
      }
      onSubmit={(event) => {
        event.preventDefault();
        if (why) return;
        onApply({
          dx: values.dx,
          dy: values.dy,
          angleRad: (values.deg * Math.PI) / 180,
          pivot: pivot === 'centre' ? centre : { x: 0, y: 0 },
        });
        onClose();
      }}
      onClose={onClose}
      submitLabel={t('layoutEditor.transform.apply')}
      submitDisabled={why !== null}
      submitWhy={why ?? undefined}
    >
      {field(t('layoutEditor.transform.dx'), dx, setDx, 'm', 'transform-dx')}
      {field(t('layoutEditor.transform.dy'), dy, setDy, 'm', 'transform-dy')}
      {field(t('layoutEditor.transform.angle'), angle, setAngle, '°', 'transform-angle')}
      {values.deg !== 0 && Number.isFinite(values.deg) && (
        <CardRow label={t('layoutEditor.transform.pivot')}>
          <ToggleButtonGroup
            exclusive
            size="small"
            value={pivot}
            onChange={(_, next: Pivot | null) => next && setPivot(next)}
            aria-label={t('layoutEditor.transform.pivot')}
          >
            <ToggleButton value="centre" data-testid="transform-pivot-centre" sx={{ fontSize: fs.label }}>
              {t('layoutEditor.transform.pivotCentre', { at: at(centre) })}
            </ToggleButton>
            <ToggleButton value="origin" data-testid="transform-pivot-origin" sx={{ fontSize: fs.label }}>
              {t('layoutEditor.transform.pivotOrigin')}
            </ToggleButton>
          </ToggleButtonGroup>
        </CardRow>
      )}
      <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('layoutEditor.transform.background')}</Typography>
    </FormDialogFrame>
  );
}
