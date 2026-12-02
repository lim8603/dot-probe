import { MenuItem, TextField } from '@mui/material';
import { CHOOSE_SELECT_SLOT_PROPS, chooseOption } from '../../components/master/chooseOption';
import { useTranslation } from 'react-i18next';
import { COMBO_CHEVRON_LEFT_SX } from '../../components/master/fieldStyles';
import { FilterSelect } from '../../components/master/FilterField';
import HintLabel from '../../components/master/HintLabel';
import { activeOrganizations, type Organization } from './useOrganizations';

/**
 * Shared organization select and filter surfaces (ADR-030).
 *
 * Organizations appear on many screens in the same shape. A select per view would drift in label
 * wording and in how "unassigned" is shown, so they are built once here.
 */

interface OrganizationSelectProps {
  organizations: Organization[];
  value: string | null | undefined;
  onChange: (value: string | null) => void;
  /** Required only by user forms: the column is nullable and this is an operational policy. */
  required?: boolean;
  disabled?: boolean;
  error?: boolean;
  helperText?: string;
  /** Field name, "Organization" by default; changed when the same registry is picked for another role (manufacturer). */
  label?: string;
  /**
   * Inside a property row (`CardRow`): the row already shows the label, so the floating label is
   * dropped (the name goes to `aria-label`) and the combo aligns right like the row's other values.
   */
  inRow?: boolean;
  /** What the field means here, on the label's tooltip (not shown inside a property row). */
  hint?: string;
}

/**
 * Organization select for forms.
 *
 * Options are the active organizations plus the current value: if an inactive organization attached
 * to the data disappeared from the options, saving would silently remove the label.
 */
export function OrganizationSelect({
  organizations,
  value,
  onChange,
  required,
  disabled,
  error,
  helperText,
  label,
  inRow,
  hint,
}: OrganizationSelectProps) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const options = activeOrganizations(organizations, value);
  const name = label ?? t('organizations.field.label');

  return (
    <TextField
      select
      fullWidth
      label={inRow ? undefined : hint ? <HintLabel label={name} hint={hint} /> : name}
      sx={inRow ? COMBO_CHEVRON_LEFT_SX : undefined}
      slotProps={
        inRow
          ? { select: { displayEmpty: true, inputProps: { 'aria-label': name } } }
          : required
            ? CHOOSE_SELECT_SLOT_PROPS
            : undefined
      }
      required={required}
      disabled={disabled}
      error={error}
      helperText={helperText}
      value={value ?? ''}
      onChange={(e) => onChange(e.target.value === '' ? null : e.target.value)}
    >
      {/*
       * The empty option stays even when required; without it the first organization would look
       * selected and a value the user never chose would be saved. Required, it reads "choose" and
       * cannot be picked back; validation reports the missing value.
       */}
      {required ? chooseOption(tc('crud.choose')) : <MenuItem value="">{t('organizations.field.unassigned')}</MenuItem>}
      {options.map((org) => (
        <MenuItem key={org.id} value={org.id}>
          {org.name}
          {org.state === 'Inactive' ? ` (${t('organizations.states.Inactive')})` : ''}
        </MenuItem>
      ))}
    </TextField>
  );
}

interface OrganizationFilterProps {
  organizations: Organization[];
  value: string;
  onChange: (value: string) => void;
  label?: string;
}

/**
 * Organization filter for list toolbars.
 *
 * Unlike the select it lists inactive organizations too: finding data attached to a retired
 * organization is where cleanup starts.
 */
export function OrganizationFilter({
  organizations,
  value,
  onChange,
  label,
}: OrganizationFilterProps) {
  const { t } = useTranslation('solution');
  return (
    <FilterSelect label={label ?? t('organizations.field.label')} value={value} onChange={onChange}>
      <MenuItem value="">{t('organizations.filter.all')}</MenuItem>
      {organizations.map((org) => (
        <MenuItem key={org.id} value={org.id}>
          {org.name}
        </MenuItem>
      ))}
    </FilterSelect>
  );
}

interface ManufacturerSelectProps {
  organizations: Organization[];
  value: string | null | undefined;
  onChange: (value: string | null) => void;
  required?: boolean;
  disabled?: boolean;
  error?: boolean;
  helperText?: string;
}

/**
 * Manufacturer select for forms (ADR-030).
 *
 * A second role over the same registry: the organization is who owns it, the manufacturer is who
 * made it. The list is therefore not filtered, since one company can be both (a vendor owning robots
 * in its own facility).
 *
 * Options follow the organization rule: active plus the current value. If a retired manufacturer
 * disappeared from the options while editing its catalogue entry, saving would delete the manufacturer.
 */
export function ManufacturerSelect({
  organizations,
  value,
  onChange,
  required,
  disabled,
  error,
  helperText,
}: ManufacturerSelectProps) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const options = activeOrganizations(organizations, value);

  return (
    <TextField
      select
      fullWidth
      label={t('organizations.field.manufacturerLabel')}
      slotProps={required ? CHOOSE_SELECT_SLOT_PROPS : undefined}
      required={required}
      disabled={disabled}
      error={error}
      helperText={helperText}
      value={value ?? ''}
      onChange={(e) => onChange(e.target.value === '' ? null : e.target.value)}
    >
      {/* Required, the empty option reads "choose" as on the organization select. */}
      {required ? chooseOption(tc('crud.choose')) : <MenuItem value="">{t('organizations.field.manufacturerUnassigned')}</MenuItem>}
      {options.map((org) => (
        <MenuItem key={org.id} value={org.id}>
          {org.name}
          {org.state === 'Inactive' ? ` (${t('organizations.states.Inactive')})` : ''}
        </MenuItem>
      ))}
    </TextField>
  );
}

interface ManufacturerFilterProps {
  organizations: Organization[];
  value: string;
  onChange: (value: string) => void;
}

/** Manufacturer filter for list toolbars; like the organization filter it lists inactive organizations too. */
export function ManufacturerFilter({
  organizations,
  value,
  onChange,
}: ManufacturerFilterProps) {
  const { t } = useTranslation('solution');
  return (
    <FilterSelect label={t('organizations.field.manufacturerLabel')} value={value} onChange={onChange}>
      <MenuItem value="">{t('organizations.filter.allManufacturers')}</MenuItem>
      {organizations.map((org) => (
        <MenuItem key={org.id} value={org.id}>
          {org.name}
        </MenuItem>
      ))}
    </FilterSelect>
  );
}
