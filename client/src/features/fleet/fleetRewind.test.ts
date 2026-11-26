import { describe, expect, it } from 'vitest';

import {
  frameAt,
  rewindTrailPoints,
  rewindUrlFrom,
  liveSpanFromManifest,
  timelineFromManifest,
  trailAt,
  windowFromEntries,
  type RewindFrame,
} from './fleetRewind';
import { recordedWallMs } from './fleetOpsHistory';
import type { FleetUpdate, RewindEntry, RewindManifest, RewindSegment } from './fleetTypes';

function frameEntry(t: number, update: Partial<FleetUpdate>): RewindEntry {
  return {
    sim_time_ms: t,
    kind: 'Frame',
    payload: JSON.stringify({
      sim_time_ms: t,
      wall_time_ms: 0,
      robots: [],
      events: [],
      missions: [],
      orders: [],
      zones: [],
      chargers: [],
      ...update,
    }),
  };
}

describe('rewindUrlFrom', () => {
  it('derives the REST surface from the WS URL, keeping the scheme security', () => {
    expect(rewindUrlFrom('ws://127.0.0.1:8081/ws')).toBe('http://127.0.0.1:8081/rewind');
    expect(rewindUrlFrom('wss://fleet.example/ws')).toBe('https://fleet.example/rewind');
  });
});

describe('windowFromEntries', () => {
  it('keeps only parseable Frame entries and collects their events', () => {
    const event = {
      sim_time_ms: 150,
      kind: 'MissionStarted',
      category: 'Mission',
    };
    const entries: RewindEntry[] = [
      frameEntry(100, {}),
      // Raw domain event entry: the client ignores it (the frame's events are the screen vocabulary).
      { sim_time_ms: 150, kind: 'MissionStarted', payload: '{"type":"MissionStarted"}' },
      frameEntry(200, { events: [event as never] }),
      // A corrupt payload is dropped silently.
      { sim_time_ms: 250, kind: 'Frame', payload: 'not-json' },
      // So is a malformed frame (robots missing).
      { sim_time_ms: 300, kind: 'Frame', payload: '{"sim_time_ms":300}' },
    ];
    const window = windowFromEntries(entries);
    expect(window.frames.map((f) => f.t)).toEqual([100, 200]);
    expect(window.events).toHaveLength(1);
    expect(window.events[0].kind).toBe('MissionStarted');
  });

  it('places each event on its frame wall clock, as a live frame does', () => {
    const W = 1_700_000_060_000;
    const bare = { sim_time_ms: 120_000, kind: 'MissionStarted', category: 'Mission' };
    const stamped = { ...bare, kind: 'MissionDone', wall_ms: W - 5_000 };
    const window = windowFromEntries([
      frameEntry(120_000, { wall_time_ms: W, events: [bare as never, stamped as never] }),
      // A frame recorded without a wall clock leaves its events on sim time.
      frameEntry(130_000, { events: [{ ...bare, sim_time_ms: 130_000 } as never] }),
    ]);
    expect(window.events.map(recordedWallMs)).toEqual([W, W - 5_000, null]);
  });
});

describe('timelineFromManifest', () => {
  function segment(run: number, fromMs: number, toMs: number): RewindSegment {
    return {
      file: `rewind-${fromMs}.mcap`,
      wall_start_ms: fromMs,
      wall_from_ms: fromMs,
      wall_to_ms: toMs,
      sim_from_ms: fromMs,
      sim_to_ms: toMs,
      entries: 10,
      seekable: true,
      run,
      run_id: run,
    };
  }
  function manifest(segments: RewindSegment[], hasLiveTail: boolean): RewindManifest {
    return {
      segments,
      has_live_tail: hasLiveTail,
      default_span_secs: 30,
      max_span_secs: 120,
    };
  }

  it('spans the latest run only — sim repeats across server restarts', () => {
    // run 0 = recording from the previous server start, run 1 = the current one; they cannot share a sim axis.
    const m = manifest([segment(0, 0, 3_600_000), segment(1, 0, 60_000)], false);
    expect(timelineFromManifest(m, null, 600_000)).toEqual({ fromMs: 0, toMs: 60_000 });
  });

  it('extends the right edge to "now" when a live tail exists', () => {
    const m = manifest([segment(0, 10_000, 60_000)], true);
    expect(timelineFromManifest(m, 90_000, 600_000)).toEqual({ fromMs: 10_000, toMs: 90_000 });
  });

  it('falls back to a display span when only the live tail exists, and null when nothing does', () => {
    expect(timelineFromManifest(manifest([], true), 700_000, 600_000)).toEqual({
      fromMs: 100_000,
      toMs: 700_000,
    });
    expect(timelineFromManifest(manifest([], false), 700_000, 600_000)).toBeNull();
  });

  it('gives the live track the sim span the recording really holds, not a fixed ten minutes', () => {
    // 600 s of wall clock held 321 s of sim on a slow 300-robot run.
    const m = manifest([segment(1, 1_000_000, 1_300_000)], true);
    expect(liveSpanFromManifest(m, 1_321_400)).toBe(321_000);
  });

  it('has no live span before anything is recorded', () => {
    expect(liveSpanFromManifest(manifest([], true), 700_000)).toBeNull();
    expect(liveSpanFromManifest(manifest([], false), 700_000)).toBeNull();
  });
});

describe('frameAt', () => {
  const frames: RewindFrame[] = [100, 200, 300, 400].map((t) => ({
    t,
    update: {
      sim_time_ms: t,
      wall_time_ms: 0,
      robots: [],
      events: [],
      missions: [],
      orders: [],
      zones: [],
      chargers: [],
      alarms: [],
    },
  }));

  it('returns the last frame at or before the playhead', () => {
    expect(frameAt(frames, 250)?.t).toBe(200);
    expect(frameAt(frames, 300)?.t).toBe(300);
    expect(frameAt(frames, 9999)?.t).toBe(400);
  });

  it('falls back to the first frame before the window and null when empty', () => {
    expect(frameAt(frames, 50)?.t).toBe(100);
    expect(frameAt([], 100)).toBeNull();
  });
});

describe('rewind trail', () => {
  const at = (t: number, robots: Array<{ id: string; x: number; y: number; localized?: boolean }>): RewindFrame => ({
    t,
    update: {
      sim_time_ms: t,
      wall_time_ms: 0,
      robots: robots.map((r) => ({ robot_id: r.id, x: r.x, y: r.y, localized: r.localized ?? true })),
      events: [],
      missions: [],
      orders: [],
      zones: [],
      chargers: [],
      alarms: [],
    } as unknown as RewindFrame['update'],
  });
  const frames = [
    at(100, [{ id: 'a', x: 0, y: 0 }, { id: 'b', x: 9, y: 9 }]),
    // Jitter below the minimum step adds nothing.
    at(200, [{ id: 'a', x: 0.1, y: 0 }]),
    at(300, [{ id: 'a', x: 1, y: 0 }]),
    // An unlocalized pose is no measurement.
    at(400, [{ id: 'a', x: 5, y: 5, localized: false }]),
    at(500, [{ id: 'a', x: 2, y: 0 }]),
  ];

  it("keeps the selected robot's measured poses that moved at least the minimum step", () => {
    expect(rewindTrailPoints(frames, 'a')).toEqual([
      { t: 100, x: 0, y: 0 },
      { t: 300, x: 1, y: 0 },
      { t: 500, x: 2, y: 0 },
    ]);
  });

  it('cuts the trail at the playhead and draws nothing from a single point', () => {
    const points = rewindTrailPoints(frames, 'a');
    expect(trailAt(points, 450)).toEqual([
      [0, 0],
      [1, 0],
    ]);
    expect(trailAt(points, 9999)).toHaveLength(3);
    expect(trailAt(points, 250)).toEqual([]);
    expect(trailAt(rewindTrailPoints(frames, 'b'), 9999)).toEqual([]);
  });
});
