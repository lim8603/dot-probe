/**
 * The robots whose serial holds what was typed, whatever the case, with an exact serial first so
 * that Enter takes the robot that was named in full. A blank query keeps the roster as it is.
 *
 * `alsoMatch` gives further words a robot is found by, such as the versions it runs, so that the
 * robots still on an old version can be found by typing that version.
 */
export function matchingRobots<T extends { serialNumber: string }>(
  roster: T[],
  query: string,
  alsoMatch?: (robot: T) => readonly string[],
): T[] {
  const wanted = query.trim().toUpperCase();
  if (!wanted) return roster;
  const holds = (text: string) => text.toUpperCase().includes(wanted);
  const holding = roster.filter((r) => holds(r.serialNumber) || (alsoMatch?.(r) ?? []).some(holds));
  const exact = holding.findIndex((r) => r.serialNumber.toUpperCase() === wanted);
  return exact <= 0 ? holding : [holding[exact], ...holding.slice(0, exact), ...holding.slice(exact + 1)];
}
