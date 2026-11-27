/**
 * Cleans test leftovers out of the development DB.
 *
 * E2E and server integration tests leave rows in the development DB. A promoted live
 * solution in particular cannot be deleted through the API by design (single-live
 * protection), so specs cannot clean up after themselves that way.
 *
 * Specs now clean up through the test-only forced-delete API
 * (`servers/solution/src/test_support.rs` + `client/e2e/fixtures.ts`), so this
 * script is a one-off sweep for leftovers already accumulated. New leftovers are a
 * sign of a spec missing its cleanup wiring. Unlike `purge-test-data-api.mjs`, it
 * deletes rows directly with psql and leaves disk assets behind.
 *
 * Usage:
 *   node deploy/purge-test-data.mjs                 # only print what would be deleted
 *   node deploy/purge-test-data.mjs --apply         # delete for real
 *   node deploy/purge-test-data.mjs --apply --all   # include demo data too
 *
 * The default is a dry run: even on a development DB, nobody's work is deleted
 * silently.
 */
import { execFileSync } from 'node:child_process';

const APPLY = process.argv.includes('--apply');
const ALL = process.argv.includes('--all');
const CONTAINER = process.env.PROBE_PG_CONTAINER ?? 'probe-postgres';
const DB = process.env.PROBE_PG_DB ?? 'probe_solution';
const USER = process.env.PROBE_PG_USER ?? 'probe';

/**
 * Naming patterns that look test-made (server integration tests + Playwright).
 *
 * The patterns are a guess, so when unsure nothing is deleted (erring on the side of
 * data a person made). The limit of this approach is that every new table must be
 * added here by hand; the forced-delete API has no such limit, since a test knows
 * its own ids and guesses nothing.
 */
const TEST_NAME = `(name LIKE 'e2e-%' OR name LIKE 't-%' OR name LIKE 'zz-shot-%' OR name LIKE 'overlay-sol-%' OR name LIKE 'wi-%' OR name LIKE 'smoke-%'
   OR name LIKE 'test-support-%')`;
const TEST_USER = `(username LIKE 'e2e-%' OR username LIKE 't-%' OR username LIKE 'login-%' OR username LIKE 'lock%'
   OR username LIKE 'del-%' OR username LIKE 'dup-%' OR username LIKE 'gov-%'
   OR username LIKE 'test-support-%' OR username LIKE 'test-admin' OR username LIKE 'test-gov-%'
   OR username LIKE 'test-sweep-%')`;
/** Organizations (ADR-030) are labels: detach references, then delete. `RESTRICT` enforces the order. */
const TEST_ORG = `(name LIKE 'e2e-%' OR name LIKE 'test-support-%' OR code LIKE 'E2E-%')`;
/** The eight tables that carry an organization label (ADR-030). */
const ORG_LABEL_TABLES = [
  'users',
  'maps',
  'robot_instances',
  'payload_instances',
  'equipments',
  'work_instruction_packs',
  'job_templates',
  'solutions',
];

function psql(sql) {
  return execFileSync('docker', ['exec', CONTAINER, 'psql', '-U', USER, '-d', DB, '-t', '-A', '-c', sql], {
    encoding: 'utf8',
  }).trim();
}

const solutionFilter = ALL ? 'TRUE' : TEST_NAME;
const userFilter = ALL ? "username <> 'admin'" : TEST_USER;
const orgFilter = ALL ? 'TRUE' : TEST_ORG;
/**
 * Packs and backgrounds go by the same name test as solutions: a pack or a background no
 * solution uses yet may be a person's work in progress, not a test's leftover.
 */
const packFilter = ALL ? 'TRUE' : TEST_NAME;
const mapFilter = ALL ? 'TRUE' : TEST_NAME;

const counts = psql(`
  SELECT (SELECT count(*) FROM solutions WHERE ${solutionFilter})
      || '|' || (SELECT count(*) FROM users WHERE ${userFilter})
      || '|' || (SELECT count(*) FROM work_instruction_packs WHERE ${packFilter})
      || '|' || (SELECT count(*) FROM maps WHERE ${mapFilter})
      || '|' || (SELECT count(*) FROM organizations WHERE ${orgFilter})
`).split('|');

console.log(
  `대상: 솔루션 ${counts[0]} · 사용자 ${counts[1]} · 작업지시서 ${counts[2]}` +
    ` · 배경 ${counts[3]} 중 남는 솔루션이 쓰지 않는 것 · 조직 ${counts[4]}`,
);

if (!APPLY) {
  console.log('\n드라이런입니다. 실제로 지우려면 --apply 를 붙이세요.');
  process.exit(0);
}

// Delete order = reverse FK order. Live solutions are deleted here too: the API guard
// exists to prevent operational mistakes, and cleaning a development DB is not what
// it protects.
psql(`
  BEGIN;
  CREATE TEMP TABLE doomed AS SELECT id, map_id FROM solutions WHERE ${solutionFilter};
  DELETE FROM overlays        WHERE solution_id IN (SELECT id FROM doomed);
  DELETE FROM promotion_gates WHERE solution_id IN (SELECT id FROM doomed);
  DELETE FROM solutions       WHERE id IN (SELECT id FROM doomed);
  CREATE TEMP TABLE doomed_pack AS SELECT id FROM work_instruction_packs WHERE ${packFilter};
  DELETE FROM instruction_steps     WHERE pack_id IN (SELECT id FROM doomed_pack);
  DELETE FROM work_instruction_packs WHERE id IN (SELECT id FROM doomed_pack);
  -- Backgrounds, world packs and tile metadata that no remaining solution uses.
  CREATE TEMP TABLE orphan_map AS
    SELECT id FROM maps
     WHERE ${mapFilter}
       AND NOT EXISTS (SELECT 1 FROM solutions s WHERE s.map_id = maps.id);
  DELETE FROM map_version_jobs WHERE map_id IN (SELECT id FROM orphan_map);
  DELETE FROM map_versions     WHERE map_id IN (SELECT id FROM orphan_map);
  DELETE FROM world_packs      WHERE map_id IN (SELECT id FROM orphan_map);
  DELETE FROM maps             WHERE id IN (SELECT id FROM orphan_map);
  -- 감사 로그는 로그다: 사라지는 사용자 참조만 끊는다.
  DELETE FROM audit_log WHERE user_id IN (SELECT id FROM users WHERE ${userFilter});
  DELETE FROM users WHERE ${userFilter};
  -- 조직(ADR-030)은 라벨이다: 참조를 끊고(지우지 않고) 조직만 지운다. RESTRICT
  -- 가 순서를 강제하므로 8종을 먼저 NULL 로 돌린다. #112 에서 이 단계가 없어
  -- \`e2e-thread-*\` 조직 2건이 남았다.
  CREATE TEMP TABLE doomed_org AS SELECT id FROM organizations WHERE ${orgFilter};
${ORG_LABEL_TABLES.map(
  (t) =>
    `  UPDATE ${t} SET organization_id = NULL WHERE organization_id IN (SELECT id FROM doomed_org);`,
).join('\n')}
  DELETE FROM organizations WHERE id IN (SELECT id FROM doomed_org);
  COMMIT;
`);

const after = psql(`
  SELECT (SELECT count(*) FROM solutions) || '|' || (SELECT count(*) FROM maps)
      || '|' || (SELECT count(*) FROM users) || '|' || (SELECT count(*) FROM organizations)
`).split('|');
console.log(
  `정리 후: 솔루션 ${after[0]} · 배경 ${after[1]} · 사용자 ${after[2]} · 조직 ${after[3]}`,
);
console.log('\n주의: 배경 타일 자산(storages/map/maps/<map_id>)은 DB 를 직접 지우면 남는다.');
console.log('DB 에 없는 디렉터리는 수동으로 지우거나, 배경을 API 로 삭제해 janitor 가 회수하게 하라.');
