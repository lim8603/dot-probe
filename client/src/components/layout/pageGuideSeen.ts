/**
 * 페이지 안내 「?」의 「못 본 공지」 기억 (디자인 2차 A · 판단 C).
 *
 * 첫 방문 자동 열림은 두지 않는다 — 열려 있는 안내는 두 번째 방문부터 방해다. 대신
 * 못 본 공지가 있으면 「?」에 점이 붙고, 드로어를 한 번 열면 그 페이지의 공지는 본 것이
 * 된다. 공지 id 는 로케일(`guide.pages.<page>.notices[].id`)이 들고 있어, 새 공지는
 * 새 id 로 다시 점을 띄운다. 값은 이 브라우저의 습관이라 `localStorage` 다(미니맵 접힘과
 * 같은 결정 — `minimapPreference.ts`).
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

/** 이 페이지에서 이미 본 공지 id 목록. */
export function readSeenNotices(page: string): string[] {
  const ids = readAll()[page];
  return Array.isArray(ids) ? ids.filter((id): id is string => typeof id === 'string') : [];
}

/** 이 페이지의 공지를 본 것으로 기록한다 — 기존 목록에 합친다. */
export function markNoticesSeen(page: string, ids: string[]): string[] {
  const merged = Array.from(new Set([...readSeenNotices(page), ...ids]));
  if (typeof localStorage !== 'undefined') {
    try {
      localStorage.setItem(PAGE_GUIDE_SEEN_KEY, JSON.stringify({ ...readAll(), [page]: merged }));
    } catch {
      // 저장이 막힌 브라우저(사생활 모드 등) — 점이 다음 방문에 다시 뜰 뿐이다.
    }
  }
  return merged;
}
