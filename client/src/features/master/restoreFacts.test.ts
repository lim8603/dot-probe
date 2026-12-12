import { describe, expect, it } from 'vitest';
import type { components } from '../../api/types';
import { restoreFacts } from './restoreFacts';

type Counters = components['schemas']['RobotCountersView'];

const view = (extra: Partial<Counters>): Counters => ({
  robot_instance_id: '00000000-0000-0000-0000-000000000001',
  serial_number: 'R-1',
  reported: false,
  robot: [],
  parts: [],
  restorable: false,
  previous_restore_unknown: false,
  unknown_restores: 0,
  overlapped_restores: [],
  ...extra,
});

describe('restoreFacts', () => {
  it('reads why a waiting restore cannot go now, and an earlier restore not yet known', () => {
    const facts = restoreFacts(view({ restore_blocked: 'not_connected', previous_restore_unknown: true, unknown_restores: 1 }));
    expect(facts).toEqual({ blocked: 'not_connected', previousUnknown: true, unknownRestores: 1, overlapped: [] });
    expect(restoreFacts(view({ restore_blocked: 'needs_update' })).blocked).toBe('needs_update');
  });

  it('counts an earlier restore not yet known as one the restore window warns of', () => {
    expect(restoreFacts(view({ unknown_restores: 2 }))).toMatchObject({ previousUnknown: true, unknownRestores: 2 });
  });

  it('carries the earlier restores a later one overlapped', () => {
    expect(restoreFacts(view({ overlapped_restores: ['u', 'v'] })).overlapped).toEqual(['u', 'v']);
  });

  it('tells nothing when there is nothing to tell', () => {
    expect(restoreFacts(view({}))).toEqual({ blocked: null, previousUnknown: false, unknownRestores: 0, overlapped: [] });
  });

  it('does not show a reason it does not know as one it does', () => {
    expect(restoreFacts(view({ restore_blocked: 'something_new' })).blocked).toBeNull();
    expect(restoreFacts(view({ restore_blocked: null })).blocked).toBeNull();
  });
});
