import { afterEach, describe, expect, it, vi } from 'vitest';

import type { AlarmLive, ZoneLive } from './fleetTypes';
import {
  DOOR_LEFT_OPEN_CODE,
  confirmDoorClosed,
  doorHolders,
  doorLeftOpen,
  doorOfZone,
  isDoor,
} from './doors';

const alarm = (code: string, source: string): AlarmLive => ({
  source,
  code,
  grade: 'Warning',
  message: '',
  recovery: 'Auto',
  origin: 'Control',
  raised_at_ms: 0,
  params: {},
  category: null,
});

describe('doors', () => {
  it('tells a door by its type, whatever the case', () => {
    expect(isDoor({ equipment_type: 'Door' })).toBe(true);
    expect(isDoor({ equipment_type: 'door' })).toBe(true);
    expect(isDoor({ equipment_type: 'Charger' })).toBe(false);
  });

  it('reads a door zone back to its placement and leaves other zones alone', () => {
    expect(doorOfZone('door:DR-1')).toBe('DR-1');
    expect(doorOfZone('AS-ZN-01')).toBeNull();
  });

  it('finds the left-open alarm against the door only', () => {
    const alarms = [alarm(DOOR_LEFT_OPEN_CODE, 'DR-2'), alarm('robot_payload_mismatch', 'DR-1')];
    expect(doorLeftOpen(alarms, 'DR-1')).toBeNull();
    expect(doorLeftOpen(alarms, 'DR-2')?.source).toBe('DR-2');
  });

  it('reads who holds the door zone, and nobody when the frame does not list it', () => {
    const zones: ZoneLive[] = [{ zone_id: 'door:DR-1', occupants: ['r1'], reserved: ['r2', 'r3'] }];
    expect(doorHolders(zones, 'DR-1')).toEqual({ occupants: ['r1'], reserved: ['r2', 'r3'] });
    expect(doorHolders(zones, 'DR-9')).toEqual({ occupants: [], reserved: [] });
  });
});

describe('confirmDoorClosed', () => {
  afterEach(() => vi.restoreAllMocks());

  it('posts to the door', async () => {
    const fetchMock = vi.fn().mockResolvedValue({ ok: true, status: 200, json: async () => ({ door: 'DR 1' }) });
    vi.stubGlobal('fetch', fetchMock);
    await expect(confirmDoorClosed('DR 1', 'tok')).resolves.toBe('confirmed');
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toMatch(/\/doors\/DR%201\/closed$/);
    expect(init.method).toBe('POST');
  });

  // Someone else got there first: nothing is left to confirm, which is not a failure.
  it('answers notOpen when no alarm stands any more', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => 'none' }));
    await expect(confirmDoorClosed('DR-1', 'tok')).resolves.toBe('notOpen');
  });

  it('throws the server reason on anything else', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 503, text: async () => 'fleet loop is not running' }));
    await expect(confirmDoorClosed('DR-1', 'tok')).rejects.toThrow('fleet loop is not running');
  });
});
