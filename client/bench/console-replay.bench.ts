import { createReadStream } from 'node:fs';
import { mkdir, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { expect, test, type Page } from '@playwright/test';
import { apiToken, loginAsAdmin } from '../e2e/helpers';

/**
 * Replays a recorded fleet stream into the console and saves the `?perf` meter's report.
 *
 * Frames go out at a fixed rate (the fanout's 5 Hz by default), not at the recording's own
 * spacing: the rewind recording keeps frames unevenly (200 – 1000 ms apart), and the load under
 * test is the live stream's. The recording loops when it runs out. Each frame's `wall_time_ms`
 * is restamped to the send time so the status bar's latency reads as on a live fleet. The fleet's
 * REST surface is answered too, as an idle serving fleet (see `answerFleetRest`).
 *
 * With `BENCH_LIVE_FLEET=1` nothing is replayed or answered: the console connects to the fleet the
 * picked floor's install names, as on site, and the report counts the frames that fleet sent.
 *
 * Every minute the page runs a full garbage collection and the heap is read: the meter's own
 * heap column includes garbage not yet collected, which cannot tell a leak from a high
 * allocation rate. A click on the map every few seconds feeds the interaction latency.
 */

const FRAMES = process.env.BENCH_FRAMES;
/**
 * `1` measures the console against a fleet that is really serving rather than a replay: nothing is
 * intercepted, the console connects to the picked floor's fleet as on site, and the frames it
 * receives are counted in place of the frames sent. Needs `BENCH_LIVE` to pick that floor.
 */
const LIVE_FLEET = process.env.BENCH_LIVE_FLEET === '1';
const SECONDS = Number(process.env.BENCH_SECONDS ?? 600);
const HZ = Number(process.env.BENCH_HZ ?? 5);
const LIVE = process.env.BENCH_LIVE;
const CLICK_EVERY_S = Number(process.env.BENCH_CLICK_EVERY_S ?? 5);
/** Operations panel chip to open before measuring (`robot` = the roster); the default view when unset. */
const FILTER = process.env.BENCH_FILTER;
const OUT =
  process.env.BENCH_OUT ??
  resolve('..', 'storages', 'bench', `console-${new Date().toISOString().replace(/[:.]/g, '-')}.json`);

/** Seconds into the measured window at which to save a heap snapshot next to `OUT` (`120,480`). */
const SNAPSHOTS = new Set(
  (process.env.BENCH_SNAPSHOTS ?? '')
    .split(',')
    .map((s) => Number(s.trim()))
    .filter((n) => Number.isInteger(n) && n > 0),
);

/** Seconds of stream before the measured window, so first-frame setup is not measured. */
const WARMUP_S = 10;

const WALL_TIME = /"wall_time_ms":\d+/;

async function readFrames(path: string): Promise<string[]> {
  const lines: string[] = [];
  const rl = createInterface({ input: createReadStream(path, 'utf8'), crlfDelay: Infinity });
  for await (const line of rl) if (line.trim().length > 0) lines.push(line);
  return lines;
}

/** The live solution id named `name`, to preselect through the console's remembered pick. */
async function liveIdOf(page: Page, name: string): Promise<string> {
  const token = await apiToken(page.request);
  const res = await page.request.get('/api/v1/solutions?page_size=200', {
    headers: { Authorization: `Bearer ${token}` },
  });
  expect(res.ok(), `solutions: ${res.status()}`).toBe(true);
  const items = ((await res.json()) as { items: { id: string; name: string }[] }).items;
  const hit = items.find((s) => s.name === name);
  expect(hit, `no solution named ${name}`).toBeDefined();
  return hit!.id;
}

/** Writes a heap snapshot (DevTools format, taken after a full collection) to `path`. */
async function saveHeapSnapshot(page: Page, path: string): Promise<void> {
  const cdp = await page.context().newCDPSession(page);
  const chunks: string[] = [];
  cdp.on('HeapProfiler.addHeapSnapshotChunk', (e) => chunks.push(e.chunk));
  await cdp.send('HeapProfiler.enable');
  await cdp.send('HeapProfiler.takeHeapSnapshot', { reportProgress: false });
  await cdp.detach();
  await mkdir(dirname(path), { recursive: true });
  await writeFile(path, chunks.join(''));
}

/** The drive axes a robot reports; the console's list loads the world kernel, which Node does not. */
const BENCH_AXES = [
  'speed_mps',
  'accel_mps2',
  'decel_mps2',
  'angular_accel_radps2',
  'lateral_accel_mps2',
  'jerk_mps3',
  'lateral_jerk_mps3',
];

/**
 * Answers the fleet's REST surface (every request off the console's own origin) as a fleet serving
 * the floor with nothing held would: on site the console's polls get answers, and a fleet that
 * takes the connection without answering leaves every poll open, which is a different load than
 * the one under test. Paths with no canned answer get a 404 and are listed in the report.
 */
async function answerFleetRest(page: Page, consoleOrigin: string, servingId: string | null, unanswered: Set<string>) {
  const json = (body: unknown) => ({ status: 200, contentType: 'application/json', body: JSON.stringify(body) });
  const cors = {
    'access-control-allow-origin': '*',
    'access-control-allow-headers': 'authorization, content-type',
    'access-control-allow-methods': 'GET, POST, PUT, OPTIONS',
  };
  await page.route(
    (url) => url.protocol.startsWith('http') && url.origin !== consoleOrigin,
    async (route) => {
      const request = route.request();
      if (request.method() === 'OPTIONS') return route.fulfill({ status: 204, headers: cors });
      const now = Date.now();
      const path = new URL(request.url()).pathname;
      const bodies: Record<string, unknown> = {
        '/status': {
          phase: 'serving',
          epoch: 'bench',
          host: 'bench',
          version: 'bench',
          handover_overdue: false,
          active_alarms: 0,
          active_alarms_by_grade: {},
          ledger_stalled: false,
          estop_latched: false,
          estop_latch_unread: false,
          serving_solution: servingId,
        },
        '/missions/held': [],
        '/orders/unreadable': [],
        '/world': { reserved: false, blocking_missions: [], charging_robots: [], parking_robots: [] },
        '/timeline/throughput': {
          window_from_ms: now - 3_600_000,
          window_to_ms: now,
          received_orders: 0,
          completed_orders: 0,
          completed_missions: 0,
          completed_tasks: 0,
        },
        '/rewind/manifest': { segments: [], has_live_tail: false, default_span_secs: 600, max_span_secs: 3600 },
        '/rewind/marks': { bucket_ms: 1000, buckets: [] },
        '/rewind/window': { entries: [], truncated: false, run_id: null, sim_from_ms: null },
        '/timeline/list': { window_from_ms: now - 86_400_000, window_to_ms: now, rows: [], next_cursor: null },
      };
      if (path in bodies) return route.fulfill({ ...json(bodies[path]), headers: cors });
      const limitsOf = /^\/robots\/([^/]+)\/drive-limits$/.exec(path)?.[1];
      if (limitsOf) {
        // A robot that announced its hardware and reports the site's tuning holding every axis.
        const hardware = BENCH_AXES.map((axis, i) => ({ axis, value: 2 + i * 0.5 }));
        const axes = hardware.map((h) => ({ axis: h.axis, value: h.value * 0.75, source: 'site_tuning' }));
        const body = { robot_id: limitsOf, hardware, reported: { axes, without_settings: false, load_mass: null } };
        return route.fulfill({ ...json(body), headers: cors });
      }
      unanswered.add(`${request.method()} ${path}`);
      return route.fulfill({ status: 404, headers: cors, body: '' });
    },
  );
}

async function gcHeapMb(page: Page): Promise<number | null> {
  return page.evaluate(() => {
    const w = window as unknown as { gc?: () => void };
    w.gc?.();
    const mem = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory;
    return mem ? Math.round((mem.usedJSHeapSize / 1048576) * 10) / 10 : null;
  });
}

/** Counts the fleet frames the page receives and the robots in the first, on a real fleet's socket. */
function countFleetFrames(page: Page): { frames: () => number; robots: () => number; url: () => string | null } {
  let frames = 0;
  let robots = 0;
  let url: string | null = null;
  page.on('websocket', (ws) => {
    if (!FLEET_SOCKET.test(ws.url())) return;
    url = ws.url();
    ws.on('framereceived', ({ payload }) => {
      if (frames === 0 && typeof payload === 'string') {
        robots = (JSON.parse(payload) as { robots?: unknown[] }).robots?.length ?? 0;
      }
      frames += 1;
    });
  });
  return { frames: () => frames, robots: () => robots, url: () => url };
}

const FLEET_SOCKET = /\/ws(\?.*)?$/;

test('console keeps up with a replayed fleet stream', async ({ page }) => {
  test.skip(
    !FRAMES && !LIVE_FLEET,
    'set BENCH_FRAMES to a recording (deploy/drills/fleet_frames_from_redis.py), or BENCH_LIVE_FLEET=1',
  );
  test.skip(LIVE_FLEET && !LIVE, 'BENCH_LIVE_FLEET needs BENCH_LIVE, the floor whose fleet to measure against');
  test.setTimeout((WARMUP_S + SECONDS + 180) * 1000);

  // Replay: the frames go out from the recording. Live: the fleet sends them and they are counted.
  let sent = 0;
  let robots = 0;
  const received = LIVE_FLEET ? countFleetFrames(page) : null;
  if (!LIVE_FLEET) {
    const frames = await readFrames(FRAMES!);
    expect(frames.length, 'recording has frames').toBeGreaterThan(0);
    robots = (JSON.parse(frames[0]) as { robots?: unknown[] }).robots?.length ?? 0;
    let timer: ReturnType<typeof setInterval> | null = null;
    await page.routeWebSocket(FLEET_SOCKET, (ws) => {
      if (timer) clearInterval(timer);
      timer = setInterval(() => {
        const frame = frames[sent % frames.length].replace(WALL_TIME, `"wall_time_ms":${Date.now()}`);
        ws.send(frame);
        sent += 1;
      }, 1000 / HZ);
      ws.onClose(() => {
        if (timer) clearInterval(timer);
        timer = null;
      });
    });
  }
  const streamed = () => (received ? received.frames() : sent);

  await loginAsAdmin(page);
  const liveId = LIVE ? await liveIdOf(page, LIVE) : null;
  if (liveId) await page.evaluate((v) => localStorage.setItem('probe.fleet.pickedLive', v), liveId);
  const unanswered = new Set<string>();
  if (!LIVE_FLEET) await answerFleetRest(page, new URL(page.url()).origin, liveId, unanswered);
  await page.goto('/fleet?perf');
  // A floor served as it should be shows no connection line, so wait for the socket's frames.
  await expect.poll(streamed, { timeout: 30_000 }).toBeGreaterThan(0);
  await page.waitForFunction(() => 'gc' in window && '__probePerf' in window);

  if (FILTER) await page.locator(`[data-chip="${FILTER}"]`).click();
  await page.waitForTimeout(WARMUP_S * 1000);
  await page.evaluate(() => (window as unknown as { __probePerf: { reset: () => void } }).__probePerf.reset());
  const sentAtStart = streamed();

  const map = page.locator('canvas').first();
  const box = await map.boundingBox();
  const heap: { t: number; mb: number | null }[] = [{ t: 0, mb: await gcHeapMb(page) }];
  for (let t = CLICK_EVERY_S; t <= SECONDS; t += CLICK_EVERY_S) {
    await page.waitForTimeout(CLICK_EVERY_S * 1000);
    if (box) {
      // Empty map spots shift each time so no click lands on the same feature twice.
      const k = (t / CLICK_EVERY_S) % 7;
      await page.mouse.click(box.x + box.width * (0.2 + 0.1 * k), box.y + box.height * 0.5);
      await page.keyboard.press('Escape');
    }
    if (t % 60 === 0) heap.push({ t, mb: await gcHeapMb(page) });
    if (SNAPSHOTS.has(t)) await saveHeapSnapshot(page, OUT.replace(/\.json$/, `.t${t}.heapsnapshot`));
  }

  const report = await page.evaluate(
    () => (window as unknown as { __probePerf: { report: () => unknown } }).__probePerf.report(),
  );
  // Frames that reached the page in the measured window: sent by the replay, or received from the fleet.
  const inWindow = streamed() - sentAtStart;
  if (received) robots = received.robots();
  const result = {
    bench: {
      mode: LIVE_FLEET ? 'live' : 'replay',
      frames: LIVE_FLEET ? null : FRAMES,
      fleetSocket: received?.url() ?? null,
      robots,
      hz: LIVE_FLEET ? null : HZ,
      seconds: SECONDS,
      sent: inWindow,
      live: LIVE ?? null,
      filter: FILTER ?? null,
      fleetRestUnanswered: LIVE_FLEET ? null : [...unanswered].sort(),
    },
    gcHeapMb: heap,
    report,
  };
  await mkdir(dirname(OUT), { recursive: true });
  await writeFile(OUT, JSON.stringify(result, null, 2));

  const s = (report as { summary: Record<string, { p50?: number; p95?: number } | number | null> }).summary;
  console.log(
    JSON.stringify({ out: OUT, robots, sent: inWindow, apply: s.apply, fps: s.fps, longTask: s.longTask, interaction: s.interaction, gcHeapMb: heap }),
  );
});
