import { MenuItem, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { CardRow } from './CardRow';
import { COMBO_CHEVRON_LEFT_SX } from './fieldStyles';
import WholeMmField from './WholeMmField';
import { PORT_DIRECTIONS, type PortDirection, type ContactOffset, directionOf } from './equipmentPortList';

/**
 * Direction and offset inputs for a port (equipment type cell or instance port).
 * Both describe what a port is, so they are edited in master data; the layout editor shows
 * them read-only.
 */
export function PortDirectionField({
  value,
  onChange,
  disabled,
  width = 118,
  helperText,
  fullWidth = false,
  bare = false,
}: {
  value: PortDirection | null | undefined;
  onChange: (next: PortDirection | null) => void;
  disabled?: boolean;
  width?: number;
  /** Helper line under the field; only the layout editor's physical port uses it. */
  helperText?: string;
  /** Fill the width in stacked property panels. */
  fullWidth?: boolean;
  /** Inside a card row: the row holds the label; value right-aligned with the arrow on the left. */
  bare?: boolean;
}) {
  const { t } = useTranslation('solution');
  return (
    <TextField
      select
      label={bare ? undefined : t('port.direction')}
      value={directionOf(value)}
      disabled={disabled}
      // `Both` is the canonical default and is sent as empty.
      onChange={(event) => onChange(event.target.value === 'Both' ? null : (event.target.value as PortDirection))}
      helperText={helperText}
      slotProps={{
        htmlInput: { 'data-testid': 'port-direction' },
        // Without a visible label the select element carries the accessible name.
        select: bare ? { SelectDisplayProps: { 'aria-label': t('port.direction') } } : undefined,
      }}
      sx={{ ...(fullWidth ? {} : { width, flex: 'none' }), ...(bare ? COMBO_CHEVRON_LEFT_SX : {}) }}
    >
      {PORT_DIRECTIONS.map((dir) => (
        <MenuItem key={dir} value={dir}>
          {t(`port.directionOption.${dir}`)}
        </MenuItem>
      ))}
    </TextField>
  );
}

const AXES = ['x', 'y', 'z'] as const;

/**
 * Position from the contact node (ADR-094), one mm field per axis. An offset exists only when all
 * three axes are filled; any empty axis stores no offset (`0, 0, 0` is a real measurement at the
 * contact node). Typing the first axis fills the others with 0.
 */
export function PortOffsetField({
  value,
  onChange,
  disabled,
  mixed = false,
  layout = 'row',
  labelWidth = 84,
}: {
  value: ContactOffset | null | undefined;
  onChange: (next: ContactOffset | null) => void;
  disabled?: boolean;
  /**
   * Whether picked cells disagree on offset. The fields stay editable, since one value may
   * overwrite all, but show a "multiple values" placeholder instead of a misleading value.
   */
  mixed?: boolean;
  /**
   * `row` = three fields on one line (port table, equipment properties); `stacked` = one card
   * row per axis (layout editor). Same values and validation, different layout.
   */
  layout?: 'row' | 'stacked';
  labelWidth?: number;
}) {
  const { t } = useTranslation('solution');
  const current = value ?? null;

  // Clearing one axis returns to "never measured"; partial coordinates are never kept.
  const patch = (axis: (typeof AXES)[number], next: number | null) =>
    onChange(next === null ? null : { ...(current ?? { x: 0, y: 0, z: 0 }), [axis]: next });
  const fieldOf = (axis: (typeof AXES)[number]) => ({
    name: `${t('port.offset')} ${t(`port.offsetAxis.${axis}`)}`,
    value: mixed || !current ? null : current[axis],
    placeholder: mixed ? t('cellArray.multipleValues') : undefined,
    disabled,
    onChange: (next: number | null) => patch(axis, next),
    testId: `port-offset-${axis}`,
  });

  if (layout === 'stacked') {
    return (
      <Stack data-testid="port-offset">
        {AXES.map((axis) => (
          <CardRow key={axis} label={fieldOf(axis).name} labelWidth={labelWidth}>
            <WholeMmField {...fieldOf(axis)} fullWidth alignRight />
          </CardRow>
        ))}
      </Stack>
    );
  }

  return (
    <Stack direction="row" spacing={0.75} alignItems="center" data-testid="port-offset">
      <Typography variant="caption" color="text.secondary" sx={{ flex: 'none' }}>
        {t('port.offset')}
      </Typography>
      {/* The visible label is the axis letter; the accessible name carries it in full. */}
      {AXES.map((axis) => (
        <WholeMmField key={axis} {...fieldOf(axis)} label={t(`port.offsetAxis.${axis}`)} sx={{ width: 104, flex: 'none' }} />
      ))}
    </Stack>
  );
}
