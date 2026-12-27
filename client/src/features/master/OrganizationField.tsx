import { useTranslation } from 'react-i18next';
import HintLabel from '../../components/master/HintLabel';
import { PICK_CHEVRON_LEFT_SX } from '../../components/master/fieldStyles';
import PickField, { type PickOption } from '../../components/master/PickField';
import { activeOrganizations, type Organization } from './useOrganizations';

/**
 * Shared organization select and filter surfaces (ADR-030).
 *
 * Organizations appear on many screens in the same shape. A select per view would drift in label
 * wording and in how "unassigned" is shown, so they are built once here. The registry grows with
 * the site, so every surface is typed into rather than scrolled.
 */

/** A toolbar filter's width: as wide as an organization name usually is, never the whole bar. */
const FILTER_SX = { flex: '0 1 auto', minWidth: 140, maxWidth: 220 } as const;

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

/** The registry as choices: active organizations plus the current value, a retired one marked. */
function useOrganizationOptions(organizations: Organization[], value: string | null | undefined): PickOption[] {
  const { t } = useTranslation('solution');
  return activeOrganizations(organizations, value).map((org) => ({
    id: org.id,
    label: org.state === 'Inactive' ? `${org.name} (${t('organizations.states.Inactive')})` : org.name,
  }));
}

/**
 * Organization select for forms.
 *
 * Options are the active organizations plus the current value: if an inactive organization attached
 * to the data disappeared from the options, saving would silently remove the label.
 *
 * Not required, the empty value is a choice of its own ("unassigned"). Required, nothing is chosen
 * for the user: the field starts empty on a "choose" prompt and validation reports the missing value,
 * so a value the user never chose is never saved.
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
  const options = useOrganizationOptions(organizations, value);
  const name = label ?? t('organizations.field.label');

  return (
    <PickField
      value={value ?? ''}
      onChange={(id) => onChange(id === '' ? null : id)}
      options={options}
      name={name}
      label={inRow ? undefined : hint ? <HintLabel label={name} hint={hint} /> : name}
      placeholder={required ? tc('crud.choose') : undefined}
      noneLabel={required ? undefined : t('organizations.field.unassigned')}
      required={required}
      disabled={disabled}
      error={error}
      helperText={helperText}
      sx={inRow ? PICK_CHEVRON_LEFT_SX : undefined}
    />
  );
}

interface OrganizationFilterProps {
  organizations: Organization[];
  value: string;
  onChange: (value: string) => void;
  label?: string;
  disabled?: boolean;
}

/**
 * Organization filter for list toolbars.
 *
 * Unlike the select it lists inactive organizations too: finding data attached to a retired
 * organization is where cleanup starts. The empty value reads "all organizations".
 */
export function OrganizationFilter({
  organizations,
  value,
  onChange,
  label,
  disabled,
}: OrganizationFilterProps) {
  const { t } = useTranslation('solution');
  return (
    <PickField
      value={value}
      onChange={onChange}
      options={organizations.map((org) => ({ id: org.id, label: org.name }))}
      name={label ?? t('organizations.field.label')}
      noneLabel={t('organizations.filter.all')}
      disabled={disabled}
      sx={FILTER_SX}
    />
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
  const options = useOrganizationOptions(organizations, value);
  const name = t('organizations.field.manufacturerLabel');

  return (
    <PickField
      value={value ?? ''}
      onChange={(id) => onChange(id === '' ? null : id)}
      options={options}
      name={name}
      label={name}
      placeholder={required ? tc('crud.choose') : undefined}
      noneLabel={required ? undefined : t('organizations.field.manufacturerUnassigned')}
      required={required}
      disabled={disabled}
      error={error}
      helperText={helperText}
    />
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
    <PickField
      value={value}
      onChange={onChange}
      options={organizations.map((org) => ({ id: org.id, label: org.name }))}
      name={t('organizations.field.manufacturerLabel')}
      noneLabel={t('organizations.filter.allManufacturers')}
      sx={FILTER_SX}
    />
  );
}
