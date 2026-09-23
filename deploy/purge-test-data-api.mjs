/**
 * Cleans test leftovers out of the development DB through the API.
 *
 * The sibling script `purge-test-data.mjs` deletes rows with psql inside the
 * container. It is fast but leaves disk assets behind: background tiles
 * (`storages/map/maps/<id>`) and SW package uploads lose the row that points at them
 * and are never reclaimed.
 *
 * This script uses the test-only forced-delete API instead:
 *
 *   DELETE /api/v1/test-support/{entity}/{id}   (server `test-support` feature)
 *
 * The server deletes, so asset reclamation, FK order and label detachment all take
 * the product code path. In exchange the server must be running, and running a
 * `test-support` build (`solution-serve-test`).
 *
 * Usage:
 *   node deploy/purge-test-data-api.mjs                # only print what would be deleted
 *   node deploy/purge-test-data-api.mjs --apply        # delete for real
 *
 * Environment:
 *   PROBE_API_BASE   default http://localhost:8080
 *   PROBE_ADMIN_USER default admin
 *   PROBE_ADMIN_PASS default admin
 *
 * The default is a dry run: even on a development DB, nobody's work is deleted
 * silently.
 */

const APPLY = process.argv.includes('--apply');
const BASE = process.env.PROBE_API_BASE ?? 'http://localhost:8080';
const ADMIN_USER = process.env.PROBE_ADMIN_USER ?? 'admin';
const ADMIN_PASS = process.env.PROBE_ADMIN_PASS ?? 'admin';

/**
 * What counts as a test leftover.
 *
 * The patterns are a guess, so they err towards "when unsure, keep": data a person
 * made by hand is exactly what the patterns do not cover. Check the dry-run list by
 * eye before widening a prefix.
 *
 * `order` = cleanup order (lower first). It walks ownership upwards: solutions before
 * backgrounds (a solution pins its background), organizations last since they are
 * labels.
 */
const ENTITIES = [
  {
    path: 'solutions',
    order: 10,
    nameField: 'name',
    prefixes: ['e2e-', 't-', 'zz-shot-', 'overlay-sol-', 'smoke-', 'test-support-', 'lifecycle-sol'],
  },
  {
    path: 'work-instructions',
    order: 20,
    nameField: 'name',
    prefixes: ['e2e-', 't-', 'wi-', 'smoke-', 'test-support-', 'gov-wi'],
  },
  // Installations point at builds (families) and robot instances; delete them first or those deletes fail with 409 / 422.
  { path: 'sw-instances', order: 15, nameField: 'host_name', prefixes: ['e2e-', 't-', 'test-support-'] },
  { path: 'job-templates', order: 20, nameField: 'name', prefixes: ['e2e-', 't-', 'test-support-'] },
  { path: 'equipments', order: 20, nameField: 'name', prefixes: ['e2e-', 't-', 'test-support-'] },
  {
    path: 'robot-instances',
    order: 20,
    nameField: 'serial_number',
    prefixes: ['e2e-', 't-', 'test-support-'],
  },
  {
    path: 'payload-instances',
    order: 20,
    nameField: 'serial_number',
    prefixes: ['e2e-', 't-', 'test-support-'],
  },
  { path: 'sw-packages', order: 20, nameField: 'name', prefixes: ['e2e-', 't-', 'test-support-'] },
  {
    path: 'maps',
    order: 30,
    nameField: 'name',
    prefixes: ['e2e-', 't-', 'zz-shot-', 'smoke-', 'test-support-', 'lifecycle-test', 'overlay-', 'gov-tier-map'],
  },
  { path: 'robot-models', order: 40, nameField: 'name', prefixes: ['e2e-', 't-', 'test-support-'] },
  { path: 'equipment-types', order: 40, nameField: 'name', prefixes: ['e2e-', 't-', 'test-support-'] },
  { path: 'payloads', order: 40, nameField: 'name', prefixes: ['e2e-', 't-', 'test-support-'] },
  {
    // `t-` is the Rust integration suites' namespace (`t-<suite>-<tag>-<8hex>`). Suites
    // reclaim their own namespace on entry in the test DB (`…_test`), so `t-` rows in the
    // development DB mean the harness ran against it. The other prefixes are older
    // vocabulary.
    path: 'users',
    order: 80,
    nameField: 'username',
    prefixes: [
      'e2e-',
      't-',
      'login-',
      'lock', // lock- / lockref-
      'del-',
      'dup-',
      'gov-',
      'test-',
      'op-',
      'rsv-',
      'api-org-', // real-server verification script
      'probe-form-',
    ],
  },
  { path: 'organizations', order: 90, nameField: 'name', prefixes: ['e2e-', 't-', 'test-support-'] },
];

/** Never deleted: deleting it makes the next boot recreate admin/admin. */
const PROTECTED_USERNAMES = new Set(['admin', ADMIN_USER]);

async function login() {
  const res = await fetch(`${BASE}/api/v1/auth/login`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ username: ADMIN_USER, password: ADMIN_PASS }),
  });
  if (!res.ok) throw new Error(`로그인 실패 (${res.status}) — 서버가 ${BASE} 에 떠 있는가?`);
  return (await res.json()).access_token;
}

/** Pages through a whole list (page_size capped at 100, page is 0-based). */
async function listAll(token, path) {
  const items = [];
  for (let page = 0; ; page += 1) {
    const res = await fetch(`${BASE}/api/v1/${path}?page=${page}&page_size=100`, {
      headers: { authorization: `Bearer ${token}` },
    });
    if (!res.ok) throw new Error(`${path} 목록 실패 (${res.status})`);
    const body = await res.json();
    const batch = body.items ?? [];
    items.push(...batch);
    if (batch.length < 100) return items;
  }
}

async function main() {
  const token = await login();

  // Check first that the forced-delete route exists. Without it every DELETE below
  // fails quietly with 404, leaving only the illusion of a cleanup.
  const probe = await fetch(
    `${BASE}/api/v1/test-support/solutions/00000000-0000-0000-0000-000000000000`,
    { method: 'DELETE', headers: { authorization: `Bearer ${token}` } },
  );
  if (probe.status !== 204) {
    console.error(
      [
        `서버에 test-support 강제 삭제 경로가 없다 (${probe.status}).`,
        '',
        '  cargo run -p probe-solution-server --bin solution-serve-test --features test-support',
        '',
        '`solution-serve` 가 아니라 `solution-serve-test` 다 — 전자는 출하 바이너리라 이 경로가 없다.',
      ].join('\n'),
    );
    process.exit(1);
  }

  const plan = [];
  for (const entity of [...ENTITIES].sort((a, b) => a.order - b.order)) {
    const rows = await listAll(token, entity.path);
    const doomed = rows.filter((row) => {
      const name = row[entity.nameField];
      if (typeof name !== 'string') return false;
      if (entity.path === 'users' && PROTECTED_USERNAMES.has(name)) return false;
      return entity.prefixes.some((prefix) => name.startsWith(prefix));
    });
    if (doomed.length > 0) plan.push({ entity, doomed, total: rows.length });
  }

  if (plan.length === 0) {
    console.log('지울 것이 없다.');
    return;
  }

  console.log('대상:');
  for (const { entity, doomed, total } of plan) {
    const sample = doomed
      .slice(0, 3)
      .map((r) => r[entity.nameField])
      .join(', ');
    const more = doomed.length > 3 ? ` … 외 ${doomed.length - 3}건` : '';
    console.log(`  ${entity.path.padEnd(20)} ${String(doomed.length).padStart(4)} / ${total}   ${sample}${more}`);
  }

  if (!APPLY) {
    console.log('\n드라이런입니다. 실제로 지우려면 --apply 를 붙이세요.');
    return;
  }

  console.log('');
  let removed = 0;
  // Rows within one entity point at each other too (an agent installation ← the
  // installations that use it · a solution ← solutions that reference it). The list
  // order does not know those relations, so blocked rows get one more pass: once the
  // referrer is gone they clear on the second. Anything left after two passes is held
  // by something outside the ownership boundary.
  let pending = plan.flatMap(({ entity, doomed }) => doomed.map((row) => ({ entity, row })));
  let failures = [];
  for (let pass = 0; pass < 2 && pending.length > 0; pass += 1) {
    failures = [];
    const retry = [];
    for (const { entity, row } of pending) {
      const res = await fetch(`${BASE}/api/v1/test-support/${entity.path}/${row.id}`, {
        method: 'DELETE',
        headers: { authorization: `Bearer ${token}` },
      });
      if (res.ok) {
        removed += 1;
      } else {
        // 409 = something outside the ownership boundary is blocking; the server says what.
        failures.push(`${entity.path}/${row[entity.nameField]} → ${res.status} ${await res.text()}`);
        retry.push({ entity, row });
      }
    }
    console.log(`  ${pass === 0 ? '첫' : '둘째'} 바퀴 완료 — 남은 것 ${retry.length}건`);
    pending = retry;
  }

  console.log(`\n삭제 ${removed}건.`);
  if (failures.length > 0) {
    console.log(`\n막힌 것 ${failures.length}건 — 사유는 서버가 댄다:`);
    for (const line of failures.slice(0, 20)) console.log(`  ${line}`);
  }
}

main().catch((err) => {
  console.error(err.message);
  process.exit(1);
});
