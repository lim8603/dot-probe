import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  fetchTimelineThroughput,
  foldSeverityCounts,
  getRetention,
  newestFirst,
  opsRowToEvent,
  putRetention,
  recordedWallMs,
  timelineBaseFrom,
} from './fleetOpsHistory';
import type {
  FleetEvent,
  RetentionSettings,
  TimelineRow,
  TimelineSummary,
  TimelineThroughput,
} from './fleetTypes';

const recoverFleetSession = vi.hoisted(() => vi.fn<() => Promise<string | null>>());
vi.mock('../../api/client', () => ({ recoverFleetSession }));

describe('fleetOpsHistory — foldSeverityCounts', () => {
  const summary = (counts: TimelineSummary['counts']): TimelineSummary => ({
    window_from_ms: 0,
    window_to_ms: 1,
    counts,
  });

  it('folds Alarm grades exactly like severityOf (Danger and above=critical, Warning=warning, rest=info)', () => {
    const c = foldSeverityCounts(
      summary([
        { category: 'Alarm', grade: 'Critical', count: 2 },
        { category: 'Alarm', grade: 'Emergency', count: 1 },
        { category: 'Alarm', grade: 'Warning', count: 3 },
        { category: 'Alarm', grade: 'Danger', count: 4 }, // → critical
        { category: 'Alarm', grade: 'Caution', count: 5 }, // → info
        { category: 'Alarm', grade: null, count: 1 }, // → info
      ]),
    );
    expect(c).toEqual({ critical: 7, warning: 3, info: 6 });
  });

  it('ignores non-Alarm lanes', () => {
    const c = foldSeverityCounts(
      summary([
        { category: 'Mission', grade: null, count: 9 },
        { category: 'Order', grade: null, count: 7 },
        { category: 'Alarm', grade: 'Critical', count: 1 },
      ]),
    );
    expect(c).toEqual({ critical: 1, warning: 0, info: 0 });
  });

  it('derives the fleet HTTP base from the ws url (siblings of /rewind)', () => {
    expect(timelineBaseFrom('ws://host:8081/ws')).toBe('http://host:8081');
    expect(timelineBaseFrom('wss://host/ws')).toBe('https://host');
  });

  it('opsRowToEvent maps a server row to a FleetEvent for the panel feed', () => {
    const row: TimelineRow = {
      id: 9,
      wall_ms: 1000,
      sim_ms: 4200,
      kind: 'AlarmRaised',
      category: 'Alarm',
      grade: 'Critical',
      robot_id: 'R-7',
      detail: 'e-stop',
    };
    const e = opsRowToEvent(row);
    expect(e.sim_time_ms).toBe(4200);
    expect(e.category).toBe('Alarm');
    expect(e.severity).toBe('Critical');
    expect(e.robot_id).toBe('R-7');
    expect(e.detail).toBe('e-stop');
    // The row's own wall clock survives, so an earlier run's row is not placed by sim time.
    expect(recordedWallMs(e)).toBe(1000);
  });

  it('recordedWallMs is null for a live event, which carries sim time only', () => {
    expect(recordedWallMs({ sim_time_ms: 5, kind: 'AlarmRaised', category: 'Alarm' } as never)).toBeNull();
  });
});

describe('fleetOpsHistory — fetchTimelineThroughput', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  const throughput: TimelineThroughput = {
    window_from_ms: 0,
    window_to_ms: 1,
    received_orders: 14,
    completed_orders: 12,
    completed_missions: 15,
    completed_tasks: 40,
  };

  it('GETs /timeline/throughput with the bearer token and returns the counts', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValue({ ok: true, json: async () => throughput } as Response);
    vi.stubGlobal('fetch', fetchMock);

    const got = await fetchTimelineThroughput('http://host:8081', 'tok');
    expect(got).toEqual(throughput);
    expect(fetchMock).toHaveBeenCalledWith('http://host:8081/timeline/throughput', {
      headers: { Authorization: 'Bearer tok' },
    });
  });

  it('passes an explicit day or a rolling window, and throws on a non-ok status (503 = indexing off)', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValue({ ok: true, json: async () => throughput } as Response);
    vi.stubGlobal('fetch', fetchMock);
    await fetchTimelineThroughput('http://host', 'tok', { day: '2026-08-30' });
    expect(fetchMock).toHaveBeenCalledWith(
      'http://host/timeline/throughput?day=2026-08-30',
      expect.anything(),
    );
    await fetchTimelineThroughput('http://host', 'tok', { windowMinutes: 120 });
    expect(fetchMock).toHaveBeenLastCalledWith('http://host/timeline/throughput?window_minutes=120', expect.anything());

    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 503 } as Response));
    await expect(fetchTimelineThroughput('http://host', 'tok')).rejects.toThrow('timeline:503');
  });
});

describe('fleetOpsHistory — retention config (ADR-056)', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  const settings: RetentionSettings = {
    ops_history_retention_days: 30,
    rewind_retention_hours: 24,
    boundary_kind: 'calendar-day',
    boundary_utc_offset_minutes: 540,
  };

  it('getRetention GETs /config/retention with the bearer token', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValue({ ok: true, json: async () => settings } as Response);
    vi.stubGlobal('fetch', fetchMock);

    const got = await getRetention('http://host:8081', 'tok-1');
    expect(got).toEqual(settings);
    expect(fetchMock).toHaveBeenCalledWith('http://host:8081/config/retention', {
      headers: { Authorization: 'Bearer tok-1' },
    });
  });

  // A console left open past the access token's life must still read and save fleet settings,
  // and a refused refresh must close the session rather than leave the screen failing in place.
  it('getRetention revives an expired token once through the shared session refresh', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({ ok: false, status: 401 } as Response)
      .mockResolvedValueOnce({ ok: true, status: 200, json: async () => settings } as Response);
    vi.stubGlobal('fetch', fetchMock);
    recoverFleetSession.mockResolvedValueOnce('tok-2');

    await expect(getRetention('http://host', 'tok-1')).resolves.toEqual(settings);
    expect(fetchMock).toHaveBeenLastCalledWith('http://host/config/retention', {
      headers: { Authorization: 'Bearer tok-2' },
    });
  });

  it('getRetention throws with the status on a non-ok response (503 = recording off)', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 503 } as Response));
    await expect(getRetention('http://host', 'tok')).rejects.toThrow('retention:503');
  });

  it('putRetention PUTs the two values as JSON with the bearer token', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValue({ ok: true, json: async () => settings } as Response);
    vi.stubGlobal('fetch', fetchMock);

    await putRetention('http://host:8081', 'tok-2', {
      ops_history_retention_days: 7,
      rewind_retention_hours: 12,
    });
    expect(fetchMock).toHaveBeenCalledWith('http://host:8081/config/retention', {
      method: 'PUT',
      headers: { Authorization: 'Bearer tok-2', 'Content-Type': 'application/json' },
      body: JSON.stringify({ ops_history_retention_days: 7, rewind_retention_hours: 12 }),
    });
  });

  it('putRetention throws with the status on refusal (403 below admin, 400 on <1)', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 403 } as Response));
    await expect(
      putRetention('http://host', 'tok', { ops_history_retention_days: 7, rewind_retention_hours: 12 }),
    ).rejects.toThrow('retention:403');
  });
});

describe('fleetOpsHistory — newestFirst', () => {
  const live = (sim: number, kind: string): FleetEvent => ({ sim_time_ms: sim, kind, category: 'Alarm' });
  const row = (sim: number, wall: number, kind: string) => ({ ...live(sim, kind), wall_ms: wall }) as FleetEvent;
  const kinds = (events: FleetEvent[]) => events.map((e) => e.kind);

  // An earlier run went on for five hours and ended at 17:42; this run started at 20:22.
  const START = Date.UTC(2026, 10, 21, 11, 22);
  const earlier = row(5 * 3_600_000, Date.UTC(2026, 10, 21, 8, 42), 'earlier');

  it("keeps this run's events above an earlier run's rows with a larger sim time", () => {
    const events = [earlier, live(60_000, 'live-1'), live(120_000, 'live-2')];
    expect(kinds(newestFirst(events, START))).toEqual(['live-2', 'live-1', 'earlier']);
  });

  it("places this run's rows by their own wall clock among its live events", () => {
    const events = [live(120_000, 'live-2'), row(90_000, START + 90_000, 'row-90'), earlier];
    expect(kinds(newestFirst(events, START))).toEqual(['live-2', 'row-90', 'earlier']);
  });

  it('orders rows alone by their wall clock', () => {
    const events = [earlier, row(30_000, START + 30_000, 'row-30')];
    expect(kinds(newestFirst(events, null))).toEqual(['row-30', 'earlier']);
  });

  it('falls back to sim time when a live event cannot be placed on the clock', () => {
    const events = [live(60_000, 'live-1'), earlier];
    expect(kinds(newestFirst(events, null))).toEqual(['earlier', 'live-1']);
  });
});
