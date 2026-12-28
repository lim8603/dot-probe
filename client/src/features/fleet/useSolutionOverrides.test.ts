/**
 * Effective enabled state: the client must apply the same rule as the server's
 * `servers/fleet/src/overrides.rs`. See ADR-068.
 */
import { describe, expect, it } from 'vitest';

import ko from '../../locales/ko/fleet.json';
import en from '../../locales/en/fleet.json';
import zh from '../../locales/zh/fleet.json';
import { ApiError } from '../../api/types';
import {
  type DeliveryRead,
  deliveryReasonKey,
  effectiveEnabled,
  fleetReady,
  isFleetNotReady,
  isOverridePending,
  overrideBlockKey,
  overrideErrorText,
  withFleetNotReady,
  NO_DELIVERY_READ,
  nextDeliveryRead,
  type OverrideDelivery,
  overrideOf,
  pollsDelivery,
  type SolutionOverride,
  toOverrideMap,
} from './useSolutionOverrides';

function row(kind: string, objectId: string, enabled: boolean): SolutionOverride {
  return {
    solution_id: 's1',
    kind,
    object_id: objectId,
    enabled,
    changed_at: '2026-09-13T00:00:00Z',
  };
}

describe('overrideErrorText', () => {
  const t = ((key: string, params?: { detail?: string }) =>
    params?.detail ? `${key}: ${params.detail}` : key) as unknown as Parameters<typeof overrideErrorText>[0];
  const refused = new ApiError(422, 'unknown robot');

  it('says a robot unknown to master data is not registered', () => {
    expect(overrideErrorText(t, 'robot', refused)).toBe('override.robotNotRegistered');
  });

  it('gives the reason for any other failure', () => {
    expect(overrideErrorText(t, 'zone', refused)).toBe('override.writeFailed: unknown robot');
    expect(overrideErrorText(t, 'robot', new TypeError('Failed to fetch'))).toBe(
      'override.writeFailed: Failed to fetch',
    );
  });

  it('says it waits for Fleet when Fleet has not taken the start', () => {
    const notReady = new ApiError(409, 'not ready', { reason_code: 'fleet_not_ready' });
    expect(overrideErrorText(t, 'robot', notReady)).toBe('override.waitingForFleet');
  });
});

describe('deliveryReasonKey', () => {
  it('says nothing while Fleet has the saved overrides', () => {
    expect(deliveryReasonKey(null)).toBeNull();
    expect(deliveryReasonKey({ fleet_ready: true, running: true, pending: false, failure: 'unreachable' })).toBeNull();
  });

  it('names why Fleet is behind, in words the locale has', () => {
    for (const failure of ['unreachable', 'refused', 'no_fleet'] as const) {
      const key = deliveryReasonKey({ fleet_ready: true, running: true, pending: true, failure });
      expect(key).toBe(`override.delivery.${failure}`);
      expect(ko.override.delivery[failure]).toBeTruthy();
    }
  });

  it('reads a pending send with no failure, or an unknown one, as still sending', () => {
    expect(deliveryReasonKey({ fleet_ready: true, running: true, pending: true })).toBe('override.delivery.sending');
    expect(deliveryReasonKey({ fleet_ready: true, running: true, pending: true, failure: 'later_reason' })).toBe(
      'override.delivery.sending',
    );
  });
});

// The screen reads delivery as a sequence of answers; a failed read is `undefined`.
function readAll(answers: readonly (OverrideDelivery | undefined)[]): DeliveryRead[] {
  const out: DeliveryRead[] = [];
  let read = NO_DELIVERY_READ;
  for (const answer of answers) {
    read = nextDeliveryRead(read, answer);
    out.push(read);
  }
  return out;
}

describe('delivery reads', () => {
  // One failed read in the middle of a backlog must neither look applied nor stop the re-reads,
  // or a recovered server would never be asked again.
  it('keeps warning and polling through a failed read until Fleet confirms', () => {
    const reads = readAll([{ fleet_ready: true, running: true, pending: true }, undefined, { fleet_ready: true, running: true, pending: true }, { fleet_ready: true, running: true, pending: false }]);
    const warned = reads.map((r) => deliveryReasonKey(r.delivery, r.unknown) !== null);
    const polled = reads.map(pollsDelivery);
    expect(warned).toEqual([true, true, true, false]);
    expect(polled).toEqual([true, true, true, false]);
  });

  it('reads a failed read as unknown, not as the last answer', () => {
    const [, failed] = readAll([{ fleet_ready: true, running: true, pending: true, failure: 'unreachable' }, undefined]);
    expect(deliveryReasonKey(failed.delivery, failed.unknown)).toBe('override.delivery.unknown');
  });

  // A write is followed by a read; if that read fails, the earlier "applied" no longer covers
  // the new layer.
  it('does not trust an earlier confirmation once a read fails', () => {
    const [, failed] = readAll([{ fleet_ready: true, running: true, pending: false }, undefined]);
    expect(deliveryReasonKey(failed.delivery, failed.unknown)).not.toBeNull();
    expect(pollsDelivery(failed)).toBe(true);
  });

  it('has the unknown wording in every locale', () => {
    for (const locale of [ko, en, zh]) {
      const d = locale.override.delivery as Record<string, string>;
      expect(d.unknown).toBeTruthy();
      expect(d.unknownTitle).toBeTruthy();
      expect(d.unknownPill).toBeTruthy();
    }
  });
});

describe('effectiveEnabled', () => {
  it('an override wins over the design value', () => {
    const map = toOverrideMap([row('link', 'L1', false)]);
    expect(effectiveEnabled(map, 'link', 'L1', true)).toBe(false);
  });

  // Overrides are not disable-only: the site can re-enable something disabled in the design,
  // and that direction wins by the same rule.
  it('re-enabling something disabled in the design follows the same rule', () => {
    const map = toOverrideMap([row('node', 'N9', true)]);
    expect(effectiveEnabled(map, 'node', 'N9', false)).toBe(true);
  });

  it('falls back to the design value without an override', () => {
    const map = toOverrideMap([row('link', 'L1', false)]);
    expect(effectiveEnabled(map, 'link', 'L2', true)).toBe(true);
    expect(effectiveEnabled(map, 'link', 'L3', false)).toBe(false);
  });

  // A zone and a node may share an id string, so the key must include the kind.
  it('does not mix kinds that share an id', () => {
    const map = toOverrideMap([row('zone', 'A', false)]);
    expect(effectiveEnabled(map, 'zone', 'A', true)).toBe(false);
    expect(effectiveEnabled(map, 'node', 'A', true)).toBe(true);
  });

  // The first colon is the separator, so a colon inside the id cannot collide with another pair.
  it('keys stay distinct when the id contains a colon', () => {
    const map = toOverrideMap([row('robot', 'AMR:07', false), row('robot', 'AMR', true)]);
    expect(effectiveEnabled(map, 'robot', 'AMR:07', true)).toBe(false);
    expect(effectiveEnabled(map, 'robot', 'AMR', false)).toBe(true);
  });

  // An unknown kind drops only that row; failing the whole list on one row would turn a
  // forward-compatible server extension into an outage.
  it('drops rows of unknown kinds and keeps the known ones', () => {
    const map = toOverrideMap([row('aisle', 'X', false), row('port', 'P1', false)]);
    expect(map.size).toBe(1);
    expect(effectiveEnabled(map, 'port', 'P1', true)).toBe(false);
  });
});

describe('overrideOf', () => {
  it('returns the matching row, which carries reason, author and time for the popup', () => {
    const withReason: SolutionOverride = {
      ...row('equipment', 'EQ1', false),
      reason: '컨베이어 수리',
      changed_by_name: 'kim',
    };
    const map = toOverrideMap([withReason]);
    expect(overrideOf(map, 'equipment', 'EQ1')?.reason).toBe('컨베이어 수리');
    expect(overrideOf(map, 'equipment', 'EQ2')).toBeUndefined();
  });
});

describe('isOverridePending', () => {
  it('locks only objects with a write in flight', () => {
    const pending = new Set(['link:L1']);
    expect(isOverridePending(pending, 'link', 'L1')).toBe(true);
    expect(isOverridePending(pending, 'link', 'L2')).toBe(false);
    expect(isOverridePending(pending, 'node', 'L1')).toBe(false);
  });
});

// ADR-084: until Fleet has taken the solution's start the switch is disabled with a reason, the
// state is re-read until it is ready, and the server's refusal for it reads the same way.
describe('waiting for Fleet', () => {
  const read = (fleet_ready: boolean, running = true): DeliveryRead => ({
    delivery: { fleet_ready, running, pending: false },
    unknown: false,
  });

  it('disables the switch, saying it waits for Fleet, until a read says Fleet is ready', () => {
    expect(fleetReady(read(false))).toBe(false);
    expect(overrideBlockKey(true, fleetReady(read(false)))).toBe('override.waitingForFleet');
    expect(pollsDelivery(read(false))).toBe(true);
    expect(fleetReady(read(true))).toBe(true);
    expect(overrideBlockKey(true, fleetReady(read(true)))).toBeNull();
    expect(pollsDelivery(read(true))).toBe(false);
  });

  it('does not re-read a stopped solution, which has no start to wait for', () => {
    expect(fleetReady(read(false, false))).toBe(false);
    expect(pollsDelivery(read(false, false))).toBe(false);
    expect(pollsDelivery(read(false, true))).toBe(true);
  });

  it('names a missing permission before a fleet that is starting', () => {
    expect(overrideBlockKey(false, false)).toBe('override.needManager');
    expect(overrideBlockKey(false, true)).toBe('override.needManager');
  });

  it('reads the server refusing a write for it the same way', () => {
    const refused = new ApiError(409, 'the fleet is not ready', {
      reason_code: 'fleet_not_ready',
      reason_params: {},
    });
    expect(isFleetNotReady(refused)).toBe(true);
    expect(isFleetNotReady(new ApiError(409, 'other', { reason_code: 'fleet_busy' }))).toBe(false);
    expect(isFleetNotReady(new Error('fleet_not_ready'))).toBe(false);
    for (const before of [NO_DELIVERY_READ, read(true)]) {
      const after = withFleetNotReady(before);
      expect(fleetReady(after)).toBe(false);
      expect(overrideBlockKey(true, fleetReady(after))).toBe('override.waitingForFleet');
    }
  });

  it('has the waiting wording in every locale', () => {
    for (const locale of [ko, en, zh]) {
      expect((locale.override as Record<string, unknown>).waitingForFleet).toBeTruthy();
    }
  });
});
