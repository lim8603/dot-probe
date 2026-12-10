/**
 * Job templates last ordered from this browser, newest first, so the order dialog offers them for a
 * quick pick. It is how a person works, not how the fleet runs, so it is kept in this browser.
 */

/** How many templates are offered; an older one drops off the end. */
export const RECENT_TEMPLATES_MAX = 5;

const STORAGE_KEY = 'probe.fleet.recentJobTemplates';

/** The ids this browser kept, newest first; empty when none were kept or storage is closed. */
export function storedRecentTemplates(): string[] {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '[]');
    return Array.isArray(kept)
      ? kept.filter((id): id is string => typeof id === 'string' && id !== '').slice(0, RECENT_TEMPLATES_MAX)
      : [];
  } catch {
    return [];
  }
}

/** Puts `id` first and keeps the list for the next visit; returns the list now in effect. */
export function rememberTemplate(id: string, current: readonly string[]): string[] {
  const next = [id, ...current.filter((kept) => kept !== id)].slice(0, RECENT_TEMPLATES_MAX);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Private mode or a full storage: the list holds for this visit only.
  }
  return next;
}
