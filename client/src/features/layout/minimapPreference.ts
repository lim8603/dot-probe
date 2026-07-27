/**
 * 미니맵(OverviewMap) 접힘 상태의 지속 (이월 A6).
 *
 * 미니맵은 좌하단 고정이라 원점 부근의 로봇·팝업과 정면으로 겹친다. 위치를
 * 옮기는 대신 지도 도구의 표준 관용구를 따른다 — **접기/펼치기 토글 + 접힌
 * 상태 기억**. 접는 것은 그때그때의 조작이 아니라 작업 습관이라, 새로고침마다
 * 되돌아오면 같은 것을 매번 다시 접게 된다.
 *
 * 다른 지속 UI 상태(테마·SideNav 접힘)와 달리 redux `uiSlice` 에 두지 않는다:
 * `LayoutCanvas` 는 스토어를 모르는 leaf 캔버스다. 읽는 곳이 캔버스 하나뿐인
 * 값을 위해 그 결합을 만들 이유가 없다. 소비처가 캔버스 밖으로 늘어나면 그때
 * `uiSlice` 로 올린다.
 * (#114 의 원 근거에는 "Storybook 스토리에 Provider 가 없다"도 있었으나,
 *  ADR-032 로 Storybook 이 은퇴해 그 근거는 소멸했다 — 결정은 위 이유로 유지.)
 */
export const MINIMAP_COLLAPSED_STORAGE_KEY = 'probe.minimapCollapsed';

/** 저장된 접힘 상태 — 기본은 펼침(종전 동작 유지). */
export function readMinimapCollapsed(): boolean {
  if (typeof localStorage === 'undefined') return false;
  return localStorage.getItem(MINIMAP_COLLAPSED_STORAGE_KEY) === 'true';
}

export function writeMinimapCollapsed(collapsed: boolean): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem(MINIMAP_COLLAPSED_STORAGE_KEY, String(collapsed));
}
