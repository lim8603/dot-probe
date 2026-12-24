import { lazy, type ComponentType } from 'react';

/** How long after the start the later screens are fetched, once the first one has what it asked for, ms. */
const FETCH_AFTER_MS = 5_000;

const fetches: Array<() => Promise<unknown>> = [];

/** A screen that is not part of the first download. */
export function later(load: () => Promise<{ default: ComponentType }>) {
  fetches.push(load);
  return lazy(load);
}

/**
 * Fetches every later screen in the background, one at a time.
 *
 * A console stays open for weeks, and an update of the server takes the old files away: a screen first
 * asked for after that could not be fetched. It also opens without a wait.
 */
export function fetchLaterScreens(): void {
  window.setTimeout(async () => {
    for (const load of fetches) {
      // One that fails is asked for again when it is opened.
      await load().catch(() => undefined);
    }
  }, FETCH_AFTER_MS);
}
