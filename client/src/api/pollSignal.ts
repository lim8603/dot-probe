/**
 * The signal for one round of a read repeated on a timer: it aborts when the caller's signal does
 * (the screen left) or when the read is still open after one period.
 *
 * A read given longer than its period overlaps the next round, and a server that takes the
 * connection and never answers (a hung or restarting process) would then keep every round's
 * request open for as long as the screen stays up, each holding the screen state it was sent from.
 * Ending a round at the period bounds that to one round in flight.
 */
export function pollSignal(periodMs: number, signal?: AbortSignal): AbortSignal {
  const deadline = AbortSignal.timeout(periodMs);
  return signal ? AbortSignal.any([signal, deadline]) : deadline;
}

/**
 * Whether a round's signal ended at its period rather than with its caller: a round cut short is
 * a read the server did not answer, while a caller that left wants no result at all.
 */
export function timedOut(signal: AbortSignal): boolean {
  return signal.aborted && signal.reason instanceof DOMException && signal.reason.name === 'TimeoutError';
}
