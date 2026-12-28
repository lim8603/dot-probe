/** The running solution a fleet serves instead of the one picked, as far as the console knows it. */
export interface ServedElsewhere {
  /** Its name when it is among the running solutions the console lists; otherwise null. */
  name: string | null;
}

/**
 * Whether the picked solution's fleet reports serving another solution (`/status.serving_solution`).
 *
 * Only a positive mismatch counts. No served solution (a standby, a fleet before its handover or
 * one that let its solution go) and a status not read yet are not a mismatch: not knowing is not
 * proof the screen is mixed, and the connection line already says what is unknown. The id is
 * opaque, compared without case, never parsed.
 */
export function servedElsewhere(
  pickedId: string,
  serving: string | null | undefined,
  lives: readonly { id: string; name: string }[],
): ServedElsewhere | null {
  if (typeof serving !== 'string' || serving === '') return null;
  const key = serving.toLowerCase();
  if (key === pickedId.toLowerCase()) return null;
  const other = lives.find((l) => l.id.toLowerCase() === key);
  return { name: other?.name ?? null };
}
