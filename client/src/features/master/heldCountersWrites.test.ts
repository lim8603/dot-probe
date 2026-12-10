import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { heldWrite, holdWrite, releaseWrite } from './heldCountersWrites';

describe('heldCountersWrites', () => {
  const data = new Map<string, string>();
  beforeEach(() => {
    data.clear();
    vi.stubGlobal('localStorage', {
      getItem: (k: string) => data.get(k) ?? null,
      setItem: (k: string, v: string) => void data.set(k, v),
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it('keeps a write per robot and kind until it is released', () => {
    holdWrite('r1', 'replace', { requestId: 'id-1', body: { part: 'brake', serial: null } });
    holdWrite('r1', 'baseline', { requestId: 'id-2', body: {} });
    expect(heldWrite('r1', 'replace')).toEqual({ requestId: 'id-1', body: { part: 'brake', serial: null } });
    expect(heldWrite('r2', 'replace')).toBeNull();

    releaseWrite('r1', 'replace');
    expect(heldWrite('r1', 'replace')).toBeNull();
    expect(heldWrite('r1', 'baseline')?.requestId).toBe('id-2');
  });

  it('reads a damaged store as holding nothing', () => {
    localStorage.setItem('probe.counters.heldWrites', '[1,2]');
    expect(heldWrite('r1', 'replace')).toBeNull();
    localStorage.setItem('probe.counters.heldWrites', JSON.stringify({ 'r1:replace': { requestId: 7 } }));
    expect(heldWrite('r1', 'replace')).toBeNull();
  });
});
