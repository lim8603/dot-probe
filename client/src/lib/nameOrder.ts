/**
 * Numbers inside names compare by value, as a file explorer orders them: `BATT-50` before
 * `BATT-100`, `RL-2` before `RL-10`. Seeds and serials do not pad their numbers, so plain text order
 * would put a fleet's thousandth robot among its first.
 *
 * The order is the one the Solution server sorts its list pages in (ICU root with numeric ordering,
 * `und-u-kn`), so a list the console puts together reads the same as a table the server sorted:
 * Latin letters before Hangul, and a lowercase name before the same name in capitals. The locale is
 * fixed and not the browser's: a Korean locale would put Hangul first. `en` carries no rules of its
 * own over the root order; `und` is not a locale the browser keeps and falls back to its own.
 */
const collator = new Intl.Collator('en', { numeric: true });

/**
 * Compares two names as a person expects to read them in a list. Names the collator holds equal
 * (`EL-OVN-01` and `EL-OVN-1`) fall back to plain code-unit order, so a sort is the same on every
 * run and in every browser.
 */
export function compareNames(a: string, b: string): number {
  return collator.compare(a, b) || (a < b ? -1 : a > b ? 1 : 0);
}
