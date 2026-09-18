/**
 * 개발 DB 테스트 잔재 정리 (#109).
 *
 * 왜 필요한가: E2E 와 서버 통합 테스트가 만든 행이 개발 DB 에 그대로 쌓인다.
 * 특히 **승격된 라이브 솔루션은 설계상 API 로 삭제할 수 없어**(단일 라이브
 * 보호) 스펙이 스스로 치울 방법이 없다. #109 시점에 솔루션 43·배경 87·사용자
 * 439 건이 쌓여 화면이 실제 데이터처럼 보이지 않았다.
 *
 * 근본 해결은 #113 에서 **테스트 전용 강제 삭제 API** 로 들어갔다
 * (`servers/solution/src/test_support.rs` + `client/e2e/fixtures.ts`) — 이제
 * spec 이 스스로 치우므로 이 스크립트는 **이미 쌓인 잔재의 1회 청소용**이다.
 * 새로 쌓이는 것이 있으면 그건 정리 배선이 빠진 spec 이라는 신호다.
 *
 * 실행:
 *   node deploy/purge-test-data.mjs                 # 무엇이 지워질지만 출력
 *   node deploy/purge-test-data.mjs --apply         # 실제 삭제
 *   node deploy/purge-test-data.mjs --apply --all   # 데모 데이터까지 전부
 *
 * 기본값은 **드라이런**이다 — 개발 DB라도 남의 작업물을 말없이 지우지 않는다.
 */
import { execFileSync } from 'node:child_process';

const APPLY = process.argv.includes('--apply');
const ALL = process.argv.includes('--all');
const CONTAINER = process.env.PROBE_PG_CONTAINER ?? 'probe-postgres';
const DB = process.env.PROBE_PG_DB ?? 'probe_solution';
const USER = process.env.PROBE_PG_USER ?? 'probe';

/**
 * 테스트가 만든 것으로 보이는 이름 규칙 — 서버 통합 테스트 + Playwright.
 *
 * 이 규칙은 **추측**이다. 그래서 모르면 지우지 않는다(사람이 만든 데이터를
 * 보호하는 쪽으로 틀린다). #112 에서 조직이 남은 것도 같은 성질이다: 조직은
 * ADR-030 으로 새로 생긴 테이블인데 이 스크립트가 몰랐다. 새 테이블이 생기면
 * 여기에 손으로 더해야 한다는 것이 이 방식의 한계이고, #113 의 강제 삭제 API 가
 * 그 한계를 대신한다(테스트가 자기 id 를 알고 지우므로 추측이 없다).
 */
const TEST_NAME = `(name LIKE 'e2e-%' OR name LIKE 't-%' OR name LIKE 'zz-shot-%' OR name LIKE 'overlay-sol-%' OR name LIKE 'wi-%' OR name LIKE 'smoke-%'
   OR name LIKE 'test-support-%')`;
const TEST_USER = `(username LIKE 'e2e-%' OR username LIKE 't-%' OR username LIKE 'login-%' OR username LIKE 'lock%'
   OR username LIKE 'del-%' OR username LIKE 'dup-%' OR username LIKE 'gov-%'
   OR username LIKE 'test-support-%' OR username LIKE 'test-admin' OR username LIKE 'test-gov-%'
   OR username LIKE 'test-sweep-%')`;
/** 조직(ADR-030) — 라벨이라 참조를 끊고 지운다. `RESTRICT` 가 순서를 강제한다. */
const TEST_ORG = `(name LIKE 'e2e-%' OR name LIKE 'test-support-%' OR code LIKE 'E2E-%')`;
/** 조직 라벨을 지고 있는 8종 (ADR-030 스레딩 대상). */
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

const counts = psql(`
  SELECT (SELECT count(*) FROM solutions WHERE ${solutionFilter})
      || '|' || (SELECT count(*) FROM users WHERE ${userFilter})
      || '|' || (SELECT count(*) FROM work_instruction_packs)
      || '|' || (SELECT count(*) FROM maps)
      || '|' || (SELECT count(*) FROM organizations WHERE ${orgFilter})
`).split('|');

console.log(
  `대상: 솔루션 ${counts[0]} · 사용자 ${counts[1]} · 작업지시서 ${counts[2]}` +
    ` · 배경(고아분) ${counts[3]} 중 참조 없는 것 · 조직 ${counts[4]}`,
);

if (!APPLY) {
  console.log('\n드라이런입니다. 실제로 지우려면 --apply 를 붙이세요.');
  process.exit(0);
}

// 삭제 순서 = FK 역순. 라이브 솔루션도 여기서는 지워진다(API 가 막는 것은
// 운영 실수 방지용이고, 개발 DB 정리는 그 보호의 대상이 아니다).
psql(`
  BEGIN;
  CREATE TEMP TABLE doomed AS SELECT id, map_id FROM solutions WHERE ${solutionFilter};
  DELETE FROM overlays        WHERE solution_id IN (SELECT id FROM doomed);
  DELETE FROM promotion_gates WHERE solution_id IN (SELECT id FROM doomed);
  DELETE FROM solutions       WHERE id IN (SELECT id FROM doomed);
  DELETE FROM instruction_steps;
  DELETE FROM work_instruction_packs;
  -- 참조가 사라진 배경·월드팩·타일 메타
  CREATE TEMP TABLE orphan_map AS
    SELECT id FROM maps WHERE id NOT IN (SELECT map_id FROM solutions);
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
