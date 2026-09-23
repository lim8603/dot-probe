/**
 * Client dependency vulnerability check: `npm audit` with an adjudication list applied.
 *
 * `npm audit` has no adjudication file like cargo's `audit.toml`. Without one, an
 * advisory judged not to apply to us forces one of two bad choices: roll a package
 * back for a reason that does not apply, or lower the threshold wholesale and hide
 * real Highs too. This script is the third way: exempt advisories one by one, by
 * name, with the rationale beside each.
 *
 * Usage:
 *   node deploy/audit-npm.mjs            # apply the list, fail if anything remains
 *   node deploy/audit-npm.mjs --raw      # print everything without exemptions (for triage)
 *
 * The human-readable rationale lives in
 * `.cowork/04_implementation/vulnerability_management.md` (current adjudication list).
 * Never add an entry here without adding it there: an exemption without a rationale
 * is just a blind spot for the next person.
 */

import { execSync } from 'node:child_process';
import { dirname, resolve, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CLIENT = join(REPO, 'client');
const RAW = process.argv.includes('--raw');

/** Lowest severity that fails the run. Lower grades are only logged. */
const FAIL_AT = ['high', 'critical'];

/**
 * Adjudication list: GHSA ID → rationale.
 * `review` is the re-review deadline. An exemption that becomes permanent is not a
 * judgement but forgetting.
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
  // npm audit exits non-zero when it finds vulnerabilities; that is normal, so the exit
  // code is not read as failure and only stdout is taken.
  // The command is a fixed string with no assembled arguments, so running it through a
  // shell opens no injection surface. (On Windows `npm` is a batch file, which node 24
  // refuses to run without a shell.)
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

/** Collects the GHSA IDs one vulnerability entry rests on. */
function advisoryIds(vuln, all, seen = new Set()) {
  const ids = [];
  for (const via of vuln.via ?? []) {
    if (typeof via === 'object') {
      const m = String(via.url ?? '').match(/GHSA-[\w-]+/);
      if (m) ids.push(m[0]);
    } else if (!seen.has(via) && all[via]) {
      // Propagated through another package: follow the root advisory.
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
