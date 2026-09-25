import type { ReactElement, ReactNode } from 'react';
import { Controller, type Control, type FieldValues, type Path } from 'react-hook-form';
import { FormControlLabel, Grid, MenuItem, Stack, Switch, TextField, Tooltip } from '@mui/material';
import type { SpecFieldDef } from './schemaSpec';
import { CardRow } from '../master/CardRow';
import { COMBO_CHEVRON_LEFT_SX, RIGHT_INPUT } from '../master/fieldStyles';
import { unitAdornment } from '../master/withUnit';

export interface SchemaFieldsProps<T extends FieldValues> {
  /** Field definitions to render, in schema order. */
  fields: SpecFieldDef[];
  control: Control<T>;
  /** Object path of the field values inside the form values (for example `specs`). */
  namePrefix: string;
  /** Label: an i18n key lookup falling back to the schema `title`. */
  getLabel: (field: SpecFieldDef) => string;
  /** Field description (empty string if none), shown as a tooltip rather than a line under the field. */
  getHelp: (field: SpecFieldDef) => string;
  /** Labels for enum options. */
  getOptionLabel: (field: SpecFieldDef, option: string) => ReactNode;
  /**
   * `grid` = a form (dialog or edit card, numbers in two columns). `row` = property card rows
   * (label on the left, value on the right).
   */
  layout?: 'grid' | 'row';
  /**
   * Adds an empty enum option ("—") for fields that may stay empty (instance properties override
   * the type values).
   */
  emptyOption?: ReactNode;
}

/**
 * Field description tooltip; no wrapper without a description. Focus does not open it, so it
 * never hides the label while typing.
 */
function Help({ title, children }: { title: string; children: ReactElement }) {
  if (!title) return children;
  return (
    <Tooltip title={title} placement="top-start" enterDelay={400} describeChild disableFocusListener>
      {children}
    </Tooltip>
  );
}

/**
 * Dynamic form fields derived from a JSON Schema.
 *
 * Numbers are inputs with a unit adornment (two columns), enums are selects, booleans are switch
 * rows (label on the left, switch on the right). Schema parsing is
 * [`specFieldsOf`](./schemaSpec.ts) and value conversion `seedSpecValues` / `specsToProperties`;
 * this component only renders. A current enum value outside the options is appended to them, so
 * the stored value survives as-is.
 */
export default function SchemaFields<T extends FieldValues>({
  fields,
  control,
  namePrefix,
  getLabel,
  getHelp,
  getOptionLabel,
  layout = 'grid',
  emptyOption,
}: SchemaFieldsProps<T>) {
  const row = layout === 'row';
  const rendered = fields.map((field) => {
    const name = `${namePrefix}.${field.key}` as Path<T>;
    const label = getLabel(field);
    const help = getHelp(field);
    const control_ = (
      <Controller
        name={name}
        control={control}
        render={({ field: rhf, fieldState }) => {
          if (field.kind === 'boolean') {
            const toggle = (
              <Switch
                checked={rhf.value === true}
                onChange={(_, v) => rhf.onChange(v)}
                slotProps={row ? { input: { 'aria-label': label } } : undefined}
              />
            );
            // In a form it takes the theme switch row (label left, switch right, full width) so it does not
            // hug the Grid as inline-flex.
            return row ? toggle : (
              <Help title={help}>
                <FormControlLabel control={toggle} label={label} sx={{ width: '100%', mx: 0 }} />
              </Help>
            );
          }
          if (field.kind === 'enum') {
            const options = field.options ?? [];
            // Append a stored value outside the options (legacy or API-written) so it stays visible and kept.
            const current = typeof rhf.value === 'string' ? rhf.value : '';
            const withCurrent =
              current && !options.includes(current) ? [...options, current] : options;
            return (
              <Help title={row ? '' : help}>
                <TextField
                  {...rhf}
                  select
                  fullWidth
                  label={row ? undefined : label}
                  required={field.required}
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                  sx={row ? COMBO_CHEVRON_LEFT_SX : undefined}
                  slotProps={
                    row
                      ? { select: { displayEmpty: true, SelectDisplayProps: { 'aria-label': label } as object } }
                      : undefined
                  }
                >
                  {emptyOption !== undefined && <MenuItem value="">{emptyOption}</MenuItem>}
                  {withCurrent.map((option) => (
                    <MenuItem key={option} value={option}>
                      {getOptionLabel(field, option)}
                    </MenuItem>
                  ))}
                </TextField>
              </Help>
            );
          }
          return (
            <Help title={row ? '' : help}>
              <TextField
                {...rhf}
                fullWidth
                label={row ? undefined : label}
                required={field.required}
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
                slotProps={{
                  htmlInput: {
                    ...(row ? { ...RIGHT_INPUT.htmlInput, 'aria-label': label } : {}),
                    inputMode: field.kind === 'number' ? 'decimal' : undefined,
                  },
                  input: { endAdornment: field.unit ? unitAdornment(field.unit) : undefined },
                }}
              />
            </Help>
          );
        }}
      />
    );
    if (row) {
      return (
        <CardRow
          key={field.key}
          label={
            <Help title={help}>
              <span>{label}</span>
            </Help>
          }
        >
          {control_}
        </CardRow>
      );
    }
    // Number fields take a two-column grid; selects and switches take the full width.
    return (
      <Grid key={field.key} size={field.kind === 'number' ? { xs: 12, sm: 6 } : { xs: 12 }}>
        {control_}
      </Grid>
    );
  });
  return row ? (
    <Stack spacing={0.25}>{rendered}</Stack>
  ) : (
    <Grid container spacing={2}>
      {rendered}
    </Grid>
  );
}
