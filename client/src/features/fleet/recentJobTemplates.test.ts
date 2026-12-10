import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { RECENT_TEMPLATES_MAX, rememberTemplate, storedRecentTemplates } from './recentJobTemplates';

describe('recent job templates', () => {
  const data = new Map<string, string>();
  beforeEach(() => {
    data.clear();
    vi.stubGlobal('localStorage', {
      getItem: (k: string) => data.get(k) ?? null,
      setItem: (k: string, v: string) => void data.set(k, v),
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it('loses only the memory when storage is closed', () => {
    vi.stubGlobal('localStorage', undefined);
    expect(storedRecentTemplates()).toEqual([]);
    expect(rememberTemplate('a', [])).toEqual(['a']);
  });

  it('starts empty', () => {
    expect(storedRecentTemplates()).toEqual([]);
  });

  it('puts the last ordered first and keeps each once', () => {
    let list = rememberTemplate('a', []);
    list = rememberTemplate('b', list);
    list = rememberTemplate('a', list);
    expect(list).toEqual(['a', 'b']);
    expect(storedRecentTemplates()).toEqual(['a', 'b']);
  });

  it('keeps only the newest few', () => {
    let list: string[] = [];
    for (let i = 0; i < RECENT_TEMPLATES_MAX + 2; i++) list = rememberTemplate(`t${i}`, list);
    expect(list).toHaveLength(RECENT_TEMPLATES_MAX);
    expect(list[0]).toBe(`t${RECENT_TEMPLATES_MAX + 1}`);
  });

  it('reads anything unreadable as empty', () => {
    localStorage.setItem('probe.fleet.recentJobTemplates', '{not json');
    expect(storedRecentTemplates()).toEqual([]);
    localStorage.setItem('probe.fleet.recentJobTemplates', JSON.stringify([1, '', 'ok']));
    expect(storedRecentTemplates()).toEqual(['ok']);
  });
});
