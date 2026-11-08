/**
 * Opt-in frame measurement for drills: how fast the console draws while the fleet stream runs.
 *
 * Turned on per tab with `?perf` in the URL (`?perf=0` turns it off again); while off, every hook
 * here is a no-op. It runs in the Vite dev server and in a production build alike, so the two can
 * be compared on the same drill. Samples roll up per second into rows; a corner panel shows the
 * last second and saves the whole run as JSON.
 *
 * What one stream frame costs is split into `parse` (JSON parse and runtime guard), `apply`
 * (reducer, React render and commit, and the effects that move map features — React flushes the
 * store update in a microtask queued during `dispatch`, so a microtask queued after it sees the
 * end) and `map` (OpenLayers composing the canvas, measured between the map's `precompose` and
 * `postcompose`).
 */
import type OlMap from 'ol/Map';
import { unByKey } from 'ol/Observable';
import i18n from '../../i18n';

const STORAGE_KEY = 'probe.perf';
/** A rAF interval above this counts as a slow frame (three frames dropped at 60 Hz). */
const SLOW_FRAME_MS = 50;
/** Slow interactions are listed one by one above this (input to next paint). */
const SLOW_INTERACTION_MS = 100;
const MAX_SLOW_INTERACTIONS = 200;
const TOP_SCRIPTS = 15;

function readFlag(): boolean {
  try {
    const param = new URLSearchParams(window.location.search).get('perf');
    if (param !== null) {
      const on = param !== '0';
      sessionStorage.setItem(STORAGE_KEY, on ? '1' : '0');
      return on;
    }
    return sessionStorage.getItem(STORAGE_KEY) === '1';
  } catch {
    return false;
  }
}

/** Whether this tab measures. Read once: the flag is meant to be set before the page loads. */
export const perfEnabled: boolean = typeof window !== 'undefined' && readFlag();

/** Nearest-rank summary of one sample set, rounded to 0.1 ms. */
export interface Stat {
  n: number;
  p50: number;
  p95: number;
  max: number;
  sum: number;
}

const round1 = (v: number) => Math.round(v * 10) / 10;

export function stat(samples: readonly number[]): Stat | null {
  if (samples.length === 0) return null;
  const sorted = [...samples].sort((a, b) => a - b);
  const at = (q: number) =>
    sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil(q * sorted.length) - 1))];
  let sum = 0;
  for (const v of sorted) sum += v;
  return {
    n: sorted.length,
    p50: round1(at(0.5)),
    p95: round1(at(0.95)),
    max: round1(sorted[sorted.length - 1]),
    sum: round1(sum),
  };
}

/** Raw samples of one second, in ms except `wsBytes`. */
export interface Bucket {
  frames: number[];
  longTasks: number[];
  loafBlocking: number[];
  wsBytes: number[];
  wsGaps: number[];
  parse: number[];
  apply: number[];
  map: number[];
  interactions: number[];
  robots: number;
}

export function emptyBucket(): Bucket {
  return {
    frames: [],
    longTasks: [],
    loafBlocking: [],
    wsBytes: [],
    wsGaps: [],
    parse: [],
    apply: [],
    map: [],
    interactions: [],
    robots: 0,
  };
}

/** One second of the run. `fps` is the count of animation frames the browser actually ran. */
export interface Row {
  t: number;
  wallMs: number;
  robots: number;
  fps: number;
  frame: Stat | null;
  slowFrames: number;
  longTask: Stat | null;
  loafBlocking: Stat | null;
  wsFrames: number;
  wsKb: number;
  wsGap: Stat | null;
  parse: Stat | null;
  apply: Stat | null;
  map: Stat | null;
  interaction: Stat | null;
  heapMb: number | null;
}

export function rollUp(t: number, wallMs: number, b: Bucket, heapMb: number | null): Row {
  let bytes = 0;
  for (const v of b.wsBytes) bytes += v;
  return {
    t,
    wallMs,
    robots: b.robots,
    fps: b.frames.length,
    frame: stat(b.frames),
    slowFrames: b.frames.filter((v) => v > SLOW_FRAME_MS).length,
    longTask: stat(b.longTasks),
    loafBlocking: stat(b.loafBlocking),
    wsFrames: b.wsBytes.length,
    wsKb: round1(bytes / 1024),
    wsGap: stat(b.wsGaps),
    parse: stat(b.parse),
    apply: stat(b.apply),
    map: stat(b.map),
    interaction: stat(b.interactions),
    heapMb,
  };
}

// Long Animation Frames and Event Timing entries are newer than the bundled DOM types.
interface LoafScript {
  invoker?: string;
  sourceURL?: string;
  sourceFunctionName?: string;
  sourceCharPosition?: number;
  duration: number;
}
interface LoafEntry extends PerformanceEntry {
  blockingDuration?: number;
  scripts?: LoafScript[];
}
interface EventEntry extends PerformanceEntry {
  interactionId?: number;
  processingStart: number;
  processingEnd: number;
}

interface SlowInteraction {
  t: number;
  name: string;
  durationMs: number;
  inputDelayMs: number;
  processingMs: number;
}

type RunSeries = 'frames' | 'longTasks' | 'parse' | 'apply' | 'map' | 'interactions';

interface Run {
  originPerf: number;
  originWall: number;
  second: number;
  bucket: Bucket;
  rows: Row[];
  /** Whole-run samples behind the summary; the rows keep only per-second stats. */
  all: Record<RunSeries, number[]>;
  scripts: Map<string, { ms: number; n: number }>;
  slowInteractions: SlowInteraction[];
  lastWsAt: number | null;
}

let run: Run | null = null;
let panelText: HTMLPreElement | null = null;

function newRun(): Run {
  return {
    originPerf: performance.now(),
    originWall: Date.now(),
    second: 0,
    bucket: emptyBucket(),
    rows: [],
    all: { frames: [], longTasks: [], parse: [], apply: [], map: [], interactions: [] },
    scripts: new Map(),
    slowInteractions: [],
    lastWsAt: null,
  };
}

/** Chrome-only heap size; null elsewhere. */
function heapMb(): number | null {
  const memory = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory;
  return memory ? round1(memory.usedJSHeapSize / 1048576) : null;
}

/** The bucket for `now`, closing finished seconds first (a second with no samples leaves no row). */
function bucketAt(now: number): Bucket | null {
  if (!run) return null;
  const second = Math.floor((now - run.originPerf) / 1000);
  if (second > run.second) {
    const b = run.bucket;
    if (b.frames.length + b.wsBytes.length + b.longTasks.length + b.map.length > 0) {
      run.rows.push(rollUp(run.second, run.originWall + run.second * 1000, b, heapMb()));
      paint();
    }
    run.second = second;
    run.bucket = emptyBucket();
  }
  return run.bucket;
}

function push(series: RunSeries, bucket: Bucket, value: number) {
  bucket[series].push(value);
  run?.all[series].push(value);
}

/**
 * Records one fleet stream frame: `started` before `JSON.parse`, `parsed` right before `dispatch`.
 *
 * Call it right after `dispatch`: the apply time is taken in a microtask queued now, which runs
 * after the one React queued for the store update.
 */
export function recordWsFrame(bytes: number, started: number, parsed: number, robots: number): void {
  if (!run) return;
  const bucket = bucketAt(started);
  if (!bucket) return;
  bucket.wsBytes.push(bytes);
  bucket.robots = robots;
  if (run.lastWsAt !== null) bucket.wsGaps.push(started - run.lastWsAt);
  run.lastWsAt = started;
  push('parse', bucket, parsed - started);
  queueMicrotask(() => {
    const now = performance.now();
    const b = bucketAt(now);
    if (b) push('apply', b, now - parsed);
  });
}

/** Times each map composition; returns the detach function (a no-op when not measuring). */
export function attachMapPerf(map: OlMap): () => void {
  if (!perfEnabled) return () => {};
  let composing: number | null = null;
  const keys = [
    map.on('precompose', () => {
      composing = performance.now();
    }),
    map.on('postcompose', () => {
      if (composing === null) return;
      const now = performance.now();
      const b = bucketAt(now);
      if (b) push('map', b, now - composing);
      composing = null;
    }),
  ];
  return () => unByKey(keys);
}

/** Observes one entry type if this browser has it; an unknown type is skipped, not an error. */
function observe(
  type: string,
  handle: (entry: PerformanceEntry) => void,
  extra?: Record<string, unknown>,
): void {
  if (!PerformanceObserver.supportedEntryTypes?.includes(type)) return;
  new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) handle(entry);
  }).observe({ type, ...extra } as PerformanceObserverInit);
}

function scriptKey(s: LoafScript): string {
  const file = s.sourceURL ? (s.sourceURL.split('/').pop() ?? '').split('?')[0] : '';
  return `${s.invoker ?? '?'} | ${s.sourceFunctionName || '(anonymous)'} | ${file}:${s.sourceCharPosition ?? -1}`;
}

const buildName = () => (import.meta.env.DEV ? 'dev' : 'prod');

/** The whole run as a plain object; this is what the panel saves. */
export function report() {
  if (!run) return null;
  const scripts = [...run.scripts.entries()]
    .sort((a, b) => b[1].ms - a[1].ms)
    .slice(0, TOP_SCRIPTS)
    .map(([key, v]) => ({ key, ms: round1(v.ms), n: v.n }));
  return {
    meta: {
      build: buildName(),
      // The app root is wrapped in StrictMode; only the dev build double-renders under it.
      strictModeDoubleRender: import.meta.env.DEV,
      startedAt: new Date(run.originWall).toISOString(),
      savedAt: new Date().toISOString(),
      userAgent: navigator.userAgent,
      cores: navigator.hardwareConcurrency,
      devicePixelRatio: window.devicePixelRatio,
      viewport: [window.innerWidth, window.innerHeight],
      slowFrameMs: SLOW_FRAME_MS,
    },
    summary: {
      seconds: run.rows.length,
      fps: stat(run.rows.map((r) => r.fps)),
      frame: stat(run.all.frames),
      slowFrames: run.all.frames.filter((v) => v > SLOW_FRAME_MS).length,
      longTask: stat(run.all.longTasks),
      parse: stat(run.all.parse),
      apply: stat(run.all.apply),
      map: stat(run.all.map),
      interaction: stat(run.all.interactions),
    },
    topScripts: scripts,
    slowInteractions: run.slowInteractions,
    rows: run.rows,
  };
}

/** Starts a fresh window (e.g. when order-sim starts) without reloading the page. */
export function resetRun(): void {
  if (!perfEnabled) return;
  run = newRun();
  paint();
}

function save(): void {
  const data = report();
  if (!data) return;
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '').replace('T', '-');
  const blob = new Blob([JSON.stringify(data, null, 1)], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = `probe-perf-${data.meta.build}-${stamp}.json`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

const fmt = (s: Stat | null, pick: 'p50' | 'p95' | 'max') => (s ? s[pick].toFixed(1) : '-');

/** Writes the last finished second into the panel. Plain DOM, so the panel adds no React work. */
function paint(): void {
  if (!panelText || !run) return;
  const r = run.rows[run.rows.length - 1];
  if (!r) {
    panelText.textContent = `perf ${buildName()} · 0 s`;
    return;
  }
  panelText.textContent = [
    `perf ${buildName()} · ${run.rows.length} s · robots ${r.robots} · heap ${r.heapMb ?? '-'} MB`,
    `fps ${r.fps} · frame p95 ${fmt(r.frame, 'p95')} max ${fmt(r.frame, 'max')} · >${SLOW_FRAME_MS}ms ${r.slowFrames}`,
    `long ${r.longTask?.n ?? 0} / ${r.longTask?.sum.toFixed(0) ?? 0} ms · ws ${r.wsFrames}/s ${r.wsKb} KB`,
    `parse ${fmt(r.parse, 'p50')}/${fmt(r.parse, 'max')} · apply ${fmt(r.apply, 'p50')}/${fmt(r.apply, 'max')} · map ${fmt(r.map, 'p50')}/${fmt(r.map, 'max')} x${r.map?.n ?? 0}`,
    `input max ${fmt(r.interaction, 'max')} ms · slow ${run.slowInteractions.length}`,
  ].join('\n');
}

function mountPanel(): void {
  const root = document.createElement('div');
  root.setAttribute('data-probe-perf', '');
  root.style.cssText =
    'position:fixed;left:50%;bottom:8px;transform:translateX(-50%);z-index:2147483000;' +
    'background:rgba(0,0,0,.72);color:#fff;font:11px/1.35 ui-monospace,Consolas,monospace;' +
    'padding:6px 8px;border-radius:6px;display:flex;gap:8px;align-items:flex-start';
  panelText = document.createElement('pre');
  panelText.style.cssText = 'margin:0;white-space:pre';
  root.appendChild(panelText);
  const buttons = document.createElement('div');
  buttons.style.cssText = 'display:flex;flex-direction:column;gap:4px';
  const actions: [string, () => void][] = [
    [i18n.t('common:perf.save'), save],
    [i18n.t('common:perf.reset'), resetRun],
  ];
  for (const [label, action] of actions) {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = label;
    button.style.cssText = 'font:inherit;cursor:pointer';
    button.addEventListener('click', action);
    buttons.appendChild(button);
  }
  root.appendChild(buttons);
  document.body.appendChild(root);
  paint();
}

/** Starts measuring if this tab asked for it. Call once, before the app renders. */
export function startFramePerf(): void {
  if (!perfEnabled || run) return;
  run = newRun();

  let last = performance.now();
  const frame = (now: number) => {
    const b = bucketAt(now);
    if (b) push('frames', b, now - last);
    last = now;
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);

  observe('longtask', (entry) => {
    const b = bucketAt(entry.startTime + entry.duration);
    if (b) push('longTasks', b, entry.duration);
  });

  // Long Animation Frames name the scripts that blocked a frame; summed per script for the report.
  observe('long-animation-frame', (entry) => {
    const loaf = entry as LoafEntry;
    const b = bucketAt(entry.startTime + entry.duration);
    if (b && typeof loaf.blockingDuration === 'number') b.loafBlocking.push(loaf.blockingDuration);
    for (const script of loaf.scripts ?? []) {
      const key = scriptKey(script);
      const acc = run?.scripts.get(key) ?? { ms: 0, n: 0 };
      acc.ms += script.duration;
      acc.n += 1;
      run?.scripts.set(key, acc);
    }
  });

  observe(
    'event',
    (entry) => {
      const e = entry as EventEntry;
      // Only entries that belong to a user interaction (click, key, tap), not hover moves.
      if (!e.interactionId) return;
      const b = bucketAt(e.startTime + e.duration);
      if (b) push('interactions', b, e.duration);
      if (
        run &&
        e.duration >= SLOW_INTERACTION_MS &&
        run.slowInteractions.length < MAX_SLOW_INTERACTIONS
      ) {
        run.slowInteractions.push({
          t: round1((e.startTime - run.originPerf) / 1000),
          name: e.name,
          durationMs: round1(e.duration),
          inputDelayMs: round1(e.processingStart - e.startTime),
          processingMs: round1(e.processingEnd - e.processingStart),
        });
      }
    },
    { durationThreshold: 16 },
  );

  // Closes the second and repaints even while nothing arrives (stream stalled, tab idle).
  setInterval(() => bucketAt(performance.now()), 1000);

  (window as unknown as { __probePerf?: unknown }).__probePerf = { report, reset: resetRun, save };

  if (document.body) mountPanel();
  else window.addEventListener('DOMContentLoaded', mountPanel, { once: true });
}
