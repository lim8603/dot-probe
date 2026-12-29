import { createElement, lazy, type ComponentType } from 'react';

import { SILENT_AFTER_MS, ServerSilent } from '../lib/fetchFile';
import { importLater } from './laterFiles';

/** How long after the start the later screens are fetched, once the first one has what it asked for, ms. */
const FETCH_AFTER_MS = 5_000;

/** Brings a screen; `anew` asks for its files now, whatever is on its way. */
type Load = (anew?: boolean) => Promise<{ default: ComponentType }>;

const fetches: Load[] = [];

/** A later screen's files did not come: the network was down, or an update of the server took them away. */
export class ScreenNotFetched extends Error {
  /** Asks for the files anew. */
  readonly load: () => ReturnType<Load>;
  /** Forgets the failure, so that the next render of the screen asks again. */
  readonly renew: () => void;

  constructor(load: Load, renew: () => void, cause: unknown) {
    super('a screen could not be fetched', { cause });
    this.name = 'ScreenNotFetched';
    this.load = () => load(true);
    this.renew = renew;
  }
}

/**
 * A screen that is not part of the first download, imported by `imported` from the path `part`. Fails with
 * {@link ScreenNotFetched}. `also` is what the screen cannot do without besides its files.
 *
 * `lazy` keeps a failure for good, so a screen that failed is given a new one. That is left to whoever
 * shows the failure: a new one made as the old one fails would be asked for at once, over and over.
 */
export function later(
  part: string,
  imported: () => ReturnType<Load>,
  also?: (anew: boolean) => Promise<unknown>,
): ComponentType {
  const load: Load = async (anew = false) =>
    (await Promise.all([importLater(part, imported, { anew }), also?.(anew)]))[0];
  fetches.push(load);
  const ask = () =>
    lazy(() =>
      load().catch((cause: unknown) => {
        throw new ScreenNotFetched(load, renew, cause);
      }),
    );
  let screen = ask();
  function renew() {
    screen = ask();
  }
  return function Later() {
    return createElement(screen);
  };
}

/** Whether the server hands out the console now. */
async function serverAnswers(): Promise<boolean> {
  try {
    const answer = await fetch(import.meta.env.BASE_URL, {
      cache: 'no-store',
      signal: AbortSignal.timeout(SILENT_AFTER_MS),
    });
    return answer.ok;
  } catch {
    return false;
  }
}

/**
 * Asks once more for a screen that could not be fetched, and says what helps.
 *
 * - `fetched` - the files came.
 * - `reload` - the server answers and still the files do not come. They are of an older build, or the
 *   browser remembers the failure; a new page asks for the files of today either way.
 * - `silent` - the server does not answer. A reload now would take away the page that still stands.
 */
export async function fetchAgain(
  load: () => Promise<unknown>,
  answers: () => Promise<boolean> = serverAnswers,
): Promise<'fetched' | 'reload' | 'silent'> {
  try {
    await load();
    return 'fetched';
  } catch (error) {
    if (error instanceof ServerSilent) return 'silent';
    return (await answers()) ? 'reload' : 'silent';
  }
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
