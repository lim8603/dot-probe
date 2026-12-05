import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fetchTimelineThroughput } from './fleetOpsHistory';
import { fetchRewindManifest, fetchRewindMarks } from './fleetRewind';
import { fetchFleetRunStatus } from './fleetRunApi';
import { fetchHeldMissions, fetchUnreadableOrders } from './heldApi';
import { fetchWorldStatus } from './worldApi';

const recoverFleetSession = vi.hoisted(() => vi.fn<() => Promise<string | null>>());
vi.mock('../../api/client', () => ({ recoverFleetSession }));

/**
 * The reads the console repeats on a timer must hand the poll's signal to `fetch`: a fleet that
 * takes the connection and never answers would otherwise keep every round's request open, each
 * holding the screen state it was sent from.
 */
describe('fleet reads polled on a timer take a signal', () => {
  const fetchMock = vi.fn<typeof fetch>();
  beforeEach(() => {
    fetchMock.mockReset();
    fetchMock.mockImplementation(async () => new Response('{}', { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);
  });
  afterEach(() => vi.unstubAllGlobals());

  const signalSent = () => (fetchMock.mock.calls[0]?.[1] as RequestInit | undefined)?.signal;
  const base = 'http://fleet:8081';

  it.each([
    ['timeline throughput', (s: AbortSignal) => fetchTimelineThroughput(base, 't', {}, { signal: s })],
    ['held missions', (s: AbortSignal) => fetchHeldMissions('t', { signal: s })],
    ['unreadable orders', (s: AbortSignal) => fetchUnreadableOrders('t', { signal: s })],
    ['world', (s: AbortSignal) => fetchWorldStatus('t', { signal: s })],
    ['run status', (s: AbortSignal) => fetchFleetRunStatus('t', 'ws://fleet:8081/ws', { signal: s })],
    ['rewind manifest', (s: AbortSignal) => fetchRewindManifest(`${base}/rewind`, 't', { signal: s })],
    ['rewind marks', (s: AbortSignal) => fetchRewindMarks(`${base}/rewind`, 't', 0, 1000, 4, { signal: s })],
  ])('%s', async (_name, read) => {
    const signal = new AbortController().signal;
    await read(signal).catch(() => undefined);
    expect(signalSent()).toBe(signal);
  });
});
