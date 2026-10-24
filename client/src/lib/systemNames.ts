import type { TFunction } from 'i18next';

/**
 * The label of a row the Solution seeds (`is_system`), in the viewer's language.
 *
 * A seeded row keeps an English name, which keys its label; where the locale has none the stored
 * name shows as it is (ADR-076). A row people made shows the name they wrote, so only a seeded
 * row is looked up.
 */
export function systemName(t: TFunction<'solution'>, name: string, isSystem: boolean | null | undefined): string {
  return isSystem ? t(`systemNames.${name}`, { defaultValue: name }) : name;
}

/**
 * The English names of the seeded rows whose label in the viewer's language contains `query`, any
 * case. A label equal to its name is left out: the stored name already matches the search.
 */
export function systemNamesMatching(t: TFunction<'solution'>, query: string): string[] {
  const needle = query.trim().toLocaleLowerCase();
  if (!needle) return [];
  const labels = t('systemNames', { returnObjects: true }) as Record<string, string>;
  return Object.entries(labels)
    .filter(([name, label]) => label !== name && label.toLocaleLowerCase().includes(needle))
    .map(([name]) => name);
}

/**
 * `filters` with a name search for `value`: `name` for the stored names, and `name_in` for the
 * seeded rows whose label matched, which the server searches as well. An empty value clears both.
 * An unchanged search returns `filters` itself, so the list does not reload.
 */
export function withNameSearch(
  t: TFunction<'solution'>,
  filters: Record<string, string>,
  value: string,
): Record<string, string> {
  const matched = systemNamesMatching(t, value);
  const nameIn = matched.length > 0 ? JSON.stringify(matched) : '';
  if ((filters.name ?? '') === value && (filters.name_in ?? '') === nameIn) return filters;
  const next = { ...filters };
  delete next.name;
  delete next.name_in;
  if (value) next.name = value;
  if (value && nameIn) next.name_in = nameIn;
  return next;
}

/**
 * What a placed equipment unit with no label of its own is called: its type's name, a seeded type
 * by its label, or else its kind's label.
 */
export function equipmentTypeName(
  t: TFunction<'solution'>,
  equipment: { type_name?: string; type_is_system?: boolean; equipment_type: string },
): string {
  if (equipment.type_name) return systemName(t, equipment.type_name, equipment.type_is_system);
  return t(`equipments.kinds.${equipment.equipment_type}`, { defaultValue: equipment.equipment_type });
}

/** A stage or branch name of a seeded protocol, looked up as {@link systemName} does. */
export function systemStageName(t: TFunction<'solution'>, name: string, isSystem: boolean | null | undefined): string {
  return isSystem ? t(`systemStages.${name}`, { defaultValue: name }) : name;
}
