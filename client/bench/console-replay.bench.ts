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
 * is restamped to the send time so the status bar's latency reads as on a live fleet.
 *
 * Every minute the page runs a full garbage collection and the heap is read: the meter's own
 * heap column includes garbage not yet collected, which cannot tell a leak from a high
 * allocation rate. A click on the map every few seconds feeds the interaction latency.
 */

const FRAMES = process.env.BENCH_FRAMES;
const SECONDS = Number(process.env.BENCH_SECONDS ?? 600);
const HZ = Number(process.env.BENCH_HZ ?? 5);
const LIVE = process.env.BENCH_LIVE;
const CLICK_EVERY_S = Number(process.env.BENCH_CLICK_EVERY_S ?? 5);
/** Operations panel chip to open before measuring (`robot` = the roster); the default view when unset. */
const FILTER = process.env.BENCH_FILTER;
const OUT =
  process.env.BENCH_OUT ??
  resolve('..', 'storages', 'bench', `console-${new Date().toISOString().replace(/[:.]/g, '-')}.json`);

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

async function gcHeapMb(page: Page): Promise<number | null> {
  return page.evaluate(() => {
    const w = window as unknown as { gc?: () => void };
    w.gc?.();
    const mem = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory;
    return mem ? Math.round((mem.usedJSHeapSize / 1048576) * 10) / 10 : null;
  });
}

test('console keeps up with a replayed fleet stream', async ({ page }) => {
  test.skip(!FRAMES, 'set BENCH_FRAMES to a recording (deploy/drills/fleet_frames_from_redis.py)');
  test.setTimeout((WARMUP_S + SECONDS + 180) * 1000);

  const frames = await readFrames(FRAMES!);
  expect(frames.length, 'recording has frames').toBeGreaterThan(0);
  const robots = (JSON.parse(frames[0]) as { robots?: unknown[] }).robots?.length ?? 0;

  let sent = 0;
  let timer: ReturnType<typeof setInterval> | null = null;
  await page.routeWebSocket(/\/ws(\?.*)?$/, (ws) => {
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

  await loginAsAdmin(page);
  if (LIVE) {
    const id = await liveIdOf(page, LIVE);
    await page.evaluate((v) => localStorage.setItem('probe.fleet.pickedLive', v), id);
  }
  await page.goto('/fleet?perf');
  // A floor served as it should be shows no connection line, so wait for the socket's frames.
  await expect.poll(() => sent, { timeout: 30_000 }).toBeGreaterThan(0);
  await page.waitForFunction(() => 'gc' in window && '__probePerf' in window);

  if (FILTER) await page.locator(`[data-chip="${FILTER}"]`).click();
  await page.waitForTimeout(WARMUP_S * 1000);
  await page.evaluate(() => (window as unknown as { __probePerf: { reset: () => void } }).__probePerf.reset());
  const sentAtStart = sent;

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
  }

  const report = await page.evaluate(
    () => (window as unknown as { __probePerf: { report: () => unknown } }).__probePerf.report(),
  );
  const result = {
    bench: { frames: FRAMES, robots, hz: HZ, seconds: SECONDS, sent: sent - sentAtStart, live: LIVE ?? null, filter: FILTER ?? null },
    gcHeapMb: heap,
    report,
  };
  await mkdir(dirname(OUT), { recursive: true });
  await writeFile(OUT, JSON.stringify(result, null, 2));

  const s = (report as { summary: Record<string, { p50?: number; p95?: number } | number | null> }).summary;
  console.log(
    JSON.stringify({ out: OUT, robots, sent: sent - sentAtStart, apply: s.apply, fps: s.fps, longTask: s.longTask, interaction: s.interaction, gcHeapMb: heap }),
  );
});
