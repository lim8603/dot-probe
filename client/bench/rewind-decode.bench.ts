import { createReadStream } from 'node:fs';
import { mkdir, writeFile } from 'node:fs/promises';
import { createServer, type Server } from 'node:http';
import { dirname, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { gzipSync } from 'node:zlib';
import { expect, test, type Page } from '@playwright/test';
import { FLEET_HTTP_URL, apiToken, loginAsAdmin } from '../e2e/helpers';
import ko from '../src/locales/ko/fleet.json' with { type: 'json' };

/**
 * Times what the console spends on one rewind window, from the response to the screen.
 *
 * A stand-in fleet answers `/rewind/window` from entries a run recorded
 * (`rewind_entries_from_redis.py`), cut by the fleet's own rule: 30 s from the asked moment, a
 * sealed stretch stopping at 32 MiB of payload, the live tail past it with no such limit. The
 * console is the production build, driven as a person does: enter rewind, then click along the track.
 *
 * Download times here are this machine's loopback, not a site's network, so they are reported apart.
 *
 * ```powershell
 * $env:BENCH_ENTRIES = "..\storages\bench\rewind-300c-entries.jsonl"
 * $env:BENCH_LIVE = "BATT-50"
 * npm run bench -- rewind-decode
 * ```
 */

const ENTRIES = process.env.BENCH_ENTRIES;
const LIVE = process.env.BENCH_LIVE;
const ROUNDS = Number(process.env.BENCH_ROUNDS ?? 9);
const OUT = process.env.BENCH_OUT ?? resolve('..', 'storages', 'bench', 'rewind-decode.json');

/** The fleet's `REWIND_WINDOW_MAX_BYTES` and `REWIND_WINDOW_DEFAULT_SPAN_SECS`. */
const MAX_BYTES = 32 * 1024 * 1024;
const SPAN_MS = 30_000;
/** How much of the end of the recording stands for the segment still open. */
const TAIL_MS = 45_000;

/** Where each click lands, ms before the end of the track; the console asks from 5 s earlier. */
const CLICKS = [
  { kind: 'sealed', backMs: 95_000 },
  { kind: 'tail', backMs: 36_000 },
  { kind: 'sealed', backMs: 68_000 },
] as const;

interface Entry {
  sim: number;
  /** Wall clock of the latest frame at or before the entry. */
  wall: number;
  bytes: number;
  /** The entry as the response carries it. */
  json: Buffer;
}

/** One window load as the page timed it, ms. */
interface Load {
  /** Whether `Response.json()` ran as is; `false` = body read and parsed apart. */
  native: boolean;
  chars: number;
  frames: number;
  /** Request to the first byte of the body handed over. */
  wait: number;
  /** Reading the body: rest of the download, unzipping and decoding; with the outer parse when `native`. */
  read: number;
  /** Parsing the response. */
  outer: number;
  /** Parsing the frames inside it, each a JSON string of its own. */
  inner: number;
  /** Checking the frames and gathering their events, between the inner parses. */
  check: number;
  /** Storing the window and the drawing React does at once with it. */
  store: number;
  /** From then to the end of the last long task: drawing left for later. */
  draw: number;
  /** The longest the page could not answer. */
  longest: number;
}

async function readEntries(path: string): Promise<{ entries: Entry[]; lastFrame: string }> {
  const entries: Entry[] = [];
  let wall = 0;
  let lastFrame = '';
  const lines = createInterface({ input: createReadStream(path, 'utf8'), crlfDelay: Infinity });
  for await (const line of lines) {
    const row = JSON.parse(line) as { sim_time_ms: number; kind: string; payload: string };
    if (row.kind === 'Frame') {
      wall = Number(/"wall_time_ms":(\d+)/.exec(row.payload)![1]);
      lastFrame = row.payload;
    }
    entries.push({ sim: row.sim_time_ms, wall, bytes: Buffer.byteLength(row.payload), json: Buffer.from(line) });
  }
  return { entries: entries.filter((e) => e.wall > 0), lastFrame };
}

/** The window from wall clock `at`, cut as the fleet cuts it. */
function windowBody(entries: Entry[], at: number, sealedTo: number): Buffer {
  const from = entries.findIndex((e) => e.wall >= at);
  const parts: Buffer[] = [];
  let budget = MAX_BYTES;
  let truncated = false;
  for (let i = from; i >= 0 && i < entries.length && entries[i].sim <= entries[from].sim + SPAN_MS; i += 1) {
    if (entries[i].wall < sealedTo) {
      if (entries[i].bytes > budget) {
        truncated = true;
        break;
      }
      budget -= entries[i].bytes;
    }
    parts.push(parts.length > 0 ? Buffer.from(',') : Buffer.from('{"entries":['), entries[i].json);
  }
  const end = `],"truncated":${truncated},"run_id":1,"sim_from_ms":${entries[from]?.sim ?? null}}`;
  return Buffer.concat([...(parts.length > 0 ? parts : [Buffer.from('{"entries":[')]), Buffer.from(end)]);
}

/** A fleet that answers the rewind reads only, on the address the test floors name. */
function serveRewind(entries: Entry[]): Promise<Server> {
  const first = entries[0].wall;
  const last = entries[entries.length - 1].wall;
  const sealedTo = last - TAIL_MS;
  const run = { run_id: 1, wall_from_ms: first, sim_from_ms: entries[0].sim, wall_reached_ms: last, sim_reached_ms: entries[entries.length - 1].sim };
  const manifest = { segments: [], has_live_tail: true, default_span_secs: SPAN_MS / 1000, max_span_secs: 120, current_run: run, retention_secs: null };
  const zipped = new Map<string, Buffer>();
  const server = createServer((request, response) => {
    const url = new URL(request.url ?? '/', FLEET_HTTP_URL);
    const headers = {
      'access-control-allow-origin': '*',
      'access-control-allow-headers': 'authorization, content-type',
      'access-control-allow-methods': 'GET, POST, PUT, OPTIONS',
      'timing-allow-origin': '*',
      'content-type': 'application/json',
    };
    if (request.method === 'OPTIONS') return response.writeHead(204, headers).end();
    if (url.pathname === '/rewind/manifest') return response.writeHead(200, headers).end(JSON.stringify(manifest));
    if (url.pathname === '/rewind/marks') return response.writeHead(200, headers).end('{"bucket_ms":1000,"buckets":[]}');
    if (url.pathname !== '/rewind/window') return response.writeHead(404, headers).end();
    const at = url.searchParams.get('at_wall_ms');
    // The connect-time read asks by sim time from the latest frame on, where nothing is recorded yet.
    if (at === null) return response.writeHead(200, headers).end('{"entries":[],"truncated":false}');
    // The same click asks for the same moment give or take a pixel, so one body serves every round.
    const key = String(Math.round(Number(at) / 1000));
    const body = zipped.get(key) ?? gzipSync(windowBody(entries, Number(at), sealedTo), { level: 1 });
    zipped.set(key, body);
    return response.writeHead(200, { ...headers, 'content-encoding': 'gzip' }).end(body);
  });
  const { hostname, port } = new URL(FLEET_HTTP_URL);
  return new Promise((done, failed) => server.once('error', failed).listen(Number(port), hostname, () => done(server)));
}

/** Times every rewind window the page loads into `window.__loads`; runs in the page. */
function timeLoads(): void {
  const w = window as unknown as { __loads: Load[]; __native: boolean };
  w.__loads = [];
  w.__native = false;
  const tasks: { start: number; end: number }[] = [];
  new PerformanceObserver((list) => {
    for (const e of list.getEntries()) tasks.push({ start: e.startTime, end: e.startTime + e.duration });
  }).observe({ entryTypes: ['longtask'] });
  const parse = JSON.parse;
  let counting = false;
  let inner = 0;
  let calls = 0;
  let parsedAt = 0;
  // The request's own start: its timing entry appears only once the body has arrived.
  const asked = new Map<string, number>();
  const send = window.fetch;
  window.fetch = (input, init) => {
    asked.set(input instanceof Request ? input.url : String(input), performance.now());
    return send(input, init);
  };
  JSON.parse = function timed(text: string, reviver?: (key: string, value: unknown) => unknown) {
    if (!counting) return parse(text, reviver) as unknown;
    const t = performance.now();
    const value = parse(text, reviver) as unknown;
    parsedAt = performance.now();
    inner += parsedAt - t;
    calls += 1;
    return value;
  };
  // Called with the response it is read from below, never on its own.
  const json = Response.prototype.json;
  Response.prototype.json = async function timed(this: Response) {
    if (!this.url.includes('/rewind/window?at_wall_ms')) return json.call(this) as Promise<unknown>;
    const native = w.__native;
    const t0 = performance.now();
    let chars = 0;
    let t1 = t0;
    let body: unknown;
    if (native) {
      body = await json.call(this);
      t1 = performance.now();
    } else {
      const text = await this.text();
      chars = text.length;
      t1 = performance.now();
      body = parse(text);
    }
    const t2 = performance.now();
    inner = 0;
    calls = 0;
    counting = true;
    // A message is handled once the promise chain from here, the window's check and store, is done.
    const channel = new MessageChannel();
    channel.port1.onmessage = () => {
      const t3 = performance.now();
      counting = false;
      channel.port1.close();
      setTimeout(() => {
        const mine = tasks.filter((t) => t.end > t0);
        const end = Math.max(t3, ...mine.map((t) => t.end));
        w.__loads.push({
          native,
          chars,
          frames: calls,
          wait: t0 - (asked.get(this.url) ?? t0),
          read: t1 - t0,
          outer: t2 - t1,
          inner,
          check: calls > 0 ? parsedAt - t2 - inner : 0,
          store: t3 - (calls > 0 ? parsedAt : t2),
          draw: end - t3,
          longest: Math.max(0, ...mine.map((t) => t.end - t.start)),
        });
      }, 700);
    };
    channel.port2.postMessage(null);
    return body;
  };
}

/** The live solution named `name`, to preselect through the console's remembered pick. */
async function pickFloor(page: Page, name: string): Promise<void> {
  const token = await apiToken(page.request);
  const reply = await page.request.get('/api/v1/solutions?page_size=200', { headers: { Authorization: `Bearer ${token}` } });
  const hit = ((await reply.json()) as { items: { id: string; name: string }[] }).items.find((s) => s.name === name);
  expect(hit, `no solution named ${name}`).toBeDefined();
  await page.evaluate((id) => localStorage.setItem('probe.fleet.pickedLive', id), hit!.id);
}

const round1 = (n: number) => Math.round(n * 10) / 10;

function summary(loads: Load[]): Record<string, { p50: number; max: number }> {
  const fields = ['wait', 'read', 'outer', 'inner', 'check', 'store', 'draw', 'longest'] as const;
  return Object.fromEntries(
    fields.map((f) => {
      const sorted = loads.map((l) => l[f]).sort((a, b) => a - b);
      return [f, { p50: round1(sorted[Math.floor(sorted.length / 2)]), max: round1(sorted[sorted.length - 1]) }];
    }),
  );
}

test('what one rewind window costs the console', async ({ page }) => {
  test.skip(!ENTRIES, 'set BENCH_ENTRIES to entries from rewind_entries_from_redis.py');
  test.setTimeout(300_000);
  const { entries, lastFrame } = await readEntries(ENTRIES!);
  const trackMs = entries[entries.length - 1].wall - entries[0].wall;
  const server = await serveRewind(entries);
  try {
    // Live frames until rewind is entered, then none: their own cost is not a window's.
    let live = true;
    await page.routeWebSocket(/\/ws(\?.*)?$/, (ws) => {
      const timer = setInterval(() => live && ws.send(lastFrame), 200);
      ws.onClose(() => clearInterval(timer));
    });
    await page.addInitScript(timeLoads);
    await loginAsAdmin(page);
    if (LIVE) await pickFloor(page, LIVE);
    await page.goto('/fleet');
    await expect(page.locator('[data-rewind-bar]').getByText(ko.rewind.badge.live)).toBeVisible();
    await page.waitForTimeout(1_000);
    await page.getByRole('button', { name: ko.rewind.enterPause }).click();
    await expect(page.locator('[data-rewind-pill]')).toBeVisible();
    live = false;

    const count = () => page.evaluate(() => (window as unknown as { __loads: Load[] }).__loads.length);
    await expect.poll(count, { timeout: 30_000 }).toBe(1);
    const track = (await page.getByRole('slider', { name: ko.rewind.scrubAria }).boundingBox())!;
    const kinds: string[] = ['entry'];
    const heap: Record<string, number> = {};
    for (let round = 0; round < ROUNDS; round += 1) {
      // Every third round leaves `Response.json()` alone, to show the split reading costs the same.
      await page.evaluate((native) => {
        (window as unknown as { __native: boolean }).__native = native;
      }, round % 3 === 2);
      for (const { kind, backMs } of CLICKS) {
        await page.evaluate(() => (window as unknown as { gc?: () => void }).gc?.());
        await page.mouse.click(track.x + track.width * (1 - backMs / trackMs), track.y + track.height / 2);
        kinds.push(kind);
        await expect.poll(count, { timeout: 30_000 }).toBe(kinds.length);
        if (round !== ROUNDS - 1) continue;
        heap[kind] = await page.evaluate(() => {
          (window as unknown as { gc?: () => void }).gc?.();
          return Math.round((performance as unknown as { memory: { usedJSHeapSize: number } }).memory.usedJSHeapSize / 1048576);
        });
      }
    }

    const loads = await page.evaluate(() => (window as unknown as { __loads: Load[] }).__loads);
    // The first round zips each body as it is asked and warms the parser, so it is not counted.
    const rows = loads.map((load, i) => ({ kind: kinds[i], round: Math.floor((i - 1) / CLICKS.length), ...load })).filter((r) => r.round > 0);
    const of = (kind: string, native: boolean) => rows.filter((r) => r.kind === kind && r.native === native);
    const result = Object.fromEntries(
      ['sealed', 'tail'].map((kind) => [
        kind,
        {
          loads: of(kind, false).length,
          mb: round1((of(kind, false)[0]?.chars ?? 0) / 1e6),
          frames: of(kind, false)[0]?.frames,
          heapMb: heap[kind],
          split: summary(of(kind, false)),
          native: summary(of(kind, true)),
        },
      ]),
    );
    await mkdir(dirname(OUT), { recursive: true });
    await writeFile(OUT, JSON.stringify({ entries: ENTRIES, result, rows }, null, 2));
    console.log(JSON.stringify(result));
    await page.screenshot({ path: OUT.replace(/\.json$/, '.png') });
  } finally {
    server.close();
    server.closeAllConnections();
  }
});
