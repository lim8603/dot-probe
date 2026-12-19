import { describe, expect, it } from 'vitest';
import fleetApi from '../../../../servers/fleet/openapi.json' with { type: 'json' };
import ko from '../../locales/ko/solution.json' with { type: 'json' };
import en from '../../locales/en/solution.json' with { type: 'json' };
import zh from '../../locales/zh/solution.json' with { type: 'json' };
import { BUSY_KEYS, DRIVE_GRADES, fromMilli, routeCostRows, type RouteCostBody } from './routeCost';

const schemas = (fleetApi as unknown as {
  components: { schemas: Record<string, { properties?: Record<string, unknown> }> };
}).components.schemas;

const drive = { cruise_mm_s: 1500, turn_ms_per_rad: 1260, stop_ms: 2680 };
const busy = {
  every_ms: 1000,
  standing_ms: 5000,
  following_ms: 1000,
  opposing_ms: 8000,
  bound_ms: 2000,
  zone_turn_ms: 3000,
  cap_ms: 30000,
};
const cost = (byTime: boolean): RouteCostBody => ({ by_time: byTime, pivots: drive, steers: drive, busy });

describe('route cost rows', () => {
  it('cover every field the fleet publishes', () => {
    expect(new Set(BUSY_KEYS)).toEqual(new Set(Object.keys(schemas.BusyWeightsBody.properties ?? {})));
    const grades = Object.keys(schemas.RouteCostBody.properties ?? {}).filter((k) => k !== 'by_time' && k !== 'busy');
    expect(new Set(DRIVE_GRADES)).toEqual(new Set(grades));
  });

  it('show the congestion weights only for a route costed by time', () => {
    expect(routeCostRows(cost(false)).map((r) => r.key)).toEqual(['by', 'pivots', 'steers']);
    expect(routeCostRows(cost(true)).map((r) => r.key)).toEqual(['by', 'pivots', 'steers', ...BUSY_KEYS]);
    expect(routeCostRows(cost(true))[0]).toEqual({ key: 'by', by: 'time' });
    expect(routeCostRows(cost(false))[0]).toEqual({ key: 'by', by: 'metres' });
  });

  it('have their words in every language', () => {
    for (const [lang, bundle] of Object.entries({ ko, en, zh })) {
      const words = bundle.detail.policies.routeCost as unknown as Record<string, unknown> & {
        busy: Record<string, { label?: string; hint?: string }>;
        by: { values: Record<string, string> };
      };
      for (const key of [...DRIVE_GRADES, 'by']) {
        const entry = words[key] as { label?: string; hint?: string };
        expect(entry.label, `${lang} ${key}`).toBeTruthy();
        expect(entry.hint, `${lang} ${key}`).toBeTruthy();
      }
      for (const key of BUSY_KEYS) {
        expect(words.busy[key]?.label, `${lang} ${key}`).toBeTruthy();
        expect(words.busy[key]?.hint, `${lang} ${key}`).toBeTruthy();
      }
      expect(Object.keys(words.by.values).sort(), lang).toEqual(['metres', 'time']);
    }
  });

  it('read milli-units in their whole unit', () => {
    expect(fromMilli(2680)).toBe('2.68');
    expect(fromMilli(1500)).toBe('1.5');
    expect(fromMilli(1260)).toBe('1.26');
    expect(fromMilli(107)).toBe('0.107');
    expect(fromMilli(0)).toBe('0');
    expect(fromMilli(30000)).toBe('30');
  });
});
