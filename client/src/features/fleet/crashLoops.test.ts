import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { components } from '../../api/generated';
import { crashLoopCount, crashLoopInstalls, createCrashLoopWatch } from './crashLoops';

type SwInstance = components['schemas']['SwInstance'];

function install(id: string, host: string, packageName: string, extra: Partial<SwInstance> = {}): SwInstance {
  return {
    id,
    host_name: host,
    package_name: packageName,
    release_version: '1.2.0',
    state: 'CrashLoop',
    robot_serial_number: null,
    ...extra,
  } as SwInstance;
}

describe('crashLoopInstalls', () => {
  it('keeps crash-looping rows only, by host then package in name order', () => {
    const rows = [
      install('a', 'host-10', 'fleet'),
      install('b', 'host-2', 'robot', { robot_serial_number: 'AMR-02' }),
      install('c', 'host-2', 'agent', { state: 'Running' }),
      install('d', 'host-2', 'conduit'),
    ];
    expect(crashLoopInstalls(rows)).toEqual([
      { id: 'd', host: 'host-2', robot: null, packageName: 'conduit', version: '1.2.0' },
      { id: 'b', host: 'host-2', robot: 'AMR-02', packageName: 'robot', version: '1.2.0' },
      { id: 'a', host: 'host-10', robot: null, packageName: 'fleet', version: '1.2.0' },
    ]);
  });
});

describe('crashLoopCount', () => {
  it('adds nothing while the Solution server is unknown or not answered yet', () => {
    expect(crashLoopCount({ status: 'pending' })).toBe(0);
    expect(crashLoopCount({ status: 'unknown' })).toBe(0);
    expect(crashLoopCount({ status: 'known', installs: crashLoopInstalls([install('a', 'h', 'p')]) })).toBe(1);
  });
});

describe('createCrashLoopWatch', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('asks only while someone listens, once per round however many listen', async () => {
    const fetchRows = vi.fn(() => Promise.resolve([install('a', 'h', 'p')]));
    const watch = createCrashLoopWatch(fetchRows, 10_000, () => false);
    expect(fetchRows).not.toHaveBeenCalled();

    const offBell = watch.subscribe(() => {});
    const offTab = watch.subscribe(() => {});
    await vi.advanceTimersByTimeAsync(0);
    expect(fetchRows).toHaveBeenCalledTimes(1);
    expect(watch.get()).toMatchObject({ status: 'known', installs: [{ id: 'a' }] });

    await vi.advanceTimersByTimeAsync(10_000);
    expect(fetchRows).toHaveBeenCalledTimes(2);

    offBell();
    offTab();
    await vi.advanceTimersByTimeAsync(30_000);
    expect(fetchRows).toHaveBeenCalledTimes(2);
    expect(watch.get()).toEqual({ status: 'pending' });
  });

  it('reads a failed ask as unknown, not as no crash loop', async () => {
    const fetchRows = vi
      .fn<(signal: AbortSignal) => Promise<SwInstance[]>>()
      .mockResolvedValueOnce([install('a', 'h', 'p')])
      .mockRejectedValueOnce(new Error('503'));
    const watch = createCrashLoopWatch(fetchRows, 10_000, () => false);
    const off = watch.subscribe(() => {});
    await vi.advanceTimersByTimeAsync(0);
    expect(watch.get().status).toBe('known');

    await vi.advanceTimersByTimeAsync(10_000);
    expect(watch.get()).toEqual({ status: 'unknown' });
    off();
  });

  it('keeps the same answer object when nothing changed, so listeners do not re-render', async () => {
    const fetchRows = vi.fn(() => Promise.resolve([install('a', 'h', 'p')]));
    const watch = createCrashLoopWatch(fetchRows, 10_000, () => false);
    const listener = vi.fn();
    const off = watch.subscribe(listener);
    await vi.advanceTimersByTimeAsync(0);
    const first = watch.get();
    await vi.advanceTimersByTimeAsync(20_000);
    expect(fetchRows).toHaveBeenCalledTimes(3);
    expect(watch.get()).toBe(first);
    expect(listener).toHaveBeenCalledTimes(1);
    off();
  });

  it('does not ask while the tab is hidden', async () => {
    let hidden = true;
    const fetchRows = vi.fn(() => Promise.resolve([]));
    const watch = createCrashLoopWatch(fetchRows, 10_000, () => hidden);
    const off = watch.subscribe(() => {});
    await vi.advanceTimersByTimeAsync(20_000);
    expect(fetchRows).not.toHaveBeenCalled();

    hidden = false;
    await vi.advanceTimersByTimeAsync(10_000);
    expect(fetchRows).toHaveBeenCalledTimes(1);
    expect(watch.get()).toEqual({ status: 'known', installs: [] });
    off();
  });

  it('drops an answer that arrives after everyone stopped listening', async () => {
    let answer: (rows: SwInstance[]) => void = () => {};
    const fetchRows = vi.fn(
      () =>
        new Promise<SwInstance[]>((resolve) => {
          answer = resolve;
        }),
    );
    const watch = createCrashLoopWatch(fetchRows, 10_000, () => false);
    const off = watch.subscribe(() => {});
    off();
    answer([install('a', 'h', 'p')]);
    await vi.advanceTimersByTimeAsync(0);
    expect(watch.get()).toEqual({ status: 'pending' });
  });

  it('lets an ask from before a stop end without opening a second ask beside a newer one', async () => {
    const answers: Array<(rows: SwInstance[]) => void> = [];
    const fetchRows = vi.fn(
      () =>
        new Promise<SwInstance[]>((resolve) => {
          answers.push(resolve);
        }),
    );
    const watch = createCrashLoopWatch(fetchRows, 10_000, () => false);
    // A is out when the last listener leaves; a new listener starts B at once.
    watch.subscribe(() => {})();
    const off = watch.subscribe(() => {});
    expect(fetchRows).toHaveBeenCalledTimes(2);
    answers[0]([]);
    await vi.advanceTimersByTimeAsync(0);

    // B is still out: the next round must wait for it, or an older answer could land over a newer one.
    await vi.advanceTimersByTimeAsync(10_000);
    expect(fetchRows).toHaveBeenCalledTimes(2);
    answers[1]([install('a', 'h', 'p')]);
    await vi.advanceTimersByTimeAsync(0);
    expect(watch.get()).toMatchObject({ status: 'known', installs: [{ id: 'a' }] });
    off();
  });
});
