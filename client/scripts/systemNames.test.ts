import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from 'vitest';

const root = fileURLToPath(new URL('../..', import.meta.url));
const read = (path: string) => readFileSync(join(root, path), 'utf8');

/** The English names the Solution's migration gives the rows it seeds, and their stages. */
function seeded(): { names: string[]; stages: string[] } {
  const migration = read('servers/solution/migrations/0003_system_rows_in_english.sql');
  const names = [...migration.matchAll(/SET name = '([^']+)'/g)].map((m) => m[1]);
  // The generic equipment types were seeded in English from the start, named after their kind.
  const baseline = read('servers/solution/migrations/0001_baseline.sql');
  names.push(...[...baseline.matchAll(/INSERT INTO public\.equipment_types \([^)]*\) VALUES\s*\('([^']+)'/g)].map((m) => m[1]));
  const stages = new Set<string>();
  for (const [, body] of migration.matchAll(/body = \$j\$([\s\S]*?)\$j\$/g)) {
    const parsed = JSON.parse(body) as { stages: { name: string }[]; branches?: { name: string; stages: { name: string }[] }[] };
    for (const stage of parsed.stages) stages.add(stage.name);
    for (const branch of parsed.branches ?? []) {
      stages.add(branch.name);
      for (const stage of branch.stages) stages.add(stage.name);
    }
  }
  return { names, stages: [...stages] };
}

test('every row and stage the migrations seed has a label in every language', () => {
  const { names, stages } = seeded();
  expect(names.length).toBeGreaterThan(0);
  for (const lng of ['ko', 'en', 'zh']) {
    const locale = JSON.parse(read(`client/src/locales/${lng}/solution.json`)) as {
      systemNames: Record<string, string>;
      systemStages: Record<string, string>;
    };
    expect(Object.keys(locale.systemNames).sort(), lng).toEqual([...names].sort());
    expect(Object.keys(locale.systemStages).sort(), lng).toEqual([...stages].sort());
  }
});
