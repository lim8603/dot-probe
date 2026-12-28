/**
 * The window the completion rate counts over: the last this many minutes up to now. It is how a
 * person chooses to look, not how the fleet runs, so it is kept in this browser rather than in the
 * fleet's options.
 */

/** Minutes the fleet accepts; a value outside is clamped there, as the fleet clamps it too. */
export const WINDOW_MIN_MINUTES = 10;
export const WINDOW_MAX_MINUTES = 1440;

/** The window a person starts with. */
export const DEFAULT_WINDOW_MINUTES = 60;

/** The windows offered in the cell's menu, minutes; any other is typed in. */
export const WINDOW_CHOICES: readonly number[] = [60, 120, 240, 480, 1440];

const STORAGE_KEY = 'probe.fleet.throughputWindowMinutes';

/** A window in whole minutes within the fleet's range; anything unreadable is the default. */
export function clampWindow(minutes: number): number {
  if (!Number.isFinite(minutes)) return DEFAULT_WINDOW_MINUTES;
  return Math.min(WINDOW_MAX_MINUTES, Math.max(WINDOW_MIN_MINUTES, Math.round(minutes)));
}

/** The window this browser last chose; the default when none was kept or storage is closed. */
export function storedWindow(): number {
  try {
    const kept = localStorage.getItem(STORAGE_KEY);
    return kept === null ? DEFAULT_WINDOW_MINUTES : clampWindow(Number(kept));
  } catch {
    return DEFAULT_WINDOW_MINUTES;
  }
}

/** Keeps the chosen window for the next visit; a closed storage only loses the memory. */
export function storeWindow(minutes: number): void {
  try {
    localStorage.setItem(STORAGE_KEY, String(minutes));
  } catch {
    // Private mode or a full storage: the choice holds for this visit only.
  }
}

/** A window as a person reads it: whole hours as hours, anything else as minutes. */
export function windowParts(minutes: number): { unit: 'hours' | 'minutes'; n: number } {
  return minutes % 60 === 0 ? { unit: 'hours', n: minutes / 60 } : { unit: 'minutes', n: minutes };
}

/**
 * Completed of received over the window, 0 to 1; `null` when nothing came in, where a rate would
 * say nothing. It can pass 1: orders received before the window may finish inside it.
 */
export function completionRate(received: number, completed: number): number | null {
  return received > 0 ? completed / received : null;
}
