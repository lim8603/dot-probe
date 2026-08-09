/**
 * 소프트웨어 화면의 탭과 **탭을 건너 살아남는 좁힘** (TASK-160 슬라이스 2).
 *
 * 컴포넌트 파일에서 분리 — react-refresh/only-export-components (`swPackageMeta`
 * 와 같은 규율).
 */

/** 세 층 — 시안 탭 순서 그대로다(계열 → 버전 → 설치본). */
export const SW_TABS = ['packages', 'releases', 'instances'] as const;
export type SwTab = (typeof SW_TABS)[number];

/**
 * 탭을 갈아도 따라가는 좁힘. **드릴다운이 세우는 것이 이 값**이고, 칩 줄이
 * 그것을 보여 준다 — 사용자가 목록을 보고 *"왜 세 줄뿐이지"* 를 묻지 않게.
 */
export interface SwScope {
  /** 계열 하나로 좁혔다. */
  packageId?: string;
  packageName?: string;
  /** 릴리즈 하나로 좁혔다 — 인스턴스 탭에서만 뜻이 있다. */
  releaseId?: string;
  releaseLabel?: string;
}

/** 세 패널이 공유하는 입력 — 좁힘을 읽고, 드릴다운으로 되쓴다. */
export interface SwPanelProps {
  scope: SwScope;
  onDrill: (tab: SwTab, patch: SwScope) => void;
}
