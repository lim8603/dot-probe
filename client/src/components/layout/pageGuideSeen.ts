/**
 * Remembers which page guide notices were seen.
 *
 * The guide never opens by itself on a first visit: an open guide gets in the way from the second
 * visit on. Instead an unread notice puts a dot on the "?", and opening the drawer once marks that
 * page's notices as seen. Notice ids are the keys under the locale `guide.pages.<page>.notices`, so a
 * new notice with a new id brings the dot back. This is a habit of this browser, so it lives in
 * `localStorage`.
 */
export const PAGE_GUIDE_SEEN_KEY = 'probe.pageGuideSeen';

type SeenMap = Record<string, string[]>;

function readAll(): SeenMap {
  if (typeof localStorage === 'undefined') return {};
  try {
    const raw = localStorage.getItem(PAGE_GUIDE_SEEN_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : {};
    return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? (parsed as SeenMap) : {};
  } catch {
    return {};
  }
}

/** Notice ids already seen on this page. */
export function readSeenNotices(page: string): string[] {
  const ids = readAll()[page];
  return Array.isArray(ids) ? ids.filter((id): id is string => typeof id === 'string') : [];
}

/** Marks this page's notices as seen, merged into the existing list. */
export function markNoticesSeen(page: string, ids: string[]): string[] {
  const merged = Array.from(new Set([...readSeenNotices(page), ...ids]));
  if (typeof localStorage !== 'undefined') {
    try {
      localStorage.setItem(PAGE_GUIDE_SEEN_KEY, JSON.stringify({ ...readAll(), [page]: merged }));
    } catch {
      // Storage blocked (private mode and the like): the dot just comes back next visit.
    }
  }
  return merged;
}
