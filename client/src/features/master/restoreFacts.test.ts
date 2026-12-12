import { describe, expect, it } from 'vitest';
import type { components } from '../../api/types';
import { missingAmount, restoreFacts, type OverlapMissing } from './restoreFacts';

type Counters = components['schemas']['RobotCountersView'];

const view = (extra: Record<string, unknown>): Counters =>
  ({
    robot_instance_id: '00000000-0000-0000-0000-000000000001',
    serial_number: 'R-1',
    reported: false,
    robot: [],
    parts: [],
    restorable: false,
    ...extra,
  }) as Counters;

describe('restoreFacts', () => {
  it('reads why a waiting restore cannot go now, and an earlier restore not yet known', () => {
    const facts = restoreFacts(view({ restore_blocked: 'not_connected', previous_restore_unknown: true, overlap_missing: [] }));
    expect(facts).toEqual({ blocked: 'not_connected', previousUnknown: true, missing: [] });
    expect(restoreFacts(view({ restore_blocked: 'needs_update' })).blocked).toBe('needs_update');
  });

  it('tells nothing when the view carries none of it', () => {
    expect(restoreFacts(view({}))).toEqual({ blocked: null, previousUnknown: false, missing: [] });
  });

  it('does not show a reason it does not know as one it does', () => {
    expect(restoreFacts(view({ restore_blocked: 'something_new' })).blocked).toBeNull();
    expect(restoreFacts(view({ restore_blocked: null })).blocked).toBeNull();
  });

  it('carries the missing amounts as sent', () => {
    const missing: OverlapMissing[] = [{ part: null, item: 'odometer_m', unit: 'm', value: 10, at_least: false }];
    expect(restoreFacts(view({ overlap_missing: missing })).missing).toEqual(missing);
  });
});

describe('missingAmount', () => {
  const row = (value: number | null, at_least: boolean): OverlapMissing => ({
    part: null,
    item: 'odometer_m',
    unit: 'm',
    value,
    at_least,
  });

  it('words an exact amount in the unit a person reads', () => {
    expect(missingAmount(row(10, false), 'ko')).toEqual({ key: 'exact', amount: { key: 'm', values: { n: '10' } } });
  });

  it('words a floor when the earlier controller may have counted more', () => {
    expect(missingAmount(row(7, true), 'ko')).toEqual({ key: 'atLeast', amount: { key: 'm', values: { n: '7' } } });
  });

  it('says it cannot be confirmed when there is no value', () => {
    expect(missingAmount(row(null, false), 'ko')).toEqual({ key: 'unknown' });
    expect(missingAmount(row(null, true), 'ko')).toEqual({ key: 'unknown' });
  });
});
