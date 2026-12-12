import { describe, expect, it } from 'vitest';
import type { components } from '../../api/types';
import { missingAmount, missingByRequest, restoreFacts, type OverlapMissing } from './restoreFacts';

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

const row = (request_id: string, item: string, value: number | null, at_least = false): OverlapMissing => ({
  request_id,
  part: null,
  item,
  unit: 'm',
  value,
  at_least,
});

describe('restoreFacts', () => {
  it('reads why a waiting restore cannot go now, and an earlier restore not yet known', () => {
    const facts = restoreFacts(
      view({ restore_blocked: 'not_connected', previous_restore_unknown: true, unknown_restores: 1, overlap_missing: [] }),
    );
    expect(facts).toEqual({ blocked: 'not_connected', previousUnknown: true, unknownRestores: 1, missing: [] });
    expect(restoreFacts(view({ restore_blocked: 'needs_update' })).blocked).toBe('needs_update');
  });

  it('counts an earlier restore not yet known as one the restore window warns of', () => {
    expect(restoreFacts(view({ unknown_restores: 2 }))).toMatchObject({ previousUnknown: true, unknownRestores: 2 });
  });

  it('tells nothing when the view carries none of it', () => {
    expect(restoreFacts(view({}))).toEqual({ blocked: null, previousUnknown: false, unknownRestores: 0, missing: [] });
  });

  it('does not show a reason or a count it does not know as one it does', () => {
    expect(restoreFacts(view({ restore_blocked: 'something_new' })).blocked).toBeNull();
    expect(restoreFacts(view({ restore_blocked: null })).blocked).toBeNull();
    expect(restoreFacts(view({ unknown_restores: -1 })).unknownRestores).toBe(0);
    expect(restoreFacts(view({ unknown_restores: '3' })).unknownRestores).toBe(0);
  });

  it('carries the missing amounts as sent', () => {
    const missing = [row('u', 'odometer_m', 10)];
    expect(restoreFacts(view({ overlap_missing: missing })).missing).toEqual(missing);
  });
});

describe('missingByRequest', () => {
  it('keeps the share of each earlier restore apart, in the order the server lists them', () => {
    const groups = missingByRequest([row('u', 'odometer_m', 7), row('v', 'odometer_m', 3), row('u', 'charges', 1)]);
    expect(groups.map((g) => g.requestId)).toEqual(['u', 'v']);
    expect(groups[0].rows.map((r) => r.item)).toEqual(['odometer_m', 'charges']);
    expect(groups[1].rows.map((r) => r.value)).toEqual([3]);
  });

  it('is empty when nothing was lost', () => {
    expect(missingByRequest([])).toEqual([]);
  });
});

describe('missingAmount', () => {
  it('words an exact amount in the unit a person reads', () => {
    expect(missingAmount(row('u', 'odometer_m', 10), 'ko')).toEqual({ key: 'exact', amount: { key: 'm', values: { n: '10' } } });
  });

  it('words a floor when the earlier controller may have counted more', () => {
    expect(missingAmount(row('u', 'odometer_m', 7, true), 'ko')).toEqual({
      key: 'atLeast',
      amount: { key: 'm', values: { n: '7' } },
    });
  });

  it('says it cannot be confirmed when there is no value', () => {
    expect(missingAmount(row('u', 'odometer_m', null), 'ko')).toEqual({ key: 'unknown' });
    expect(missingAmount(row('u', 'odometer_m', null, true), 'ko')).toEqual({ key: 'unknown' });
  });
});
