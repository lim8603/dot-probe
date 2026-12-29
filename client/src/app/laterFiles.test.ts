import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { importLater } from './laterFiles';

const here = async () => new Response('x');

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
    ask.mockRejectedValueOnce(new TypeError('Failed to fetch')).mockImplementation(here);
    const opened = importLater('a', load, { list: { a: ['a1.js', 'a1.css'] } });
    await vi.advanceTimersByTimeAsync(400);
    expect(load).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(200);
    await expect(opened).resolves.toBe('screen');
    expect(ask.mock.calls.map(([url]) => url)).toEqual(['/a1.js', '/a1.css', '/a1.js']);
  });

  it('does not import what does not come, and fetches it anew when next opened', async () => {
    ask.mockRejectedValue(new TypeError('Failed to fetch'));
    const opened = importLater('b', load, { list: { b: ['b1.js'] } }).catch((error: Error) => error.message);
    await vi.advanceTimersByTimeAsync(3_000);
    await expect(opened).resolves.toBe('Failed to fetch');
    expect(load).not.toHaveBeenCalled();

    ask.mockImplementation(here);
    await expect(importLater('b', load, { list: { b: ['b1.js'] } })).resolves.toBe('screen');
  });

  it('fetches a file two parts share once, and only imports a part without a list', async () => {
    ask.mockImplementation(here);
    const list = { d: ['shared.js', 'd1.js'], e: ['shared.js'] };
    await Promise.all([importLater('d', load, { list }), importLater('e', load, { list }), importLater('f', load, { list })]);
    expect(ask.mock.calls.map(([url]) => url)).toEqual(['/shared.js', '/d1.js']);
    expect(load).toHaveBeenCalledTimes(3);
  });

  it('asks for itself when anew, not waiting for an asking from before the link was back', async () => {
    ask.mockImplementationOnce(() => new Promise(() => undefined)).mockImplementation(here);
    const list = { g: ['g1.js'] };
    void importLater('g', load, { list }).catch(() => undefined);
    await expect(importLater('g', load, { list, anew: true })).resolves.toBe('screen');
    // Held now, whatever becomes of the first asking.
    await expect(importLater('g', load, { list })).resolves.toBe('screen');
    expect(ask).toHaveBeenCalledTimes(2);
  });
});
