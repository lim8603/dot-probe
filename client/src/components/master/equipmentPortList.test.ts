import { describe, expect, it } from 'vitest';

import { pickProtocol, withExecutor, withPauseLimit, withRetries, withStageTimeouts } from './equipmentPortList';

describe('port protocol edits keep the executor and the retries', () => {
  const fleet = { protocol_id: 'p-1', executor: 'fleet' as const, timeout_overrides: { '2': 240 } };

  it('keeps the executor and drops the timeouts when another protocol is picked', () => {
    expect(pickProtocol(fleet, 'p-2')).toEqual({ protocol_id: 'p-2', executor: 'fleet' });
    expect(pickProtocol({ protocol_id: 'p-1', retries: 2 }, 'p-2')).toEqual({ protocol_id: 'p-2', retries: 2 });
    expect(pickProtocol({ protocol_id: 'p-1' }, 'p-2')).toEqual({ protocol_id: 'p-2' });
    expect(pickProtocol(fleet, '')).toBeNull();
  });

  it('keeps the executor when the stage timeouts change, and drops an emptied timeout map', () => {
    expect(withStageTimeouts(fleet, { '3': 60 })).toEqual({
      protocol_id: 'p-1',
      executor: 'fleet',
      timeout_overrides: { '3': 60 },
    });
    expect(withStageTimeouts(fleet, {})).toEqual({ protocol_id: 'p-1', executor: 'fleet' });
    expect(withStageTimeouts({ protocol_id: 'p-1', retries: 2 }, { '3': 60 })).toEqual({
      protocol_id: 'p-1',
      retries: 2,
      timeout_overrides: { '3': 60 },
    });
  });
});

describe('port executor and retries', () => {
  const base = { protocol_id: 'p-1', timeout_overrides: { '2': 240 } };

  it('writes the fleet executor and leaves the robot default unwritten', () => {
    expect(withExecutor(base, 'fleet')).toEqual({ ...base, executor: 'fleet' });
    expect(withExecutor({ ...base, executor: 'fleet' }, 'robot')).toEqual(base);
  });

  it('keeps a whole retry count in 0..255 and leaves zero or an empty field unwritten', () => {
    expect(withRetries(base, '3')).toEqual({ ...base, retries: 3 });
    expect(withRetries({ ...base, retries: 3 }, '')).toEqual(base);
    expect(withRetries({ ...base, retries: 3 }, '0')).toEqual(base);
    expect(withRetries(base, '2.7')).toEqual({ ...base, retries: 2 });
    expect(withRetries(base, '999')).toEqual({ ...base, retries: 255 });
    expect(withRetries({ ...base, retries: 3 }, '-1')).toEqual(base);
    expect(withRetries({ ...base, retries: 3 }, 'x')).toEqual(base);
  });
});

describe('port pause limit', () => {
  const base = { protocol_id: 'p-1', executor: 'fleet' as const };

  it('survives picking another protocol, as the executor and the retries do', () => {
    expect(pickProtocol({ ...base, pause_limit_s: 90 }, 'p-2')).toEqual({ protocol_id: 'p-2', executor: 'fleet', pause_limit_s: 90 });
  });

  it('keeps whole seconds of at least one and leaves an empty field unset, the robot then using its own limit', () => {
    expect(withPauseLimit(base, '90')).toEqual({ ...base, pause_limit_s: 90 });
    expect(withPauseLimit(base, '90.6')).toEqual({ ...base, pause_limit_s: 90 });
    expect(withPauseLimit({ ...base, pause_limit_s: 90 }, '')).toEqual(base);
    // Zero would fail every pause the moment it began; the server refuses it, so it is not written.
    expect(withPauseLimit({ ...base, pause_limit_s: 90 }, '0')).toEqual(base);
    expect(withPauseLimit({ ...base, pause_limit_s: 90 }, 'x')).toEqual(base);
    // The contract holds a 32-bit count of seconds; more would fail the whole equipment save.
    expect(withPauseLimit(base, '4294967295')).toEqual({ ...base, pause_limit_s: 4294967295 });
    expect(withPauseLimit(base, '4294967296')).toEqual({ ...base, pause_limit_s: 4294967295 });
  });
});
