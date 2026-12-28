import { describe, expect, it } from 'vitest';

import { opsGate, opsReason } from './swPackageMeta';

describe('opsGate', () => {
  it('opens start and closes stop on a crash loop, with the reason for stop', () => {
    const gate = opsGate('CrashLoop');
    expect(gate.start).toBe(true);
    expect(gate.update).toBe(true);
    expect(gate.stop).toBe(false);
    expect(opsReason('CrashLoop', 'stop')).toBe('crashLoopStopped');
  });

  it('leaves only observe open on a row it cannot reach', () => {
    expect(opsGate('Unreachable')).toEqual({
      observe: true,
      install: false,
      start: false,
      stop: false,
      update: false,
    });
  });
});
