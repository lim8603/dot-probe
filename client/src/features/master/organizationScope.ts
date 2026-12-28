/**
 * Narrows a form's options to the chosen organization. No query hides rows by organization
 * (ADR-030): filtering is something the user applies.
 *
 * So narrowing happens in the form, not on the server, and is driven by the organization the person
 * just chose. Only other organizations' rows are removed; three kinds stay:
 *
 * 1. Rows without an organization label. No label means the row belongs to no organization
 *    exclusively; removing them would empty the options on sites that have not labelled anything
 *    yet, leaving the person with nothing to choose.
 * 2. Everything, while no organization is chosen.
 * 3. Values already chosen (`keepIds`). Removing an already chosen value after the organization
 *    changes would save a value that is no longer visible. Mismatched labels are not an error in
 *    themselves (ADR-030): each label belongs to its own entity and no rule requires them to match.
 */
export function narrowByOrganization<T extends { id: string; organization_id?: string | null }>(
  items: T[],
  organizationId: string | null | undefined,
  keepIds: readonly string[] = [],
): T[] {
  if (!organizationId) return items;
  return items.filter(
    (item) =>
      !item.organization_id || item.organization_id === organizationId || keepIds.includes(item.id),
  );
}
