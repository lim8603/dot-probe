import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';

/**
 * Builds the album page from one run's folder: the shots, each shot's axe result and the clutter
 * count (`count.json`, written by `album/count.ts`). The page references the shots as `shots/<file>`,
 * the paths they are published under next to it.
 *
 * Usage: `node album/build.ts <run folder> [title note]`; writes `<run folder>/index.html`.
 */

interface ShotResult {
  id: string;
  group: string;
  theme: 'light' | 'dark';
  path: string;
  misses: string[];
  violations: { id: string; impact: string | null; nodes: number }[];
}

const dir = process.argv[2];
if (!dir) throw new Error('usage: node album/build.ts <run folder>');

/** Screen names as the console's own menu calls them. */
const NAMES: Record<string, string> = {
  fleet: '관제',
  'fleet-order-dialog': '관제 · 새 항목 추가',
  rules: '규칙',
  analysis: '분석',
  solutions: '솔루션 관리',
  'layout-editor': '레이아웃 편집기',
  'sim-orders': '시뮬레이션 · 주문',
  'sim-robots': '시뮬레이션 · 로봇',
  'sim-environment': '시뮬레이션 · 환경',
  organizations: '조직',
  'organizations-add': '조직 · 추가',
  users: '사용자',
  'users-add': '사용자 · 추가',
  robots: '로봇',
  'robots-add': '로봇 모델 · 추가',
  equipments: '설비',
  'equipments-add': '설비 타입 · 추가',
  payloads: '운반물',
  'payload-tags': '운반물 태그',
  protocols: '규약',
  'work-instructions': '작업지시서',
  'job-templates': '작업양식',
  backgrounds: '배경',
  'sw-packages': '소프트웨어',
  settings: '설정',
  login: '로그인',
};

const GROUPS: [string, string][] = [
  ['fleet', '관제 화면'],
  ['solution', '솔루션'],
  ['master', '기준정보 (목록 · 상세 · 추가)'],
  ['simulation', '시뮬레이션'],
  ['other', '그 밖의 화면'],
];

const COUNT_NAMES: Record<string, string> = {
  borderAll: '사방 테두리 (border)',
  borderSide: '한 면 테두리 (borderTop 등)',
  greyPanel: '회색 판 (bgSubtle · action.hover)',
  chip: '칩 (Chip)',
  fontSizeLiteral: '토큰 밖 글자 크기',
  colorLiteral: '토큰 밖 색 (hex · rgba)',
  iconDirectImport: '아이콘 직접 임포트',
};

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);

const results: ShotResult[] = readdirSync(dir)
  .filter((f) => f.endsWith('.json') && f !== 'count.json')
  .map((f) => JSON.parse(readFileSync(join(dir, f), 'utf8')) as ShotResult);
const count = JSON.parse(readFileSync(join(dir, 'count.json'), 'utf8')) as {
  files: number;
  totals: Record<string, number>;
};
const note = process.argv[3] ?? '';

const ids = [...new Set(results.map((r) => r.id))];
const byId = (id: string, theme: string) => results.find((r) => r.id === id && r.theme === theme);
const impacts = ['critical', 'serious', 'moderate', 'minor'];
const impactTotals = Object.fromEntries(
  impacts.map((i) => [i, results.filter((r) => r.theme === 'light').flatMap((r) => r.violations).filter((v) => v.impact === i).reduce((n, v) => n + v.nodes, 0)]),
);
const IMPACT_KO: Record<string, string> = { critical: '치명', serious: '심각', moderate: '보통', minor: '경미' };

function axeLine(r: ShotResult | undefined): string {
  if (!r) return '<span class="muted">결과 없음</span>';
  if (r.violations.length === 0) return '<span class="ok">위반 없음</span>';
  return r.violations
    .map((v) => `<span class="pill ${v.impact ?? ''}">${esc(v.id)} ${v.nodes}</span>`)
    .join(' ');
}

function card(id: string): string {
  const light = byId(id, 'light');
  const dark = byId(id, 'dark');
  const misses = [...new Set([...(light?.misses ?? []), ...(dark?.misses ?? [])])];
  const img = (theme: string) =>
    `<figure class="shot ${theme}"><button type="button" class="zoom" data-src="shots/${id}-${theme}.png" aria-label="${esc(NAMES[id] ?? id)} ${theme === 'light' ? '라이트' : '다크'} 크게 보기"><img src="shots/${id}-${theme}.png" alt="${esc(NAMES[id] ?? id)} 화면 (${theme === 'light' ? '라이트' : '다크'})" loading="lazy" width="1440" height="900"></button><figcaption>${theme === 'light' ? '라이트' : '다크'}</figcaption></figure>`;
  return `<article class="card" id="${id}">
  <header><h3>${esc(NAMES[id] ?? id)}</h3><code>${esc(light?.path ?? dark?.path ?? '')}</code></header>
  <div class="pair">${img('light')}${img('dark')}</div>
  <p class="axe"><span class="label">접근성 (라이트)</span> ${axeLine(light)}</p>
  ${misses.length ? `<p class="miss">찍기 전 단계를 못 찾음: ${misses.map(esc).join(' · ')}</p>` : ''}
</article>`;
}

const sections = GROUPS.map(([group, title]) => {
  const inGroup = ids.filter((id) => results.find((r) => r.id === id)?.group === group);
  if (inGroup.length === 0) return '';
  return `<section><h2>${title} <span class="muted">${inGroup.length}</span></h2>${inGroup.map(card).join('\n')}</section>`;
}).join('\n');

const html = `<title>Probe 화면 사진첩</title>
<meta name="claude:viewport-fit-sides" content="cover">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Noto+Sans+KR:wght@400;500;700&display=swap">
<style>
/* Layout: one reading column of screen cards, light and dark side by side, summary first. */
:root {
  --bg: #F5F5F5; --paper: #FFFFFF; --fg: #212121; --muted: #666666; --line: #E0E0E0;
  --primary: #1565C0; --ok: #2E7D32; --warn: #A84E00; --err: #C62828; --chip: #ECEFF1;
  --sans: "Pretendard Variable", Pretendard, "Noto Sans KR", "Malgun Gothic", Roboto, Arial, sans-serif;
  --mono: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}
@media (prefers-color-scheme: dark) { :root:not([data-theme="light"]) {
  --bg: #121212; --paper: #1E1E1E; --fg: #F5F5F5; --muted: #9E9E9E; --line: #333333;
  --primary: #42A5F5; --ok: #66BB6A; --warn: #FFB74D; --err: #FF7B72; --chip: #333333; color-scheme: dark } }
:root[data-theme="dark"] {
  --bg: #121212; --paper: #1E1E1E; --fg: #F5F5F5; --muted: #9E9E9E; --line: #333333;
  --primary: #42A5F5; --ok: #66BB6A; --warn: #FFB74D; --err: #FF7B72; --chip: #333333; color-scheme: dark }
body { background: var(--bg); color: var(--fg); font-family: var(--sans); font-size: 14px; line-height: 1.6; }
main { max-width: 1240px; margin: 0 auto; padding-block: 32px 64px;
  padding-left: max(16px, env(safe-area-inset-left, 0px)); padding-right: max(16px, env(safe-area-inset-right, 0px));
  display: grid; gap: 32px; }
h1 { font-size: 24px; margin: 0; text-wrap: balance; }
h2 { font-size: 18px; margin: 0 0 12px; }
h3 { font-size: 15px; margin: 0; }
.lead { margin: 4px 0 0; color: var(--muted); }
.ask { margin: 16px 0 0; padding: 12px 16px; background: var(--paper); border-left: 3px solid var(--primary); }
.muted { color: var(--muted); font-weight: 400; }
.summary { display: grid; gap: 16px; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)); }
.box { background: var(--paper); padding: 16px; border-radius: 8px; min-width: 0; }
table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
td { padding: 4px 0; border-bottom: 1px solid var(--line); }
td:last-child { text-align: right; font-weight: 700; }
section { display: grid; gap: 16px; }
.card { background: var(--paper); border-radius: 8px; padding: 16px; display: grid; gap: 10px; min-width: 0; }
.card header { display: flex; gap: 12px; align-items: baseline; flex-wrap: wrap; }
code { font-family: var(--mono); font-size: 12px; color: var(--muted); }
.pair { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
@media (max-width: 720px) { .pair { grid-template-columns: 1fr; } }
.shot { margin: 0; min-width: 0; }
.shot figcaption { font-size: 12px; color: var(--muted); }
.zoom { display: block; padding: 0; border: 1px solid var(--line); border-radius: 4px; background: none; cursor: zoom-in; width: 100%; }
.zoom img { display: block; width: 100%; height: auto; border-radius: 4px; }
.zoom:focus-visible { outline: 2px solid var(--primary); outline-offset: 2px; }
.axe, .miss { margin: 0; font-size: 13px; }
.label { color: var(--muted); margin-right: 6px; }
.pill { display: inline-block; padding: 0 8px; border-radius: 10px; background: var(--chip); font-family: var(--mono); font-size: 12px; margin: 2px 0; }
.pill.critical, .pill.serious { color: var(--err); }
.pill.moderate { color: var(--warn); }
.ok { color: var(--ok); }
.miss { color: var(--warn); }
.nav { display: flex; flex-wrap: wrap; gap: 6px 12px; font-size: 13px; }
.nav a { color: var(--primary); text-decoration: none; }
dialog { padding: 0; border: none; background: var(--bg); max-width: 96vw; max-height: 96vh; }
dialog img { display: block; max-width: 96vw; max-height: 92vh; }
dialog button { position: absolute; top: 8px; right: 8px; font: inherit; padding: 4px 12px; border-radius: 6px; border: 1px solid var(--line); background: var(--paper); color: var(--fg); cursor: pointer; }
@media (prefers-reduced-motion: reduce) { * { scroll-behavior: auto; } }
</style>
<main>
  <header>
    <h1>Probe 화면 사진첩</h1>
    <p class="lead">${esc(note)} · 화면 ${ids.length}개 × 라이트 · 다크 · 1440 × 900 · e2e 고정 시드</p>
    <p class="ask"><strong>봐 주실 것</strong> · 어느 화면 유형(관제 · 기준정보 · 다이얼로그)부터 고칠지 순서를 정해 주시고, 눈에 걸리는 것을 항목으로 모아 주세요. 고친 뒤에는 같은 자리를 다시 찍어 전후를 나란히 보여 드립니다.</p>
  </header>
  <div class="summary">
    <div class="box"><h2>코드에서 센 것 <span class="muted">${count.files} 파일</span></h2><table>${Object.entries(count.totals)
      .map(([k, v]) => `<tr><td>${COUNT_NAMES[k] ?? k}</td><td>${v}</td></tr>`)
      .join('')}</table></div>
    <div class="box"><h2>접근성 위반 <span class="muted">라이트 · 요소 수</span></h2><table>${impacts
      .map((i) => `<tr><td>${IMPACT_KO[i]} (${i})</td><td>${impactTotals[i]}</td></tr>`)
      .join('')}</table></div>
  </div>
  <nav class="nav" aria-label="화면 바로 가기">${ids.map((id) => `<a href="#${id}">${esc(NAMES[id] ?? id)}</a>`).join('')}</nav>
${sections}
</main>
<dialog id="viewer"><button type="button" id="close">닫기</button><img id="big" alt=""></dialog>
<script>
const viewer = document.getElementById('viewer');
const big = document.getElementById('big');
document.addEventListener('click', (e) => {
  const z = e.target.closest('.zoom');
  if (!z) return;
  big.src = z.dataset.src;
  big.alt = z.getAttribute('aria-label');
  viewer.showModal();
});
document.getElementById('close').addEventListener('click', () => viewer.close());
viewer.addEventListener('click', (e) => { if (e.target === viewer) viewer.close(); });
</script>
`;

writeFileSync(join(dir, 'index.html'), html);
console.log(`${basename(dir)}/index.html · ${ids.length} screens · ${results.length} shots`);
