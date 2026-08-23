import { describe, expect, it } from 'vitest';
import { foldSeverityCounts, opsRowToEvent, timelineBaseFrom } from './fleetOpsHistory';
import type { TimelineRow, TimelineSummary } from './fleetTypes';

describe('fleetOpsHistory — foldSeverityCounts', () => {
  const summary = (counts: TimelineSummary['counts']): TimelineSummary => ({
    window_from_ms: 0,
    window_to_ms: 1,
    counts,
  });

  it('folds Alarm grades exactly like severityOf (Emergency/Critical=critical, Warning=warning, rest=info)', () => {
    const c = foldSeverityCounts(
      summary([
        { category: 'Alarm', grade: 'Critical', count: 2 },
        { category: 'Alarm', grade: 'Emergency', count: 1 },
        { category: 'Alarm', grade: 'Warning', count: 3 },
        { category: 'Alarm', grade: 'Danger', count: 4 }, // severityOf → info
        { category: 'Alarm', grade: 'Caution', count: 5 }, // → info
        { category: 'Alarm', grade: null, count: 1 }, // → info
      ]),
    );
    expect(c).toEqual({ critical: 3, warning: 3, info: 10 });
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

  it('opsRowToEvent maps a server row to a FleetEvent for the panel feed (S2b)', () => {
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
  });
});
