/**
 * 클라이언트 의존성 취약점 점검 — 판정 목록을 적용한 `npm audit` (B29, #129).
 *
 * `npm audit` 에는 cargo 의 `audit.toml` 같은 판정 파일이 없다. 그래서 "우리에게는
 * 해당하지 않는다"고 판정한 권고 하나 때문에 **적용되지도 않는 이유로 패키지를
 * 되돌리거나**, 임계값을 통째로 낮춰 **진짜 High 까지 가려 버리는** 두 가지 나쁜 길
 * 중 하나를 고르게 된다. 이 스크립트가 세 번째 길이다 — 권고를 **하나씩 이름으로**
 * 면제하고, 그 근거를 옆에 적는다.
 *
 * 실행:
 *   node deploy/audit-npm.mjs            # 판정 목록 적용, 남은 것이 있으면 실패
 *   node deploy/audit-npm.mjs --raw      # 면제 없이 전량 출력 (분류할 때)
 *
 * 사람이 읽는 근거는 `.cowork/04_implementation/vulnerability_management.md`
 * §현재 판정 목록에 있다. **여기에만 추가하고 거기 안 적으면 안 된다** —
 * 근거 없는 면제는 다음 사람에게 그냥 사각지대다.
 */

import { execSync } from 'node:child_process';
import { dirname, resolve, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CLIENT = join(REPO, 'client');
const RAW = process.argv.includes('--raw');

/** 실패로 올릴 최저 심각도. 아래 등급은 로그에만 남는다. */
const FAIL_AT = ['high', 'critical'];

/**
 * 판정 목록 — GHSA ID → 근거.
 * `review` 는 **재검토 기한**이다. 면제가 영구가 되면 그건 판정이 아니라 망각이다.
 */
const ADJUDICATED = {
  'GHSA-qwww-vcr4-c8h2': {
    advisory: 'React Router: RSC Mode CSRF Bypass Allows Action Execution Before 400 Response',
    verdict: '영향 없음 — 우리는 RSC 모드를 쓰지 않는다',
    reason:
      '이 권고는 React Router 의 React Server Components 모드에서만 성립한다. Probe 클라이언트는 ' +
      'Vite SPA 다 — 진입점(client/src/main.tsx)이 createRoot 한 벌이고 라우팅은 BrowserRouter + ' +
      'Routes(client/src/App.tsx)라, 서버 렌더링도 서버 액션도 경로 자체가 없다. ' +
      '수정본은 7.11.0 으로의 하향뿐이라, 성립하지 않는 이유로 라우터를 되돌리는 셈이 된다.',
    review: '2026-11-01',
  },
};

function npmAudit() {
  // npm audit 은 취약점을 찾으면 종료코드가 0 이 아니다 — 그것이 정상 동작이므로
  // 실패로 읽지 않고 stdout 만 취한다.
  // 인자를 조립하지 않는 고정 문자열이라 셸을 태워도 주입면이 없다.
  // (Windows 의 `npm` 은 배치 파일이라 node 24 가 셸 없이는 실행을 거부한다.)
  try {
    return JSON.parse(
      execSync('npm audit --json', {
        cwd: CLIENT,
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore'],
      })
    );
  } catch (e) {
    if (e.stdout) return JSON.parse(e.stdout);
    throw e;
  }
}

/** 한 취약점 항목이 근거로 삼는 GHSA ID 를 모은다. */
function advisoryIds(vuln, all, seen = new Set()) {
  const ids = [];
  for (const via of vuln.via ?? []) {
    if (typeof via === 'object') {
      const m = String(via.url ?? '').match(/GHSA-[\w-]+/);
      if (m) ids.push(m[0]);
    } else if (!seen.has(via) && all[via]) {
      // 다른 패키지를 거쳐 전파된 것 — 뿌리의 권고를 따라간다.
      seen.add(via);
      ids.push(...advisoryIds(all[via], all, seen));
    }
  }
  return ids;
}

const report = npmAudit();
const vulns = report.vulnerabilities ?? {};

const remaining = [];
const excused = [];

for (const [name, v] of Object.entries(vulns)) {
  const ids = [...new Set(advisoryIds(v, vulns))];
  const unexcused = ids.filter((id) => !ADJUDICATED[id]);
  const entry = { name, severity: v.severity, ids, unexcused };
  if (!RAW && ids.length > 0 && unexcused.length === 0) excused.push(entry);
  else remaining.push(entry);
}

if (excused.length) {
  console.log('― 판정으로 면제된 항목 ―');
  for (const e of excused) {
    for (const id of e.ids) {
      const a = ADJUDICATED[id];
      console.log(`  ${e.name} (${e.severity})  ${id}  → ${a.verdict}`);
      if (Date.parse(a.review) < Date.now()) {
        console.log(`    ⚠ 재검토 기한 지남 (${a.review}) — 아직 유효한 판정인지 다시 볼 것`);
      }
    }
  }
  console.log('');
}

const blocking = remaining.filter((r) => FAIL_AT.includes(r.severity));

if (remaining.length) {
  console.log('― 남은 항목 ―');
  for (const r of remaining) {
    const ids = (RAW ? r.ids : r.unexcused).join(', ');
    console.log(`  ${r.name} (${r.severity})  ${ids || '(권고 ID 미상)'}`);
  }
  console.log('');
}

const m = report.metadata?.vulnerabilities ?? {};
console.log(
  `npm audit 원본: ${JSON.stringify(m)} · 면제 ${excused.length} · 남음 ${remaining.length}` +
    ` (실패 기준 ${FAIL_AT.join('/')}: ${blocking.length})`
);

if (blocking.length) {
  console.error(`\n실패 — 분류되지 않은 ${FAIL_AT.join('/')} 권고 ${blocking.length}건.`);
  console.error('고치거나(npm audit fix), 근거를 적고 판정 목록에 올릴 것.');
  process.exit(1);
}
