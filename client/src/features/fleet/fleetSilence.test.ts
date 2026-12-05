import { describe, expect, it } from 'vitest';
import reducer, { connectionStatusChanged, fleetUpdateReceived } from './fleetSlice';
import { FLEET_SILENCE_MS, fleetSilentForMs } from './fleetSilence';
import type { FleetUpdate } from './fleetTypes';

const frame = { sim_time_ms: 1, wall_time_ms: 1, robots: [], events: [] } as unknown as FleetUpdate;

describe('fleetSilentForMs', () => {
  it('is null while frames keep coming', () => {
    expect(fleetSilentForMs('connected', 1_000, 1_000 + FLEET_SILENCE_MS - 1)).toBeNull();
  });

  it('counts the gap once an open socket has been quiet for the threshold', () => {
    expect(fleetSilentForMs('connected', 1_000, 1_000 + FLEET_SILENCE_MS)).toBe(FLEET_SILENCE_MS);
    expect(fleetSilentForMs('connected', 1_000, 61_000)).toBe(60_000);
  });

  it('leaves a socket that is not open to the connection line', () => {
    for (const status of ['connecting', 'disconnected', 'refused'] as const) {
      expect(fleetSilentForMs(status, 1_000, 99_000)).toBeNull();
    }
  });

  it('is null before anything was heard', () => {
    expect(fleetSilentForMs('connected', null, 99_000)).toBeNull();
  });
});

describe('heardAtMono', () => {
  it('is stamped by each frame', () => {
    const state = reducer(undefined, fleetUpdateReceived(frame));
    expect(state.heardAtMono).toEqual(expect.any(Number));
  });

  it('is stamped when the socket opens, so a fleet that never sends a frame is caught too', () => {
    const state = reducer(undefined, connectionStatusChanged('connected'));
    expect(state.heardAtMono).toEqual(expect.any(Number));
  });

  it('is cleared when the socket is not open', () => {
    const open = reducer(undefined, fleetUpdateReceived(frame));
    expect(reducer(open, connectionStatusChanged('disconnected')).heardAtMono).toBeNull();
    expect(reducer(open, connectionStatusChanged('connecting')).heardAtMono).toBeNull();
  });
});
