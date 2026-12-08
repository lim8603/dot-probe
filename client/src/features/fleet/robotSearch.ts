/**
 * The robots whose serial holds what was typed, whatever the case, with an exact serial first so
 * that Enter takes the robot that was named in full. A blank query keeps the roster as it is.
 */
export function matchingRobots<T extends { serialNumber: string }>(roster: T[], query: string): T[] {
  const wanted = query.trim().toUpperCase();
  if (!wanted) return roster;
  const holding = roster.filter((r) => r.serialNumber.toUpperCase().includes(wanted));
  const exact = holding.findIndex((r) => r.serialNumber.toUpperCase() === wanted);
  return exact <= 0 ? holding : [holding[exact], ...holding.slice(0, exact), ...holding.slice(exact + 1)];
}
