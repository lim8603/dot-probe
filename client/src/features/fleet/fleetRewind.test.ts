import { describe, expect, it } from 'vitest';

import { frameAt, rewindUrlFrom, windowFromEntries, type RewindFrame } from './fleetRewind';
import type { FleetUpdate, RewindEntry } from './fleetTypes';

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
      // 원시 도메인 이벤트 항목 — 클라는 소비하지 않는다(프레임의 events 가 화면 어휘).
      { sim_time_ms: 150, kind: 'MissionStarted', payload: '{"type":"MissionStarted"}' },
      frameEntry(200, { events: [event as never] }),
      // 손상 payload 는 조용히 버린다.
      { sim_time_ms: 250, kind: 'Frame', payload: 'not-json' },
      // 형태가 어긋난 프레임(robots 누락)도 버린다.
      { sim_time_ms: 300, kind: 'Frame', payload: '{"sim_time_ms":300}' },
    ];
    const window = windowFromEntries(entries);
    expect(window.frames.map((f) => f.t)).toEqual([100, 200]);
    expect(window.events).toHaveLength(1);
    expect(window.events[0].kind).toBe('MissionStarted');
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
