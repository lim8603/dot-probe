/**
 * SBOM generation (CycloneDX).
 *
 * One bill of materials per shipped artifact. Binaries that do not ship are left
 * out: `solution-serve-test` is a test-only binary that exists only with the
 * `test-support` feature, and `*-openapi` are code generators. Listing them would
 * declare as product something that is not.
 *
 * Usage:
 *   node deploy/generate-sbom.mjs            # write to sbom/
 *   node deploy/generate-sbom.mjs --out DIR  # choose the output directory
 *
 * Prerequisites: `cargo install --locked cargo-cyclonedx` · `npm ci` in client/
 *
 * The SBOM is a superset of what ships. Cargo's dependency resolution keeps crates
 * disabled by features in the graph (e.g. `sqlx-mysql` → `rsa`, while we enable only
 * postgres and sqlite), so parts that are never compiled appear in the list. That is
 * why vulnerability advisories are triaged rather than failed automatically; see
 * `.cowork/04_implementation/vulnerability_management.md` (triage).
 *
 * The target platform changes the result. The default is the host's target, so a
 * Windows run and a Linux run differ. The CI (Linux) output is authoritative; local
 * runs are for checking.
 */

import { execFileSync } from 'node:child_process';
import { mkdirSync, readdirSync, renameSync, rmSync, existsSync, writeFileSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '..');

const outIdx = process.argv.indexOf('--out');
const OUT = resolve(REPO, outIdx !== -1 ? process.argv[outIdx + 1] : 'sbom');

// The CycloneDX spec version differs between the two sides because the tools cap
// differently: cargo-cyclonedx tops out at 1.5 and cyclonedx-npm emits 1.6.
// Matching the lower one would only age the client SBOM for no gain, so each uses its
// maximum and the difference is recorded here (minor versions are additive, so
// consumers read both). See ADR-040.
const SPEC_RUST = '1.5';
const SPEC_NPM = '1.6';

/** Shipped Rust binaries; SBOMs for any other artifact are discarded. */
const SHIPPED_BINARIES = [
  'solution-serve',
  'solution-migrate',
  'fleet-serve',
  'robot-serve',
  'order-sim-serve',
  'agent-serve',
];

function run(cmd, args, cwd) {
  return execFileSync(cmd, args, { cwd, stdio: ['ignore', 'pipe', 'inherit'], encoding: 'utf8' });
}

/** Runs a JS entry point with node itself — no shell and no platform wrapper (.cmd). */
function runNode(script, args, cwd) {
  return run(process.execPath, [script, ...args], cwd);
}

function hostTarget() {
  const out = run('rustc', ['-vV']);
  return (out.match(/^host:\s*(.+)$/m) ?? [, 'unknown'])[1].trim();
}

// ── Rust ────────────────────────────────────────────────────────────────
// cargo-cyclonedx drops a file next to each manifest. Generate everything in one
// workspace pass, then keep only the shipped list and delete the rest.
function generateRust(target) {
  console.log(`[rust] cargo-cyclonedx (spec ${SPEC_RUST}, target ${target})`);
  run('cargo', [
    'cyclonedx',
    '--format', 'json',
    '--spec-version', SPEC_RUST,
    '--all',
    '--describe', 'binaries',
    '--quiet',
  ], REPO);

  const produced = [];
  const walk = (dir) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      if (e.name === 'target' || e.name === 'node_modules' || e.name === '.git') continue;
      const p = join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.name.endsWith('.cdx.json')) produced.push(p);
    }
  };
  walk(REPO);

  const kept = [];
  for (const p of produced) {
    const bin = p.split(/[\\/]/).pop().replace(/_bin\.cdx\.json$/, '');
    if (SHIPPED_BINARIES.includes(bin)) {
      const dest = join(OUT, `${bin}.cdx.json`);
      renameSync(p, dest);
      kept.push(bin);
    } else {
      rmSync(p);
    }
  }

  const missing = SHIPPED_BINARIES.filter((b) => !kept.includes(b));
  if (missing.length) {
    throw new Error(
      `출하 목록에 있는 바이너리의 부품표가 생성되지 않았다: ${missing.join(', ')}\n` +
        `이름이 바뀌었거나 크레이트가 사라졌다면 SHIPPED_BINARIES 를 함께 고칠 것.`
    );
  }
  console.log(`[rust] ${kept.length}개 생성 · 출하 대상 아님 ${produced.length - kept.length}개 폐기`);
  return kept;
}

// ── Client ──────────────────────────────────────────────────────────────
// Only `dependencies` reach the browser. `--omit dev` drops build and test tools:
// vite, eslint and playwright never reach the customer.
//
// The tool is pinned as a client devDependency rather than fetched ad hoc with
// `npx`. If the SBOM shifted with the generator's version, the cause of a difference
// between two SBOMs could not be told.
function generateClient(specVersion) {
  const CLIENT = join(REPO, 'client');
  const cli = join(CLIENT, 'node_modules', '@cyclonedx', 'cyclonedx-npm', 'bin', 'cyclonedx-npm-cli.js');
  if (!existsSync(cli)) {
    throw new Error(`@cyclonedx/cyclonedx-npm 이 설치돼 있지 않다. client/ 에서 \`npm ci\` 를 먼저 실행할 것.`);
  }
  console.log('[client] @cyclonedx/cyclonedx-npm');
  const dest = join(OUT, 'client.cdx.json');
  runNode(cli, [
    '--omit', 'dev',
    '--spec-version', specVersion,
    '--output-format', 'JSON',
    '--output-file', dest,
  ], CLIENT);
  return dest;
}

// ── Main ────────────────────────────────────────────────────────────────
if (existsSync(OUT)) rmSync(OUT, { recursive: true });
mkdirSync(OUT, { recursive: true });

const target = hostTarget();
const rustBoms = generateRust(target);
generateClient(SPEC_NPM);

// Record the conditions the SBOM was made under. Without them, a later change in the
// list cannot be attributed.
writeFileSync(
  join(OUT, 'README.md'),
  [
    '# SBOM — Probe',
    '',
    '`node deploy/generate-sbom.mjs` 산출물. **커밋하지 않는다**(의존성이 바뀔 때마다',
    '전량 재작성되므로 diff 가 의미를 잃는다) — 정본은 CI 가 릴리즈마다 만드는 아티팩트다.',
    '',
    `- 형식: CycloneDX JSON — Rust ${SPEC_RUST} · 클라이언트 ${SPEC_NPM} (도구 상한 차이, ADR-040)`,
    `- Rust 대상 플랫폼: \`${target}\``,
    `- 출하 바이너리: ${rustBoms.join(' · ')}`,
    '- 클라이언트: 런타임 의존성만 (`--omit dev`)',
    '',
    '범위와 한계는 `.cowork/04_implementation/vulnerability_management.md` 를 따른다.',
    '',
  ].join('\n')
);

console.log(`\n완료 → ${OUT}`);
for (const f of readdirSync(OUT)) console.log(`  ${f}`);
