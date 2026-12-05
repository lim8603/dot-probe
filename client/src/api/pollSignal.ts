/** The shortest time a polled read may stay open, ms, however short its period. */
const READ_DEADLINE_FLOOR_MS = 10_000;

/**
 * How long one round of a polled read may stay open before the server is taken as not answering:
 * twice its period, and never under ten seconds.
 *
 * The deadline is kept apart from the period on purpose. A server that keeps answering a little
 * slower than the period (a busy fleet, a slow link) must still get its answers onto the screen;
 * cutting every round at the period would drop each of them and show only failures. Overlap is
 * kept off by {@link pollEvery} instead, which never starts a round while the last one is open.
 */
export function readDeadlineMs(periodMs: number): number {
  return Math.max(2 * periodMs, READ_DEADLINE_FLOOR_MS);
}

/**
 * The signal for one round of a read repeated on a timer: it aborts when the caller's signal does
 * (the screen left) or when the read is still open at {@link readDeadlineMs}.
 *
 * The deadline runs on `setTimeout` rather than `AbortSignal.timeout`, so it can be cleared once the
 * round settles and test clocks drive it; its reason is the same `TimeoutError` either way.
 */
export function pollSignal(periodMs: number, signal?: AbortSignal): AbortSignal {
  return roundSignal(periodMs, signal).signal;
}

function roundSignal(periodMs: number, signal?: AbortSignal): { signal: AbortSignal; clear: () => void } {
  const deadline = new AbortController();
  const timer = setTimeout(
    () => deadline.abort(new DOMException('The read was still open at its deadline.', 'TimeoutError')),
    readDeadlineMs(periodMs),
  );
  return {
    signal: signal ? AbortSignal.any([signal, deadline.signal]) : deadline.signal,
    clear: () => clearTimeout(timer),
  };
}

/**
 * Whether a round's signal ended at its deadline rather than with its caller: a round cut short is
 * a read the server did not answer, while a caller that left wants no result at all.
 */
export function timedOut(signal: AbortSignal): boolean {
  return signal.aborted && signal.reason instanceof DOMException && signal.reason.name === 'TimeoutError';
}

/**
 * Repeats `round` every `periodMs` until `left` aborts, one round at a time.
 *
 * A round starts a period after the last one started, or as soon as the last one settles when it
 * took longer: a slow server is asked again at the pace it answers, never with a second request
 * stacked on an open one. Each round gets a {@link pollSignal} signal, so a server that never
 * answers frees the next round at the deadline. A round that rejects is the caller's to report;
 * the polling goes on. `now: false` waits one period before the first round, for a screen that has
 * just read once on its own.
 */
export function pollEvery(
  periodMs: number,
  left: AbortSignal,
  round: (signal: AbortSignal) => Promise<unknown>,
  { now = true }: { now?: boolean } = {},
): void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const run = () => {
    if (left.aborted) return;
    // The pace runs on the monotonic clock: a wall clock set back mid-round would hold the next
    // round back by as much, and every read on it would stand still unsaid.
    const startedAt = performance.now();
    const { signal, clear } = roundSignal(periodMs, left);
    let settled: Promise<unknown>;
    try {
      settled = round(signal);
    } catch (error) {
      settled = Promise.reject(error);
    }
    void settled
      .catch(() => undefined)
      .finally(() => {
        clear();
        if (left.aborted) return;
        const rest = startedAt + periodMs - performance.now();
        // A round that took its whole period starts the next one at once, not a timer tick later.
        if (rest > 0) timer = setTimeout(run, rest);
        else run();
      });
  };
  left.addEventListener('abort', () => clearTimeout(timer), { once: true });
  if (now) run();
  else timer = setTimeout(run, periodMs);
}
