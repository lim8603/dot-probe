import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

/**
 * Counts the clutter the 2026-11-11 design review measured, with one fixed method, so later runs
 * compare against this one: borders, grey panels, chips, literal font sizes, literal colours and
 * icon imports that skip the registry.
 *
 * Scans `src/` without tests, generated API types, locales and the wasm bundle. `theme/` is left
 * out of the literal-size and literal-colour counts because that is where the tokens live. The
 * method is a line regex, not a parse: a count can include a match inside a comment, and that
 * error is the same on every run.
 *
 * Usage: `node album/count.ts [out.json]`; prints the totals and the ten heaviest files per rule.
 */

const SRC = join(import.meta.dirname, '..', 'src');

const RULES: Record<string, { pattern: RegExp; skipTheme?: boolean }> = {
  borderAll: { pattern: /\bborder\s*:/g },
  borderSide: { pattern: /\bborder(Top|Bottom|Left|Right)\s*:/g },
  greyPanel: { pattern: /probe\.bgSubtle|action\.hover/g },
  chip: { pattern: /<Chip\b/g },
  fontSizeLiteral: { pattern: /fontSize\s*:\s*['"]?\d/g, skipTheme: true },
  colorLiteral: { pattern: /#[0-9a-fA-F]{3,8}\b|rgba?\(/g, skipTheme: true },
  iconDirectImport: { pattern: /from ['"]@mui\/icons-material/g },
};

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return ['locales', 'wasm'].includes(name) ? [] : files(path);
    if (!/\.(ts|tsx)$/.test(name) || /\.test\.tsx?$/.test(name) || name.startsWith('generated')) return [];
    return [path];
  });
}

const all = files(SRC);
const totals: Record<string, number> = {};
const heaviest: Record<string, { file: string; count: number }[]> = {};

for (const [rule, { pattern, skipTheme }] of Object.entries(RULES)) {
  const perFile = all
    .filter((f) => !(skipTheme && relative(SRC, f).startsWith('theme')))
    .filter((f) => !(rule === 'iconDirectImport' && relative(SRC, f).replaceAll('\\', '/') === 'components/icons.ts'))
    .map((f) => ({ file: relative(SRC, f).replaceAll('\\', '/'), count: (readFileSync(f, 'utf8').match(pattern) ?? []).length }))
    .filter((r) => r.count > 0)
    .sort((a, b) => b.count - a.count);
  totals[rule] = perFile.reduce((n, r) => n + r.count, 0);
  heaviest[rule] = perFile.slice(0, 10);
}

const report = { at: new Date().toISOString(), files: all.length, totals, heaviest };
console.log(JSON.stringify({ files: all.length, totals }, null, 2));
if (process.argv[2]) {
  const { writeFileSync } = await import('node:fs');
  writeFileSync(process.argv[2], JSON.stringify(report, null, 2));
}
