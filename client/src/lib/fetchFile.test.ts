import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { fetchFile, FileGone, ServerSilent } from './fetchFile';

type Ask = (url: string, init: { signal: AbortSignal }) => Promise<Response>;

/** Never answers, as a link that loses every packet, until it is given up. */
const silent: Ask = (_url, { signal }) =>
  new Promise((_, reject) => signal.addEventListener('abort', () => reject(signal.reason as Error)));

/** Answers at once with a body of `chunks` pieces, one every `every` ms; a body with no end stops after them. */
const body = (chunks: number, every: number, ends = true): Ask => (_url, { signal }) => {
  let sent = 0;
  const stream = new ReadableStream<Uint8Array>({
    start(out) {
      signal.addEventListener('abort', () => out.error(signal.reason));
      const next = () => {
        if (signal.aborted) return;
        if (sent === chunks) {
          if (ends) out.close();
          return;
        }
        sent += 1;
        out.enqueue(new Uint8Array(1));
        setTimeout(next, every);
      };
      next();
    },
  });
  return Promise.resolve(new Response(stream));
};

describe('fetchFile', () => {
  const ask = vi.fn<Ask>();
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal('fetch', ask);
    ask.mockReset();
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  /** How `asked` ended and when, ms from now. */
  const outcome = (asked: Promise<void>) => {
    const from = performance.now();
    return asked.then(
      () => ({ end: 'here' as unknown, at: performance.now() - from }),
      (error: unknown) => ({ end: error, at: performance.now() - from }),
    );
  };

  it('gives a silent server up within seconds, having asked it twice', async () => {
    ask.mockImplementation(silent);
    const ended = outcome(fetchFile('/a.js'));
    await vi.advanceTimersByTimeAsync(30_000);
    const { end, at } = await ended;
    expect(end).toBeInstanceOf(ServerSilent);
    expect(at).toBeLessThan(7_500);
    expect(ask).toHaveBeenCalledTimes(2);
  });

  it('rides out one silence', async () => {
    ask.mockImplementationOnce(silent).mockImplementation(body(1, 0));
    const ended = outcome(fetchFile('/b.js'));
    await vi.advanceTimersByTimeAsync(10_000);
    expect(await ended).toMatchObject({ end: 'here' });
  });

  it('waits for a file that comes slowly, however long, and asks again for one that stops midway', async () => {
    ask.mockImplementation(body(20, 2_000));
    const slow = outcome(fetchFile('/c.js'));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(await slow).toMatchObject({ end: 'here' });
    expect(ask).toHaveBeenCalledTimes(1);

    ask.mockReset();
    ask.mockImplementationOnce(body(2, 100, false)).mockImplementation(body(3, 100));
    const stopped = outcome(fetchFile('/d.js'));
    await vi.advanceTimersByTimeAsync(10_000);
    expect(await stopped).toMatchObject({ end: 'here' });
    expect(ask).toHaveBeenCalledTimes(2);
  });

  it('does not give up a file that waits its turn behind one that is coming', async () => {
    ask.mockImplementation((url, init) =>
      url === '/first.js'
        ? body(10, 1_000)(url, init)
        : new Promise((resolve) => setTimeout(() => resolve(new Response('x')), 9_000)),
    );
    const both = Promise.all([outcome(fetchFile('/first.js')), outcome(fetchFile('/queued.js'))]);
    await vi.advanceTimersByTimeAsync(30_000);
    expect((await both).map((o) => o.end)).toEqual(['here', 'here']);
    expect(ask).toHaveBeenCalledTimes(2);
  });

  it('asks once for a file the server does not have, and again for one it could not give just now', async () => {
    ask.mockImplementation(async () => new Response('', { status: 404 }));
    expect((await outcome(fetchFile('/gone.js'))).end).toBeInstanceOf(FileGone);
    expect(ask).toHaveBeenCalledTimes(1);

    ask.mockReset();
    ask.mockImplementationOnce(async () => new Response('', { status: 503 })).mockImplementation(async () => new Response('x'));
    const later = outcome(fetchFile('/busy.js'));
    await vi.advanceTimersByTimeAsync(1_000);
    expect(await later).toMatchObject({ end: 'here' });
  });
});
