import { afterEach, describe, expect, it, vi } from 'vitest';

import type { AlarmLive } from './fleetTypes';
import { PAYLOAD_MISMATCH_CODE, payloadMark, robotPayload, settleRobotPayload } from './payloadMemory';

const recoverFleetSession = vi.hoisted(() => vi.fn<() => Promise<string | null>>());
vi.mock('../../api/client', () => ({ recoverFleetSession }));

const alarm = (source: string, code: string, params: Record<string, string> = {}): AlarmLive => ({
  source,
  code,
  grade: 'Warning',
  message: '',
  recovery: 'None',
  origin: 'Fleet',
  raised_at_ms: 0,
  params,
});

describe('robotPayload', () => {
  it('is null on a frame recorded before the fleet sent its memory', () => {
    expect(robotPayload({ robotId: 'r1', payloadAboard: undefined, load: null }, [])).toBeNull();
  });

  it('reads memory and sensor apart, a missing sensor as none', () => {
    expect(robotPayload({ robotId: 'r1', payloadAboard: true, load: null }, [])).toEqual({
      aboard: true,
      sensor: null,
      mismatch: null,
    });
  });

  // The fleet judges only a robot with no work under way; a working robot's sensor reads ahead of its
  // step, so a disagreement the fleet has not raised is not one.
  it('takes the mismatch from the fleet alarm, not from comparing memory and sensor', () => {
    const working = { robotId: 'r1', payloadAboard: false, load: true };
    expect(robotPayload(working, [])?.mismatch).toBeNull();
    const raised = [alarm('r1', PAYLOAD_MISMATCH_CODE, { variant: 'unexpected' })];
    expect(robotPayload(working, raised)?.mismatch).toBe('unexpected');
  });

  it("reads only this robot's alarm", () => {
    const other = [alarm('r2', PAYLOAD_MISMATCH_CODE, { variant: 'missing' }), alarm('r1', 'robot_offline')];
    expect(robotPayload({ robotId: 'r1', payloadAboard: true, load: false }, other)?.mismatch).toBeNull();
  });

  it('falls back to the memory when the alarm names no variant', () => {
    const raised = [alarm('r1', PAYLOAD_MISMATCH_CODE)];
    expect(robotPayload({ robotId: 'r1', payloadAboard: true, load: false }, raised)?.mismatch).toBe('missing');
    expect(robotPayload({ robotId: 'r1', payloadAboard: false, load: true }, raised)?.mismatch).toBe('unexpected');
  });
});

describe('payloadMark', () => {
  it('puts a mismatch before a remembered payload and marks nothing for an empty robot', () => {
    expect(payloadMark({ aboard: true, sensor: false, mismatch: 'missing' })).toBe('mismatch');
    expect(payloadMark({ aboard: true, sensor: true, mismatch: null })).toBe('laden');
    expect(payloadMark({ aboard: false, sensor: null, mismatch: null })).toBeNull();
    expect(payloadMark(null)).toBeNull();
  });
});

describe('settleRobotPayload', () => {
  afterEach(() => vi.restoreAllMocks());

  it('posts what the person says is aboard', async () => {
    const fetchMock = vi.fn().mockResolvedValue({ ok: true, status: 200, json: async () => ({ aboard: false }) });
    vi.stubGlobal('fetch', fetchMock);
    await expect(settleRobotPayload('r 1', false, 'tok')).resolves.toBe('settled');
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toMatch(/\/robots\/r%201\/payload$/);
    expect(init.method).toBe('POST');
    expect(JSON.parse(String(init.body))).toEqual({ aboard: false });
  });

  // A refusal is the normal way to the robot's own work, not a failure.
  it.each(['held', 'under_way'])('answers the work a 409 names: %s', async (code) => {
    const body = JSON.stringify({ error: 'busy', reason_code: code });
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => body }));
    await expect(settleRobotPayload('r1', true, 'tok')).resolves.toBe(code);
  });

  it('answers refused on a 409 whose reason it does not know', async () => {
    const body = JSON.stringify({ error: 'busy', reason_code: 'other' });
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => body }));
    await expect(settleRobotPayload('r1', true, 'tok')).resolves.toBe('refused');
  });

  it('answers refused on a 409 whose body is not JSON', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => 'Conflict' }));
    await expect(settleRobotPayload('r1', true, 'tok')).resolves.toBe('refused');
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => '' }));
    await expect(settleRobotPayload('r1', true, 'tok')).resolves.toBe('refused');
  });

  it('throws the server reason on anything else', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 404, text: async () => 'no such robot' }));
    await expect(settleRobotPayload('r1', true, 'tok')).rejects.toThrow('no such robot');
  });
});
