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
 * Orders two strings by code point, which is the order of their UTF-8 bytes. Comparing UTF-16 code
 * units instead would put a character past U+FFFF (a surrogate pair, from U+D800) before one at
 * U+E000 to U+FFFF.
 */
function compareCodePoints(a: string, b: string): number {
  const left = a[Symbol.iterator]();
  const right = b[Symbol.iterator]();
  for (;;) {
    const x = left.next();
    const y = right.next();
    if (x.done || y.done) return Number(!x.done) - Number(!y.done);
    const diff = x.value.codePointAt(0)! - y.value.codePointAt(0)!;
    if (diff !== 0) return diff;
  }
}

/**
 * Compares two names as a person expects to read them in a list. Names the collator holds equal
 * (`EL-OVN-01` and `EL-OVN-1`) fall back to code point order, as PostgreSQL breaks the same tie by
 * their bytes, so a sort is the same on every run, in every browser and on the server.
 */
export function compareNames(a: string, b: string): number {
  return collator.compare(a, b) || compareCodePoints(a, b);
}
