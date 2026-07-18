/**
 * 맵 렌더링 추상화 — ui_spec §5.4.
 *
 * 현재 구현: CanvasRenderer (2D, 배경 타일 없이 pose 오토핏).
 * 향후: OpenLayersRenderer (World Pack 래스터 타일 + 벡터 오버레이, ADR-023),
 *       ThreeJsRenderer (3D) 로 교체.
 */

/** 렌더러에 전달하는 로봇 1개 — displayPose 기준 좌표 + 출처. */
export interface RenderRobot {
  robotId: string;
  /** 미터 */
  x: number;
  /** 미터 */
  y: number;
  /** 라디안 */
  theta: number;
  /** live=실측(불투명/실선), seed=수동 시드(반투명/점선) */
  source: 'live' | 'seed';
}

export interface MapRenderer {
  /** 컨테이너 DOM 에 렌더 타깃을 부착한다. */
  initialize(container: HTMLElement): void;
  /** 로봇 위치 갱신 → 즉시 재렌더. */
  setRobotPositions(robots: RenderRobot[]): void;
  /** 렌더 타깃 제거 + 리소스 정리. */
  destroy(): void;
}
