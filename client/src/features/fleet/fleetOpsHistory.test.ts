import { describe, expect, it } from 'vitest';
import { foldSeverityCounts, timelineBaseFrom } from './fleetOpsHistory';
import type { TimelineSummary } from './fleetTypes';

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
});
