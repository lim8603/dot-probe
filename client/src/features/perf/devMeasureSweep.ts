/**
 * How often the development build drops its timing measures, in ms.
 *
 * Short enough that a 100-robot stream at 5 Hz cannot pile up more than a few seconds of
 * measures, long enough to keep a recent window for anyone reading the buffer by hand.
 */
export const DEV_MEASURE_SWEEP_MS = 10_000;

/**
 * Clears the User Timing measures on a timer; returns a function that stops it.
 *
 * React's development build leaves one `performance.measure` per component render for the
 * profiler tracks, and the browser keeps every one until a page clears them: a long session under
 * a live fleet stream runs the tab out of memory. Production builds leave none, so only the
 * development entry starts this. Nothing in the console reads measures (frame measurement
 * observes long tasks, animation frames and events), so clearing them loses nothing; a
 * DevTools performance recording takes its own copy as it records.
 */
export function startDevMeasureSweep(perf: Pick<Performance, 'clearMeasures'> = performance): () => void {
  const timer = setInterval(() => perf.clearMeasures(), DEV_MEASURE_SWEEP_MS);
  return () => clearInterval(timer);
}
