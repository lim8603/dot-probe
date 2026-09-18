/**
 * 개발 DB 테스트 잔재 정리 — **API 경로** (#113).
 *
 * 자매 스크립트인 `purge-test-data.mjs` 는 컨테이너 안에서 psql 로 행을 지운다.
 * 빠르지만 **디스크 자산을 남긴다** — 배경 타일(`storages/map/maps/<id>`)과 SW
 * 패키지 업로드는 DB 행이 사라지면 가리키는 것이 없어져 영영 회수되지 않는다.
 *
 * 이 스크립트는 대신 #113 이 만든 **테스트 전용 강제 삭제 API** 를 쓴다:
 *
 *   DELETE /api/v1/test-support/{entity}/{id}   (서버 `test-support` feature)
 *
 * 서버가 지우므로 자산 회수·FK 순서·라벨 분리가 전부 제품 코드 경로를 탄다.
 * 대신 서버가 떠 있어야 하고, `--features test-support` 로 떠 있어야 한다.
 *
 * 실행:
 *   node deploy/purge-test-data-api.mjs                # 무엇이 지워질지만 출력
 *   node deploy/purge-test-data-api.mjs --apply        # 실제 삭제
 *
 * 환경:
 *   PROBE_API_BASE   기본 http://localhost:8080
 *   PROBE_ADMIN_USER 기본 admin
 *   PROBE_ADMIN_PASS 기본 admin
 *
 * 기본값은 **드라이런**이다 — 개발 DB라도 남의 작업물을 말없이 지우지 않는다.
 */

const APPLY = process.argv.includes('--apply');
const BASE = process.env.PROBE_API_BASE ?? 'http://localhost:8080';
const ADMIN_USER = process.env.PROBE_ADMIN_USER ?? 'admin';
const ADMIN_PASS = process.env.PROBE_ADMIN_PASS ?? 'admin';

/**
 * 무엇을 테스트 잔재로 볼 것인가.
 *
 * 이 규칙은 **추측**이므로 "모르면 지우지 않는" 쪽으로 틀린다 — 사람이 손으로
 * 만든 데이터가 정확히 "규칙에 없는 것"이기 때문이다. 접두사를 넓히기 전에
 * 드라이런 목록을 눈으로 확인할 것.
 *
 * `order` = 정리 순서(작을수록 먼저). 소유 관계를 거슬러 올라간다: 솔루션이
 * 배경보다 먼저(배경을 핀하고 있다), 조직은 라벨이라 맨 마지막.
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
  // 설치본은 빌드(계열)와 로봇 개체를 가리킨다 — 둘보다 먼저 지워야 409 · 422 가 안 난다.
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
    // `t-` = Rust 통합 스위트의 이름 공간(A10 #115 · `t-<suite>-<tag>-<8hex>`). 스위트는
    // 테스트 DB(`…_test`)에서 진입 때 자기 이름 공간을 회수하므로 개발 DB 에 `t-` 가
    // 보이면 하네스가 개발 DB 로 돌았던 것이다(#203 → B66). 나머지는 A10 이전 어휘.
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
      'api-org-', // #112 실서버 검증 스크립트
      'probe-form-',
    ],
  },
  { path: 'organizations', order: 90, nameField: 'name', prefixes: ['e2e-', 't-', 'test-support-'] },
];

/** 절대 지우지 않는다 — 지우면 다음 기동이 admin/admin 을 되살린다. */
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

/** 목록 전체를 페이지로 훑는다 (page_size 상한 100, page 는 0-based). */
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

  // 강제 삭제 경로가 실제로 있는지 먼저 확인한다. 없으면 아래 DELETE 가 전부
  // 404 로 조용히 실패하고 "정리했다"는 착각만 남는다.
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
  // 한 엔티티 안에서도 행끼리 가리킨다(에이전트 설치본 ← 그것을 쓰는 설치본 · 솔루션 ← 참조 솔루션).
  // 목록 순서는 그 관계를 모르므로, 막힌 행은 **한 바퀴 더** 돈다 — 가리키던 쪽이 먼저 지워지면
  // 두 번째에 풀린다. 두 바퀴에도 남으면 정말 경계 밖의 것이 잡고 있다.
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
        // 409 = 소유 경계 밖의 무언가가 막고 있다. 서버가 무엇인지 말해 준다.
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
