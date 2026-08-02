/**
 * SBOM 생성 — CycloneDX (B29 슬라이스 1, #129).
 *
 * 출하되는 산출물마다 부품표를 하나씩 만든다. **출하되지 않는 바이너리는 뺀다** —
 * `solution-serve-test` 는 `test-support` feature 로만 서는 테스트 전용이고
 * (#113), `*-openapi` 는 코드젠 도구다. 부품표에 넣으면 제품이 아닌 것을
 * 제품이라고 신고하는 셈이 된다.
 *
 * 실행:
 *   node deploy/generate-sbom.mjs            # sbom/ 에 생성
 *   node deploy/generate-sbom.mjs --out DIR  # 출력 위치 지정
 *
 * 선행 조건: `cargo install --locked cargo-cyclonedx` · client `npm ci`
 *
 * ⚠ **부품표는 출하물의 상위집합이다.** cargo 의 의존성 해석은 feature 로 꺼진
 * 크레이트도 그래프에 남기므로(예: `sqlx-mysql` → `rsa` — 우리는 postgres·sqlite
 * 만 켠다) 컴파일되지 않는 부품이 목록에 들어온다. 이것이 취약점 권고를 자동으로
 * 실패 처리하지 않고 **분류 단계를 두는 이유**다 —
 * `.cowork/04_implementation/vulnerability_management.md` §분류.
 *
 * ⚠ **대상 플랫폼이 결과를 바꾼다.** 기본값은 실행 호스트의 타깃이라
 * Windows 에서 만든 것과 Linux 에서 만든 것이 다르다. **정본은 CI(Linux)** 가
 * 만든 것이고, 로컬 실행은 확인용이다.
 */

import { execFileSync } from 'node:child_process';
import { mkdirSync, readdirSync, renameSync, rmSync, existsSync, writeFileSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '..');

const outIdx = process.argv.indexOf('--out');
const OUT = resolve(REPO, outIdx !== -1 ? process.argv[outIdx + 1] : 'sbom');

// CycloneDX 스펙 버전이 두 축에서 다르다 — **도구 상한이 다르기 때문**이다.
// cargo-cyclonedx 는 1.5 가 최고이고 cyclonedx-npm 은 1.6 을 낸다. 낮은 쪽으로
// 맞추면 얻는 것 없이 클라 부품표만 낡게 만드는 셈이라, 각자 최고를 쓰고 이 차이를
// 적어 둔다(마이너 버전은 가산적이라 소비 도구는 양쪽을 다 읽는다). — ADR-040
const SPEC_RUST = '1.5';
const SPEC_NPM = '1.6';

/** 출하되는 Rust 바이너리 — 이 목록에 없는 산출물의 부품표는 버린다. */
const SHIPPED_BINARIES = [
  'solution-serve',
  'solution-migrate',
  'fleet-serve',
  'robot-serve',
  'order-sim-serve',
];

function run(cmd, args, cwd) {
  return execFileSync(cmd, args, { cwd, stdio: ['ignore', 'pipe', 'inherit'], encoding: 'utf8' });
}

/** node 자신으로 JS 진입점을 직접 실행한다 — 셸도, 플랫폼별 래퍼(.cmd)도 타지 않는다. */
function runNode(script, args, cwd) {
  return run(process.execPath, [script, ...args], cwd);
}

function hostTarget() {
  const out = run('rustc', ['-vV']);
  return (out.match(/^host:\s*(.+)$/m) ?? [, 'unknown'])[1].trim();
}

// ── Rust ────────────────────────────────────────────────────────────────
// cargo-cyclonedx 는 각 매니페스트 **옆에** 파일을 떨어뜨린다. 워크스페이스를
// 한 번 훑어 전부 만든 뒤, 출하 목록만 거두고 나머지는 지운다.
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
// 브라우저로 나가는 것은 `dependencies` 뿐이다. `--omit dev` 로 빌드·테스트
// 도구를 뺀다 — vite·eslint·playwright 는 고객 손에 가지 않는다.
//
// 도구는 `npx` 로 그때그때 받지 않고 client 의 devDependency 로 **버전을 고정**한다.
// 부품표가 생성 도구 버전에 따라 흔들리면 두 부품표의 차이가 무엇 때문인지 알 수 없다.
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

// 어떤 조건에서 만든 부품표인지 함께 남긴다. 부품표만 있고 생성 조건이 없으면
// 나중에 목록이 달라졌을 때 무엇이 바뀐 것인지 판정할 수 없다.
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
