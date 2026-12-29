import { useState } from 'react';
import { Box, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import AdvancedToggle from '../CrudTable/AdvancedToggle';
import { type BodyOffset, type Cell, type CellPortValues, facesRefused, slotFacesText } from './cellArray';
import { RIGHT_INPUT } from './fieldStyles';
import HintLabel from './HintLabel';
import RobotFaceDial from './RobotFaceDial';
import { FACES_MAX, facesMrad } from './robotFaces';
import { useFaceWords } from './useFaceWords';
import WholeMmField from './WholeMmField';
import { unitAdornment } from './withUnit';

const AXES = ['x_mm', 'y_mm', 'z_mm'] as const satisfies readonly (keyof BodyOffset)[];

/**
 * Where a robot load slot sits on the body and the sides its payload passes through. See ADR-115.
 *
 * Both are seldom given, so an empty one says what it is read as instead of looking unset, and a
 * read-only slot shows only what it was given.
 */
export default function SlotPlaceFields({
  slot,
  many = false,
  facesMixed = false,
  readOnly = false,
  onChange,
}: {
  slot: Cell;
  /** Several slots are picked: no two sit in one place, so only their faces are edited together. */
  many?: boolean;
  /** The picked slots disagree on their faces. */
  facesMixed?: boolean;
  readOnly?: boolean;
  onChange?: (patch: Partial<CellPortValues>) => void;
}) {
  const { t } = useTranslation('solution');
  const faceWords = useFaceWords();
  const offset = slot.body_offset ?? null;
  const faces = facesMixed ? '' : slotFacesText(slot);
  const typeFaces = (text: string) => {
    const transfer_mrad = facesMrad(text);
    onChange?.({ faces_typed: text, ...(transfer_mrad ? { transfer_mrad } : {}) });
  };
  const placeOf = (axis: (typeof AXES)[number], next: number | null) =>
    onChange?.({ body_offset: next === null ? null : { ...(offset ?? { x_mm: 0, y_mm: 0, z_mm: 0 }), [axis]: next } });

  if (readOnly) {
    const given = [
      ...(offset && !many ? [{ name: t('cellArray.place'), value: t('cellArray.placeValue', { ...offset }) }] : []),
      ...(faces || facesMixed
        ? [{ name: t('cellArray.faces'), value: facesMixed ? t('cellArray.multipleValues') : faceWords(faces) }]
        : []),
    ];
    return given.map(({ name, value }) => (
      <Stack key={name} direction="row" spacing={1} alignItems="baseline" data-testid="slot-place-given">
        <Typography variant="caption" color="text.secondary">
          {name}
        </Typography>
        <Typography variant="body2" sx={{ fontVariantNumeric: 'tabular-nums' }}>
          {value}
        </Typography>
      </Stack>
    ));
  }

  const refused = !facesMixed && facesRefused(slot);
  return (
    <Stack spacing={1.5} data-testid="slot-place">
      {!many && (
        <Stack spacing={0.5}>
          <Stack direction="row" spacing={1} alignItems="baseline">
            <Typography component="span" variant="caption" color="text.secondary">
              <HintLabel label={t('cellArray.place')} hint={t('cellArray.placeHint')} />
            </Typography>
            {!offset && (
              <Typography variant="caption" color="probe.textFaint">
                {t('cellArray.placeCenter')}
              </Typography>
            )}
          </Stack>
          <Stack direction="row" spacing={0.75} flexWrap="wrap" useFlexGap>
            {AXES.map((axis) => (
              <WholeMmField
                key={axis}
                label={t(`cellArray.placeAxis.${axis}`)}
                name={`${t('cellArray.place')} ${t(`cellArray.placeAxis.${axis}`)}`}
                value={offset?.[axis] ?? null}
                onChange={(next) => placeOf(axis, next)}
                alignRight
                testId={`slot-place-${axis}`}
                sx={{ width: 104, flex: 'none' }}
              />
            ))}
          </Stack>
        </Stack>
      )}
      <Box sx={{ maxWidth: 300 }}>
        <TextField
          fullWidth
          label={<HintLabel label={t('cellArray.faces')} hint={t('cellArray.facesHint')} />}
          value={faces}
          placeholder={t(facesMixed ? 'cellArray.multipleValues' : 'cellArray.facesAll')}
          onChange={(event) => typeFaces(event.target.value)}
          error={refused}
          helperText={refused ? t('cellArray.facesInvalid', { max: FACES_MAX }) : undefined}
          slotProps={{
            inputLabel: { shrink: true },
            htmlInput: {
              ...RIGHT_INPUT.htmlInput,
              inputMode: 'decimal',
              'aria-label': t('cellArray.faces'),
              'data-testid': 'slot-faces',
            },
            input: { endAdornment: unitAdornment(t('robotSettings.unit.degrees')) },
          }}
        />
        <RobotFaceDial label={t('cellArray.faces')} value={faces} onChange={typeFaces} />
      </Box>
    </Stack>
  );
}

/**
 * The place and faces of a model's only slot, folded: with one slot they are nearly always left
 * empty. Open from the start when something is given, and kept open while the faces are refused.
 */
export function SlotPlaceFold({
  slot,
  onChange,
}: {
  slot: Cell;
  onChange: (patch: Partial<CellPortValues>) => void;
}) {
  const { t } = useTranslation('solution');
  const [chosen, setChosen] = useState<boolean | null>(null);
  const given = !!slot.body_offset || slotFacesText(slot) !== '';
  const [givenAtFirst] = useState(given);
  const open = facesRefused(slot) || (chosen ?? givenAtFirst);
  return (
    <Box>
      <AdvancedToggle open={open} label={t('cellArray.placeFold')} onToggle={() => setChosen(!open)} />
      {open && (
        <Box sx={{ mt: 1 }}>
          <SlotPlaceFields slot={slot} onChange={onChange} />
        </Box>
      )}
    </Box>
  );
}
