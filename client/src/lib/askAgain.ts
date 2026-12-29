/** The pauses before the second and the third asking, ms. */
export const ASK_AGAIN_AFTER_MS = [500, 2_000] as const;
/** How long after the first asking it is still asked again, ms: tries that each wait for an answer are fewer. */
export const ASK_WITHIN_MS = 5_000;

/** How long after one that did not come it is asked for anew by {@link askUntilHere}, ms. */
export const ASK_ANEW_AFTER_MS = 30_000;

/** A failure that asking again does not mend. */
export class NoUseAskingAgain extends Error {}

/**
 * Loads a file of the console, asking again after a short pause where it does not come: a wireless
 * terminal loses its link for a moment now and then, and that is no reason to tell anybody of it.
 *
 * It asks three times at most and then fails with the last failure, so whoever shows it does so within
 * seconds. A {@link NoUseAskingAgain} ends it at once.
 */
export async function askAgain<T>(load: () => Promise<T>): Promise<T> {
  const from = performance.now();
  for (const pause of ASK_AGAIN_AFTER_MS) {
    try {
      return await load();
    } catch (error) {
      if (error instanceof NoUseAskingAgain || performance.now() - from >= ASK_WITHIN_MS) throw error;
      await new Promise((resolve) => setTimeout(resolve, pause));
    }
  }
  return load();
}

/**
 * Loads what the console goes on without until it is here, however long the link is down: nobody loads the
 * page of a monitor anew for it. `failed` hears of each failure. Fails only with a {@link NoUseAskingAgain}.
 */
export async function askUntilHere<T>(load: () => Promise<T>, failed: (error: unknown) => void): Promise<T> {
  for (;;) {
    try {
      return await load();
    } catch (error) {
      failed(error);
      if (error instanceof NoUseAskingAgain) throw error;
      await new Promise((resolve) => setTimeout(resolve, ASK_ANEW_AFTER_MS));
    }
  }
}
