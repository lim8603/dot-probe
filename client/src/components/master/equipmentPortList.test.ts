import { describe, expect, it } from 'vitest';

import { pickProtocol, withStageTimeouts } from './equipmentPortList';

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
