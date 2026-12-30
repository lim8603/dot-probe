import { afterEach, describe, expect, it, vi } from 'vitest';

import type { AlarmLive, SlotLive } from './fleetTypes';
import { PAYLOAD_MISMATCH_CODE, carriesAfter, deckHolds, ladenSlots, payloadMark, robotPayload, sensorApart, settleRobotPayload } from './payloadMemory';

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
      deck: null,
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
    expect(payloadMark({ aboard: true, sensor: false, mismatch: 'missing', deck: null })).toBe('mismatch');
    expect(payloadMark({ aboard: true, sensor: true, mismatch: null, deck: null })).toBe('laden');
    expect(payloadMark({ aboard: false, sensor: null, mismatch: null, deck: null })).toBeNull();
    expect(payloadMark(null)).toBeNull();
  });
});

describe('a robot of several slots', () => {
  const slot = (name: string, carrying: SlotLive['carrying'], payload_aboard = carrying === 'present'): SlotLive => ({
    slot: name,
    carrying,
    payload_aboard,
  });
  const of = (payloadAboard: boolean, deck: SlotLive[], payloadInNoSlot?: boolean) =>
    robotPayload({ robotId: 'r1', payloadAboard, payloadInNoSlot, load: null, deck }, []);

  it('counts the slots that hold a payload, picked up by work under way as well', () => {
    const working = of(false, [slot('A1', 'present', false), slot('A2', 'absent')]);
    expect(payloadMark(working)).toBe('laden');
    expect(ladenSlots(working)).toBe('1/2');
    expect(ladenSlots(robotPayload({ robotId: 'r1', payloadAboard: true, load: null }, []))).toBeNull();
  });

  it('marks nothing for slots nobody knows of, and has them seen all the same', () => {
    const noSensors = of(false, [slot('A1', 'unknown'), slot('A2', 'unknown')]);
    expect(payloadMark(noSensors)).toBeNull();
    expect(deckHolds(noSensors!.deck!)).toBe(true);
    expect(deckHolds(of(false, [slot('A1', 'absent')])!.deck!)).toBe(false);
  });

  it('tells what a sensor reads only where the fleet judges otherwise, or nothing', () => {
    expect(sensorApart({ ...slot('A1', 'present'), load: true })).toBeNull();
    expect(sensorApart({ ...slot('A1', 'present'), load: false })).toBe(false);
    expect(sensorApart({ ...slot('A1', 'unknown'), load: true })).toBe(true);
    expect(sensorApart({ ...slot('A1', 'unknown'), load: false })).toBe(false);
    expect(sensorApart({ ...slot('A1', 'unknown'), load: null })).toBeNull();
  });

  it('says a payload remembered in no slot is aboard without a place', () => {
    const nowhere = of(true, [slot('A1', 'unknown'), slot('A2', 'unknown')], true);
    expect(nowhere!.deck!.unplaced).toBe(true);
    expect(payloadMark(nowhere)).toBe('laden');
    expect(ladenSlots(nowhere)).toBeNull();
    // Beside one whose slot is known too.
    expect(of(true, [slot('A1', 'present'), slot('A2', 'unknown')], true)!.deck!.unplaced).toBe(true);
    expect(of(true, [slot('A1', 'present'), slot('A2', 'absent')])!.deck!.unplaced).toBe(false);
  });
});

describe('carriesAfter', () => {
  const slot = (name: string, payload_aboard: boolean): SlotLive => ({
    slot: name,
    payload_aboard,
    carrying: payload_aboard ? 'present' : 'absent',
  });
  const robot = (payloadAboard: boolean, ...deck: SlotLive[]) =>
    robotPayload({ robotId: 'r1', payloadAboard, load: null, deck }, [])!;

  it('leaves the payload of another slot aboard when one is said to be empty', () => {
    const both = robot(true, slot('A1', true), slot('A2', true));
    expect(carriesAfter(both, { aboard: false, slot: 'A1' })).toBe(true);
    const one = robot(true, slot('A1', true), slot('A2', false));
    expect(carriesAfter(one, { aboard: false, slot: 'A2' })).toBe(true);
    expect(carriesAfter(one, { aboard: false, slot: 'A1' })).toBe(false);
  });

  it('leaves a payload nobody knows the slot of aboard', () => {
    const deck = [slot('A1', true), slot('A2', false)];
    const unplaced = robotPayload({ robotId: 'r1', payloadAboard: true, payloadInNoSlot: true, load: null, deck }, [])!;
    expect(carriesAfter(unplaced, { aboard: false, slot: 'A1' })).toBe(true);
  });

  it('goes by the word alone where it is on the whole robot, or on a payload found', () => {
    const both = robot(true, slot('A1', true), slot('A2', true));
    expect(carriesAfter(both, { aboard: false })).toBe(false);
    expect(carriesAfter(robot(false, slot('A1', false)), { aboard: true, slot: 'A1' })).toBe(true);
    expect(carriesAfter(robot(true), { aboard: false })).toBe(false);
  });
});

describe('settleRobotPayload', () => {
  afterEach(() => vi.restoreAllMocks());

  it('posts what the person says is aboard', async () => {
    const fetchMock = vi.fn().mockResolvedValue({ ok: true, status: 200, json: async () => ({ aboard: false }) });
    vi.stubGlobal('fetch', fetchMock);
    await expect(settleRobotPayload('r 1', { aboard: false }, 'tok')).resolves.toBe('settled');
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toMatch(/\/robots\/r%201\/payload$/);
    expect(init.method).toBe('POST');
    expect(JSON.parse(String(init.body))).toEqual({ aboard: false });
  });

  it('names the slot the word is on, and only where it is on one', async () => {
    const fetchMock = vi.fn().mockResolvedValue({ ok: true, status: 200, json: async () => ({ aboard: true, slot: 'A1' }) });
    vi.stubGlobal('fetch', fetchMock);
    await expect(settleRobotPayload('r1', { aboard: false, slot: 'A1' }, 'tok')).resolves.toBe('settled');
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toEqual({ aboard: false, slot: 'A1' });
  });

  // A refusal is the normal way to the robot's own work, not a failure.
  it.each(['held', 'under_way'])('answers the work a 409 names: %s', async (code) => {
    const body = JSON.stringify({ error: 'busy', reason_code: code });
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => body }));
    await expect(settleRobotPayload('r1', { aboard: true }, 'tok')).resolves.toBe(code);
  });

  it('answers refused on a 409 whose reason it does not know', async () => {
    const body = JSON.stringify({ error: 'busy', reason_code: 'other' });
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => body }));
    await expect(settleRobotPayload('r1', { aboard: true }, 'tok')).resolves.toBe('refused');
  });

  it('answers refused on a 409 whose body is not JSON', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => 'Conflict' }));
    await expect(settleRobotPayload('r1', { aboard: true }, 'tok')).resolves.toBe('refused');
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => '' }));
    await expect(settleRobotPayload('r1', { aboard: true }, 'tok')).resolves.toBe('refused');
  });

  it('throws the server reason on anything else', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 404, text: async () => 'no such robot' }));
    await expect(settleRobotPayload('r1', { aboard: true }, 'tok')).rejects.toThrow('no such robot');
  });
});
