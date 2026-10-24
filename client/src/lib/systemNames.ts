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

/** A stage or branch name of a seeded protocol, looked up as {@link systemName} does. */
export function systemStageName(t: TFunction<'solution'>, name: string, isSystem: boolean | null | undefined): string {
  return isSystem ? t(`systemStages.${name}`, { defaultValue: name }) : name;
}
