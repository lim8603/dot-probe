import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import pixelmatch from 'pixelmatch';
import { PNG } from 'pngjs';

/**
 * Builds the album page from one run's folder: the shots, each shot's axe result and the clutter
 * count (`count.json`, written by `album/count.ts`). The page references the shots as `shots/<file>`,
 * the paths they are published under next to it.
 *
 * With `--before <run folder>` the page sets each screen against the same screen of that earlier
 * run, referenced as `before/<file>`, and shows the counts and the accessibility totals as before
 * and after. A screen whose shots differ by more than a few stray pixels is marked as changed, so
 * the reader can go to what moved; a screen the earlier run did not have shows the after side only.
 * `--summary <text file>`: its first line is the conclusion the reader confirms, each further line
 * one reason for it, all above the counts.
 *
 * Usage: `node album/build.ts <run folder> [title note] [--before <run folder>] [--summary <file>]`;
 * writes `<run folder>/index.html`.
 */

interface ShotResult {
  id: string;
  group: string;
  theme: 'light' | 'dark';
  path: string;
  misses: string[];
  violations: { id: string; impact: string | null; nodes: number }[];
}

interface Count {
  files: number;
  totals: Record<string, number>;
}

const args = process.argv.slice(2);
const option = (name: string): string | undefined => {
  const at = args.indexOf(name);
  if (at < 0) return undefined;
  const value = args[at + 1];
  if (!value) throw new Error(`${name} needs a value`);
  args.splice(at, 2);
  return value;
};
const beforeDir = option('--before');
const summaryFile = option('--summary');
const [dir, note = ''] = args;
if (!dir) throw new Error('usage: node album/build.ts <run folder> [title note] [--before <run folder>] [--summary <file>]');

/** Screen names as the console's own menu calls them. */
const NAMES: Record<string, string> = {
  fleet: '관제',
  'fleet-order-dialog': '관제 · 새 항목 추가',
  'fleet-robot-popup': '관제 · 로봇 팝업',
  'fleet-initial-pose': '관제 · 초기 위치 지정',
  'fleet-navigation': '관제 · 따라가기',
  'fleet-map-options': '관제 · 표시 옵션',
  'fleet-settings': '관제 · 관제 설정',
  'robot-screen-fleet': '로봇 옆 화면 · 관제',
  'robot-screen-popup': '로봇 옆 화면 · 로봇 팝업',
  'robot-screen-navigation': '로봇 옆 화면 · 따라가기',
  'robot-screen-menu': '로봇 옆 화면 · 길게 눌러 여는 메뉴',
  rules: '규칙',
  analysis: '분석',
  solutions: '솔루션 관리',
  'layout-editor': '레이아웃 편집기 · 읽기 전용',
  'layout-editor-edit': '레이아웃 편집기 · 편집',
  'solution-policies': '솔루션 · 정책 편집',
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
  'payload-tags': '주행 프로파일',
  protocols: '규약',
  'work-instructions': '작업지시서',
  'job-templates': '작업양식',
  backgrounds: '배경',
  'background-editor': '배경 편집기',
  'sw-packages': '소프트웨어',
  settings: '시스템 설정',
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

/**
 * Share of pixels that must differ before a screen counts as changed. Clock text, a cursor blink or
 * anti-aliasing move a few hundred pixels between two runs of the same code; a layout change moves
 * thousands.
 */
const CHANGED_RATIO = 0.002;

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);

function readRun(folder: string): { results: ShotResult[]; count: Count } {
  const results = readdirSync(folder)
    .filter((f) => f.endsWith('.json') && f !== 'count.json')
    .map((f) => JSON.parse(readFileSync(join(folder, f), 'utf8')) as ShotResult);
  const count = JSON.parse(readFileSync(join(folder, 'count.json'), 'utf8')) as Count;
  return { results, count };
}

const { results, count } = readRun(dir);
const before = beforeDir ? readRun(beforeDir) : null;
const summary = summaryFile
  ? readFileSync(summaryFile, 'utf8')
      .split(/\r?\n/)
      .map((line) => line.replace(/^\s*[-*]\s*/, '').trim())
      .filter(Boolean)
  : [];

const ids = [...new Set(results.map((r) => r.id))];
const find = (list: ShotResult[], id: string, theme: string) => list.find((r) => r.id === id && r.theme === theme);
const impacts = ['critical', 'serious', 'moderate', 'minor'];
const impactTotals = (list: ShotResult[]) =>
  Object.fromEntries(
    impacts.map((i) => [i, list.filter((r) => r.theme === 'light').flatMap((r) => r.violations).filter((v) => v.impact === i).reduce((n, v) => n + v.nodes, 0)]),
  );
const IMPACT_KO: Record<string, string> = { critical: '치명', serious: '심각', moderate: '보통', minor: '경미' };
const THEME_KO: Record<string, string> = { light: '라이트', dark: '다크' };
const THEMES = Object.keys(THEME_KO);

/** Share of differing pixels between the two runs' shots of one screen; null when one is missing or sizes differ. */
function diffRatio(id: string, theme: string): number | null {
  if (!beforeDir) return null;
  const a = join(beforeDir, `${id}-${theme}.png`);
  const b = join(dir, `${id}-${theme}.png`);
  if (!existsSync(a) || !existsSync(b)) return null;
  const pa = PNG.sync.read(readFileSync(a));
  const pb = PNG.sync.read(readFileSync(b));
  if (pa.width !== pb.width || pa.height !== pb.height) return null;
  const differing = pixelmatch(pa.data, pb.data, null, pa.width, pa.height, { threshold: 0.1 });
  return differing / (pa.width * pa.height);
}

/**
 * Each screen's difference in both themes. A change that shows in one theme only (a dark token,
 * say) is still a change, so a screen counts as changed when either theme moved.
 */
const diffs = new Map(ids.map((id) => [id, THEMES.map((theme) => ({ theme, ratio: diffRatio(id, theme) }))]));
const isNew = (id: string) => before !== null && !before.results.some((r) => r.id === id);
const changedThemes = (id: string) => diffs.get(id)!.filter((d) => (d.ratio ?? 0) > CHANGED_RATIO).map((d) => d.theme);
const changed = (id: string) => changedThemes(id).length > 0;

function axeLine(r: ShotResult | undefined): string {
  if (!r) return '<span class="muted">결과 없음</span>';
  if (r.violations.length === 0) return '<span class="ok">위반 없음</span>';
  return r.violations
    .map((v) => `<span class="pill ${v.impact ?? ''}">${esc(v.id)} ${v.nodes}</span>`)
    .join(' ');
}

function figure(src: string, id: string, caption: string): string {
  const name = esc(NAMES[id] ?? id);
  return `<figure class="shot"><button type="button" class="zoom" data-src="${src}" aria-label="${name} ${esc(caption)} 크게 보기"><img src="${src}" alt="${name} 화면 (${esc(caption)})" loading="lazy" width="1440" height="900"></button><figcaption>${esc(caption)}</figcaption></figure>`;
}

function badge(id: string): string {
  if (!before) return '';
  if (isNew(id)) return '<span class="tag new">기준선 뒤에 더한 화면</span>';
  const themes = diffs.get(id)!;
  const unknown = themes.filter((d) => d.ratio == null).map((d) => THEME_KO[d.theme]);
  if (unknown.length === themes.length) return '<span class="tag">비교 못 함</span>';
  if (changed(id)) {
    const largest = Math.max(...themes.map((d) => d.ratio ?? 0));
    const where = changedThemes(id).map((theme) => THEME_KO[theme]).join(' · ');
    return `<span class="tag changed">바뀜 ${(largest * 100).toFixed(1)}% · ${where}</span>`;
  }
  // One theme compared the same and the other could not be compared: not enough to say unchanged.
  if (unknown.length > 0) return `<span class="tag">비교 못 함 · ${unknown.join(' · ')}</span>`;
  return '<span class="tag">그대로</span>';
}

function card(id: string): string {
  const light = find(results, id, 'light');
  const dark = find(results, id, 'dark');
  const misses = [...new Set([...(light?.misses ?? []), ...(dark?.misses ?? [])])];
  const after = (theme: string) => `shots/${id}-${theme}.png`;
  const pairs =
    before && !isNew(id)
      ? ['light', 'dark']
          .map(
            (theme) =>
              `<div class="pair">${figure(`before/${id}-${theme}.png`, id, `전 · ${THEME_KO[theme]}`)}${figure(after(theme), id, `후 · ${THEME_KO[theme]}`)}</div>`,
          )
          .join('')
      : `<div class="pair">${figure(after('light'), id, THEME_KO.light)}${figure(after('dark'), id, THEME_KO.dark)}</div>`;
  const beforeLight = before ? find(before.results, id, 'light') : undefined;
  return `<article class="card" id="${id}">
  <header><h3>${esc(NAMES[id] ?? id)}</h3>${badge(id)}<code>${esc(light?.path ?? dark?.path ?? '')}</code></header>
  ${pairs}
  ${before && !isNew(id) ? `<p class="axe"><span class="label">접근성 전 (라이트)</span> ${axeLine(beforeLight)}</p>` : ''}
  <p class="axe"><span class="label">접근성${before ? ' 후' : ''} (라이트)</span> ${axeLine(light)}</p>
  ${misses.length ? `<p class="miss">찍기 전 단계를 못 찾음: ${misses.map(esc).join(' · ')}</p>` : ''}
</article>`;
}

/** A table row of one measure, with the earlier run and the change when there is one. */
function measureRow(name: string, now: number, was: number | undefined): string {
  if (was === undefined) return `<tr><td>${name}</td><td>${now}</td></tr>`;
  const delta = now - was;
  const sign = delta > 0 ? `+${delta}` : `${delta}`;
  return `<tr><td>${name}</td><td class="was">${was}</td><td>${now}</td><td class="${delta < 0 ? 'down' : delta > 0 ? 'up' : ''}">${delta === 0 ? '0' : sign}</td></tr>`;
}

const head = before ? '<tr><th></th><th>전</th><th>후</th><th>차이</th></tr>' : '';
const countTable = Object.entries(count.totals)
  .map(([k, v]) => measureRow(COUNT_NAMES[k] ?? k, v, before?.count.totals[k]))
  .join('');
const nowImpacts = impactTotals(results);
const wasImpacts = before ? impactTotals(before.results) : null;
const impactTable = impacts.map((i) => measureRow(`${IMPACT_KO[i]} (${i})`, nowImpacts[i], wasImpacts?.[i])).join('');

const sections = GROUPS.map(([group, title]) => {
  const inGroup = ids.filter((id) => results.find((r) => r.id === id)?.group === group);
  if (inGroup.length === 0) return '';
  return `<section><h2>${title} <span class="muted">${inGroup.length}</span></h2>${inGroup.map(card).join('\n')}</section>`;
}).join('\n');

const changedCount = ids.filter((id) => !isNew(id) && changed(id)).length;
const lead = before
  ? `${esc(note)} · 전 = ${esc(basename(beforeDir!))} · 후 = ${esc(basename(dir))} · 화면 ${ids.length}개(바뀜 ${changedCount} · 새 화면 ${ids.filter(isNew).length}) × 라이트 · 다크 · e2e 고정 시드`
  : `${esc(note)} · 화면 ${ids.length}개 × 라이트 · 다크 · 1440 × 900 · e2e 고정 시드`;
// The page carries a diagnosis, not a request to inspect: the summary's first line is the one
// conclusion the reader confirms, the rest are its reasons. Without a summary the shots are only
// evidence for a diagnosis given elsewhere.
const [conclusion, ...points] = summary;
const ask = conclusion
  ? `<strong>결론</strong> · ${esc(conclusion)}`
  : '<strong>근거 사진</strong> · 판단과 결론은 이 사진첩과 함께 전한 진단에 있습니다.';

const html = `<title>${before ? 'Probe 화면 전후 사진첩' : 'Probe 화면 사진첩'}</title>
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
.points { margin: 12px 0 0; padding-left: 20px; }
.points li { margin: 2px 0; }
.muted { color: var(--muted); font-weight: 400; }
.summary { display: grid; gap: 16px; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)); }
.box { background: var(--paper); padding: 16px; border-radius: 8px; min-width: 0; }
table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
th { font-size: 12px; font-weight: 500; color: var(--muted); text-align: right; padding: 0 0 4px 8px; }
td { padding: 4px 0; border-bottom: 1px solid var(--line); }
td + td { text-align: right; font-weight: 700; padding-left: 8px; }
td.was { color: var(--muted); font-weight: 400; }
td.down { color: var(--ok); }
td.up { color: var(--err); }
section { display: grid; gap: 16px; }
.card { background: var(--paper); border-radius: 8px; padding: 16px; display: grid; gap: 10px; min-width: 0; }
.card header { display: flex; gap: 12px; align-items: baseline; flex-wrap: wrap; }
.tag { font-size: 12px; padding: 0 8px; border-radius: 10px; background: var(--chip); color: var(--muted); }
.tag.changed { color: var(--primary); font-weight: 700; }
.tag.new { color: var(--warn); }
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
.nav a.changed { font-weight: 700; }
dialog { padding: 0; border: none; background: var(--bg); max-width: 96vw; max-height: 96vh; }
dialog img { display: block; max-width: 96vw; max-height: 92vh; }
dialog button { position: absolute; top: 8px; right: 8px; font: inherit; padding: 4px 12px; border-radius: 6px; border: 1px solid var(--line); background: var(--paper); color: var(--fg); cursor: pointer; }
@media (prefers-reduced-motion: reduce) { * { scroll-behavior: auto; } }
</style>
<main>
  <header>
    <h1>${before ? 'Probe 화면 전후 사진첩' : 'Probe 화면 사진첩'}</h1>
    <p class="lead">${lead}</p>
    <div class="ask"><p style="margin:0">${ask}</p>${points.length ? `<ul class="points">${points.map((s) => `<li>${esc(s)}</li>`).join('')}</ul>` : ''}</div>
  </header>
  <div class="summary">
    <div class="box"><h2>코드에서 센 것 <span class="muted">${before ? `${before.count.files} → ` : ''}${count.files} 파일</span></h2><table>${head}${countTable}</table></div>
    <div class="box"><h2>접근성 위반 <span class="muted">라이트 · 요소 수</span></h2><table>${head}${impactTable}</table></div>
  </div>
  <nav class="nav" aria-label="화면 바로 가기">${ids.map((id) => `<a href="#${id}"${changed(id) && !isNew(id) ? ' class="changed"' : ''}>${esc(NAMES[id] ?? id)}</a>`).join('')}</nav>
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
console.log(
  `${basename(dir)}/index.html · ${ids.length} screens · ${results.length} shots${before ? ` · against ${basename(beforeDir!)}: ${changedCount} changed` : ''}`,
);
