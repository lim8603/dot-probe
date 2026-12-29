import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { importLater } from './laterFiles';

const answer = (status: number) => new Response('x', { status });

describe('importLater', () => {
  const ask = vi.fn<(url: string) => Promise<Response>>();
  const load = vi.fn(() => Promise.resolve('screen'));
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal('fetch', ask);
    ask.mockReset();
    load.mockClear();
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('imports only after every file is here, one that failed once asked for again', async () => {
    ask.mockRejectedValueOnce(new TypeError('Failed to fetch')).mockImplementation(async () => answer(200));
    const opened = importLater('a', load, { a: ['a1.js', 'a1.css'] });
    await vi.advanceTimersByTimeAsync(400);
    expect(load).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(200);
    await expect(opened).resolves.toBe('screen');
    expect(ask.mock.calls.map(([url]) => url)).toEqual(['/a1.js', '/a1.css', '/a1.js']);
  });

  it('does not import what does not come, and fetches it anew when next opened', async () => {
    ask.mockRejectedValue(new TypeError('Failed to fetch'));
    const opened = importLater('b', load, { b: ['b1.js'] }).catch((error: Error) => error.message);
    await vi.advanceTimersByTimeAsync(3_000);
    await expect(opened).resolves.toBe('Failed to fetch');
    expect(load).not.toHaveBeenCalled();

    ask.mockImplementation(async () => answer(200));
    await expect(importLater('b', load, { b: ['b1.js'] })).resolves.toBe('screen');
  });

  it('asks once for a file the server does not have, and again for one it could not give just now', async () => {
    ask.mockImplementation(async () => answer(404));
    await expect(importLater('c', load, { c: ['c1.js'] })).rejects.toThrow('404');
    expect(ask).toHaveBeenCalledTimes(1);

    ask.mockReset();
    ask.mockResolvedValueOnce(answer(503)).mockImplementation(async () => answer(200));
    const opened = importLater('c', load, { c: ['c1.js'] });
    await vi.advanceTimersByTimeAsync(600);
    await expect(opened).resolves.toBe('screen');
  });

  it('fetches a file two parts share once, and only imports a part without a list', async () => {
    ask.mockImplementation(async () => answer(200));
    const list = { d: ['shared.js', 'd1.js'], e: ['shared.js'] };
    await Promise.all([importLater('d', load, list), importLater('e', load, list), importLater('f', load, list)]);
    expect(ask.mock.calls.map(([url]) => url)).toEqual(['/shared.js', '/d1.js']);
    expect(load).toHaveBeenCalledTimes(3);
  });
});
