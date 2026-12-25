import { describe, expect, it } from 'vitest';

import {
  frameAt,
  frameAtWall,
  playableAt,
  recordedSpans,
  rewindErrorOf,
  rewindTrailPoints,
  rewindUrlFrom,
  spanAt,
  trackLengthMs,
  trailAt,
  windowFromEntries,
  type RewindFrame,
} from './fleetRewind';
import { recordedWallMs } from './fleetOpsHistory';
import { FleetRequestError } from './fleetRest';
import reducer, { rewindEntered, rewindWindowLoaded } from './fleetSlice';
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
    ]);
    expect(window.events.map(recordedWallMs)).toEqual([W, W - 5_000]);
    expect(window.frames.map((f) => f.wall)).toEqual([W]);
  });

  it('is stored without the store walking every value of its frames', () => {
    // The store freezes what it walks, so an array inside a frame left unfrozen was not visited.
    const W = 1_700_000_060_000;
    const event = { sim_time_ms: 120_000, kind: 'MissionStarted', category: 'Mission' };
    const window = windowFromEntries([frameEntry(120_000, { wall_time_ms: W, events: [event as never] })]);
    const entered = reducer(undefined, rewindEntered({ fromMs: W, toMs: W, spans: [] }));
    const { frames, events } = reducer(entered, rewindWindowLoaded(window)).rewind;
    expect(frames).toBe(window.frames);
    expect(events).toBe(window.events);
    expect(Object.isFrozen(frames[0].update.robots)).toBe(false);
  });
});

describe('recorded stretches', () => {
  const W = 1_700_000_000_000;
  function segment(runId: number, fromMs: number, toMs: number): RewindSegment {
    return {
      file: `rewind-${fromMs}.mcap`,
      wall_start_ms: fromMs,
      wall_from_ms: fromMs,
      wall_to_ms: toMs,
      sim_from_ms: 0,
      sim_to_ms: toMs - fromMs,
      entries: 10,
      seekable: true,
      run: runId,
      run_id: runId,
    };
  }
  function manifest(segments: RewindSegment[], extra: Partial<RewindManifest> = {}): RewindManifest {
    return { segments, has_live_tail: true, default_span_secs: 30, max_span_secs: 120, ...extra };
  }

  it('joins one run\'s segments, keeps runs apart and ends with the run recording now', () => {
    const m = manifest(
      [segment(1, W, W + 300_000), segment(1, W + 300_100, W + 600_000), segment(3, W + 900_000, W + 1_200_000)],
      {
        current_run: {
          run_id: 3,
          wall_from_ms: W + 900_000,
          sim_from_ms: 0,
          wall_reached_ms: W + 1_260_000,
          sim_reached_ms: 360_000,
        },
      },
    );
    expect(recordedSpans(m)).toEqual([
      { runId: 1, fromMs: W, toMs: W + 600_000 },
      { runId: 3, fromMs: W + 900_000, toMs: W + 1_260_000 },
    ]);
  });

  it('is as long as the retention kept, else what the recording holds', () => {
    const m = manifest([segment(1, W, W + 600_000)]);
    const spans = recordedSpans(m);
    expect(trackLengthMs({ ...m, retention_secs: 86_400 }, spans, W + 600_000)).toBe(86_400_000);
    expect(trackLengthMs(m, spans, W + 700_000)).toBe(700_000);
    expect(trackLengthMs(manifest([]), [], W)).toBeNull();
  });

  it('plays a moment a stretch holds, moves one in a gap to the next stretch, and stops at the last', () => {
    const spans = [
      { runId: 1, fromMs: 100, toMs: 200 },
      { runId: 2, fromMs: 400, toMs: 500 },
    ];
    expect(playableAt(spans, 150)).toBe(150);
    expect(playableAt(spans, 50)).toBe(100);
    expect(playableAt(spans, 300)).toBe(400);
    expect(playableAt(spans, 900)).toBe(500);
    expect(playableAt([], 300)).toBeNull();
    expect(spanAt(spans, 450)?.runId).toBe(2);
    expect(spanAt(spans, 300)).toBeNull();
  });
});

const updateAt = (t: number, wall: number) => ({
  sim_time_ms: t,
  wall_time_ms: wall,
  robots: [],
  events: [],
  missions: [],
  orders: [],
  zones: [],
  chargers: [],
  alarms: [],
});

describe('frameAt', () => {
  const frames: RewindFrame[] = [100, 200, 300, 400].map((t) => ({ t, wall: 0, update: updateAt(t, 0) }));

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

describe('frameAtWall', () => {
  const W = 1_700_000_000_000;
  const frames: RewindFrame[] = [100, 200, 300].map((t) => ({ t, wall: W + t * 2, update: updateAt(t, W + t * 2) }));

  it('finds the frame by where it sits on the wall clock', () => {
    expect(frameAtWall(frames, W + 450)?.t).toBe(200);
    expect(frameAtWall(frames, W + 600)?.t).toBe(300);
    expect(frameAtWall(frames, W)?.t).toBe(100);
  });

  it('falls back to the first frame before the window and null when empty', () => {
    expect(frameAtWall(frames, W - 1)?.t).toBe(100);
    expect(frameAtWall([], W)).toBeNull();
  });
});

describe('rewind trail', () => {
  const at = (t: number, robots: Array<{ id: string; x: number; y: number; localized?: boolean }>): RewindFrame => ({
    t,
    wall: t * 10,
    update: {
      ...updateAt(t, t * 10),
      robots: robots.map((r) => ({ robot_id: r.id, x: r.x, y: r.y, localized: r.localized ?? true })),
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

  it("keeps the selected robot's measured poses that moved at least the minimum step, on the wall clock", () => {
    expect(rewindTrailPoints(frames, 'a')).toEqual([
      { t: 1_000, x: 0, y: 0 },
      { t: 3_000, x: 1, y: 0 },
      { t: 5_000, x: 2, y: 0 },
    ]);
  });

  it('cuts the trail at the playhead and draws nothing from a single point', () => {
    const points = rewindTrailPoints(frames, 'a');
    expect(trailAt(points, 4_500)).toEqual([
      [0, 0],
      [1, 0],
    ]);
    expect(trailAt(points, 99_999)).toHaveLength(3);
    expect(trailAt(points, 2_500)).toEqual([]);
    expect(trailAt(rewindTrailPoints(frames, 'b'), 99_999)).toEqual([]);
  });
});

describe('rewindErrorOf', () => {
  it('reads only a recording that is off as unavailable; anything else keeps its reason', () => {
    expect(rewindErrorOf(new FleetRequestError('off', 503, { reason_code: 'fleet.recording_off' }))).toBe('unavailable');
    expect(rewindErrorOf(new FleetRequestError('HTTP 503', 503))).toBe('unavailable');
    expect(rewindErrorOf(new FleetRequestError('stopping', 503, { reason_code: 'fleet.stopping' }))).toEqual({
      detail: 'stopping',
    });
    expect(rewindErrorOf(new FleetRequestError('sign in again', 401))).toEqual({ detail: 'sign in again' });
  });
});
