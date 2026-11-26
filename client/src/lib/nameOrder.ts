/**
 * Numbers inside names compare by value and letters without regard to case or accents, as a file
 * explorer orders them: `BATT-50` before `BATT-100`, `RL-2` before `RL-10`. Seeds and serials do not
 * pad their numbers, so plain text order would put a fleet's thousandth robot among its first.
 */
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/**
 * Compares two names as a person expects to read them in a list. Names the collator holds equal
 * (`EL-OVN-01` and `EL-OVN-1`, `a` and `A`) fall back to plain code-unit order, so a sort is the same
 * on every run and in every browser.
 */
export function compareNames(a: string, b: string): number {
  return collator.compare(a, b) || (a < b ? -1 : a > b ? 1 : 0);
}
