/** The pauses before the second and the third asking, ms. */
export const ASK_AGAIN_AFTER_MS = [500, 2_000] as const;

/**
 * Loads a file of the console, asking again after a short pause where it does not come: a wireless
 * terminal loses its link for a moment now and then, and that is no reason to tell anybody of it.
 *
 * It asks three times in all and then fails with the last failure, so whoever shows it does so within
 * seconds. A file that an update of the server took away fails every time, and so does one whose failure
 * the browser remembers: neither comes without a new page, which is the caller's to offer.
 */
export async function askAgain<T>(load: () => Promise<T>): Promise<T> {
  for (const pause of ASK_AGAIN_AFTER_MS) {
    try {
      return await load();
    } catch {
      await new Promise((resolve) => setTimeout(resolve, pause));
    }
  }
  return load();
}
