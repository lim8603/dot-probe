/**
 * 레이아웃 편집기의 좌표계 (ADR-023).
 *
 * 배경은 **비지리 미터 평면**이다 — 위경도가 아니라 현장 원점 기준 m. CAD 는
 * 80,000×60,000px @ 1px=1cm = 800×600m 급이고, OpenLayers 는 이런 좌표계를
 * `Projection{ units: 'm' }` 로 **네이티브 지원**한다(투영 변환층 없음, 왜곡 0).
 * MapLibre 를 탈락시킨 결정 요인이 바로 이것이므로, 여기서 위경도로 우회하는
 * 코드가 생기면 ADR-023 의 전제가 깨진 것이다.
 *
 * 줌 레벨은 **배경 래스터 타일 피라미드와 같은 해상도 계단**을 쓴다(z0~z9,
 * 256px 타일). 타일 생성 파이프라인은 아직 없지만(TASK-059 후속), 뷰가 처음부터
 * 피라미드 해상도 위에서 움직여야 나중에 타일을 얹을 때 계단이 어긋나지 않는다.
 */
import { Projection } from 'ol/proj';
import TileGrid from 'ol/tilegrid/TileGrid';
import { getCenter } from 'ol/extent';
import type { Extent } from 'ol/extent';

/** 타일 한 변(px) — ui_spec §5.2. */
const TILE_SIZE = 256;

/** 피라미드 깊이. z0 = 전체가 타일 1장, z9 ≈ 6mm/px (CAD 1cm/px 보다 촘촘). */
const ZOOM_LEVELS = 10;

/**
 * 배경 1개의 현장 범위(m). 배경 마스터가 CRS 를 갖게 되면(도구 `C`, 후속)
 * 서버가 내려주는 값으로 대체된다 — 그때까지는 ADR-023 의 기준 규모를 쓴다.
 */
export const DEFAULT_SITE_EXTENT: Extent = [0, 0, 800, 600];

/**
 * 비지리 미터 투영. `global: false` 라 OL 이 좌표를 지구 좌표로 감싸지 않는다.
 */
export function createMapProjection(extent: Extent): Projection {
  return new Projection({ code: 'probe:site', units: 'm', extent, global: false });
}

/**
 * z0 에서 현장 전체가 타일 1장에 들어가고, 레벨마다 해상도가 절반이 되는 계단.
 * 가로/세로 중 더 긴 쪽을 기준으로 잡아야 z0 에 전체가 담긴다.
 */
export function pyramidResolutions(extent: Extent): number[] {
  const width = extent[2] - extent[0];
  const height = extent[3] - extent[1];
  const base = Math.max(width, height) / TILE_SIZE;
  return Array.from({ length: ZOOM_LEVELS }, (_, z) => base / 2 ** z);
}

/**
 * 배경 래스터 타일용 그리드. 뷰 해상도와 같은 배열에서 파생되므로 둘이 어긋날
 * 수 없다.
 *
 * `maxZoom` 을 주면 그 레벨까지만 갖는 그리드가 된다 — 서버가 실제로 렌더한
 * 깊이(`map_versions.tile_max_zoom`, ADR-028 §4)를 넘겨주면 OL 이 그보다 깊은
 * 줌에서 마지막 레벨을 확대해 쓰고, 존재하지 않는 레벨을 요청하지 않는다.
 */
/**
 * 뷰 이동/줌 제약에 쓸 **여백을 둔 현장 범위**.
 *
 * 제약을 현장 경계에 딱 붙이면 경계 위의 대상(벽에 붙은 충전 스테이션, 원점의
 * 로봇)이 어떤 줌에서도 절반만 보인다 — 제약의 목적은 "아무것도 없는 곳으로
 * 벗어나지 않게"이지 "가장자리를 자르는 것"이 아니다.
 */
export function paddedExtent(extent: Extent, ratio = 0.05): Extent {
  const pad = Math.max(extent[2] - extent[0], extent[3] - extent[1]) * ratio;
  return [extent[0] - pad, extent[1] - pad, extent[2] + pad, extent[3] + pad];
}

/**
 * 현장 전체가 화면에 들어오는 **피라미드 계단** 해상도.
 *
 * `view.fit()` 을 쓰지 않는 이유: 뷰가 계단(`pyramidResolutions`) 위에서만
 * 움직이므로 fit 이 계산한 임의 해상도가 **더 확대된 계단으로 스냅**되고, 그러면
 * 가장자리가 잘린다. 원점에 선 로봇이 화면 밖으로 사라지던 것이 이 경로였다
 * (#110 에서 `getPixelFromCoordinate([0,0])` = 화면 밖으로 확인).
 *
 * 그래서 방향을 뒤집는다 — 전체가 담기려면 해상도가 `need` **이상**이어야 하고,
 * 그 조건을 만족하는 계단 중 가장 확대된(가장 작은) 것을 고른다.
 */
export function fitResolution(extent: Extent, size: number[]): number {
  const width = extent[2] - extent[0];
  const height = extent[3] - extent[1];
  const need = Math.max(width / size[0], height / size[1]);
  const usable = pyramidResolutions(extent).filter((r) => r >= need);
  // 뷰포트가 타일 한 변보다도 좁으면 담을 계단이 없다 — 그땐 need 를 그대로 준다.
  return usable.length > 0 ? usable[usable.length - 1] : need;
}

export function createMapTileGrid(extent: Extent, maxZoom?: number): TileGrid {
  const resolutions = pyramidResolutions(extent);
  return new TileGrid({
    extent,
    origin: [extent[0], extent[3]],
    resolutions: maxZoom === undefined ? resolutions : resolutions.slice(0, maxZoom + 1),
    tileSize: TILE_SIZE,
  });
}

export function extentCenter(extent: Extent): number[] {
  return getCenter(extent);
}

/** 상태바 표기 — 배경은 m 평면이라 좌표를 그대로 읽는다. */
export function formatCoordinate(coordinate: number[] | undefined): string {
  if (!coordinate) return '—';
  const [x, y] = coordinate;
  return `x: ${x.toFixed(2)}, y: ${y.toFixed(2)} (m)`;
}

/**
 * 상태바 축척 표기. 화면 1px 이 몇 m 인지를 1:N 으로 환산한다(96dpi 가정).
 */
export function formatScale(resolution: number | undefined): string {
  if (!resolution) return '—';
  const metersPerPixel = resolution;
  const screenMetersPerPixel = 0.0254 / 96;
  return `1:${Math.round(metersPerPixel / screenMetersPerPixel)}`;
}
