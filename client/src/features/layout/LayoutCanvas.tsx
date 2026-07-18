/**
 * OpenLayers 캔버스 — 배경(읽기 전용) 위에 솔루션 오버레이를 렌더한다.
 *
 * **ADR-023 이후 OL 을 실제로 쓰는 첫 코드.** 좌표계는 비지리 미터(투영 변환
 * 없음), 줌 계단은 배경 타일 피라미드와 같은 해상도 배열이다 —
 * `mapProjection.ts` 참조.
 *
 * 배경은 지금 **플레이스홀더 벡터**(현장 경계 + 벽 몇 개)다. 서버 타일 생성
 * 파이프라인이 생기면 이 레이어만 `TileLayer` + `createMapTileGrid()` 로
 * 바뀌고 나머지는 그대로다 — 편집 로직이 배경 표현에 의존하지 않게 분리해 둔다.
 */
import { useEffect, useRef } from 'react';
import { Box, useTheme } from '@mui/material';
import { alpha } from '@mui/material/styles';
import OlMap from 'ol/Map';
import View from 'ol/View';
import Feature from 'ol/Feature';
import { LineString, Polygon } from 'ol/geom';
import VectorLayer from 'ol/layer/Vector';
import VectorSource from 'ol/source/Vector';
import { Fill, Stroke, Style, Text } from 'ol/style';
import type { Extent } from 'ol/extent';
import 'ol/ol.css';

import {
  DEFAULT_SITE_EXTENT,
  createMapProjection,
  extentCenter,
  pyramidResolutions,
} from './mapProjection';
import type { OverlayZone, ZoneTaxonomy } from './overlayTypes';

export interface LayoutCanvasProps {
  zones: OverlayZone[];
  selectedZoneId: string | null;
  extent?: Extent;
  onPointerMove?: (coordinate: number[] | undefined) => void;
  onResolutionChange?: (resolution: number | undefined) => void;
}

/** 분류별 색. 시안과 같은 매핑 — 5종은 테마 토큰, 대기존만 별도 상수. */
function useTaxonomyColors(): Record<ZoneTaxonomy, string> {
  const theme = useTheme();
  return {
    work: theme.palette.primary.main,
    route: theme.palette.secondary.main,
    restricted: theme.palette.error.main,
    charge: theme.palette.warning.main,
    wait: theme.palette.mode === 'dark' ? '#BA68C8' : '#8E24AA',
    safety: theme.palette.success.main,
  };
}

export default function LayoutCanvas({
  zones,
  selectedZoneId,
  extent = DEFAULT_SITE_EXTENT,
  onPointerMove,
  onResolutionChange,
}: LayoutCanvasProps) {
  const theme = useTheme();
  const colors = useTaxonomyColors();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mapRef = useRef<OlMap | null>(null);
  const zoneSourceRef = useRef<VectorSource | null>(null);

  // 콜백은 ref 로 받아 렌더마다 지도를 다시 만들지 않는다. 대입은 렌더 중이
  // 아니라 커밋 후에 — 렌더 중 ref 쓰기는 concurrent 렌더에서 찢어진다.
  const pointerMoveRef = useRef(onPointerMove);
  const resolutionRef = useRef(onResolutionChange);
  useEffect(() => {
    pointerMoveRef.current = onPointerMove;
    resolutionRef.current = onResolutionChange;
  }, [onPointerMove, onResolutionChange]);

  // 지도 인스턴스는 마운트당 1회 — 테마/데이터 변화는 아래 effect 들이 반영한다.
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return undefined;

    const projection = createMapProjection(extent);
    const resolutions = pyramidResolutions(extent);

    const backgroundSource = new VectorSource();
    const zoneSource = new VectorSource();
    zoneSourceRef.current = zoneSource;

    const map = new OlMap({
      target: container,
      controls: [],
      layers: [
        new VectorLayer({ source: backgroundSource }),
        new VectorLayer({ source: zoneSource }),
      ],
      view: new View({
        projection,
        extent,
        resolutions,
        center: extentCenter(extent),
        // z2 ≈ 현장 전체가 화면에 들어오는 정도.
        zoom: 2,
        constrainOnlyCenter: false,
      }),
    });
    mapRef.current = map;

    map.on('pointermove', (event) => pointerMoveRef.current?.(event.coordinate));
    container.addEventListener('mouseleave', () => pointerMoveRef.current?.(undefined));
    const view = map.getView();
    const emitResolution = () => resolutionRef.current?.(view.getResolution());
    view.on('change:resolution', emitResolution);
    emitResolution();

    return () => {
      map.setTarget(undefined);
      map.dispose();
      mapRef.current = null;
      zoneSourceRef.current = null;
    };
    // extent 가 바뀌면 좌표계 자체가 바뀌므로 지도를 다시 만드는 게 맞다.
  }, [extent]);

  // 배경 플레이스홀더 — 테마가 바뀌면 선 색만 다시 칠한다.
  useEffect(() => {
    const map = mapRef.current;
    if (!map) return;
    const layer = map.getLayers().item(0) as VectorLayer<VectorSource>;
    const source = layer.getSource();
    if (!source) return;

    const [minX, minY, maxX, maxY] = extent;
    const inset = 40;
    const boundary = new Feature(
      new Polygon([
        [
          [minX + inset, minY + inset],
          [maxX - inset, minY + inset],
          [maxX - inset, maxY - inset],
          [minX + inset, maxY - inset],
          [minX + inset, minY + inset],
        ],
      ]),
    );
    const midX = (minX + maxX) / 2;
    const midY = (minY + maxY) / 2;
    const walls = [
      new Feature(
        new LineString([
          [midX, maxY - inset],
          [midX, midY],
        ]),
      ),
      new Feature(
        new LineString([
          [minX + inset * 3, midY],
          [maxX - inset, midY],
        ]),
      ),
    ];

    source.clear();
    source.addFeatures([boundary, ...walls]);
    layer.setStyle(
      new Style({
        stroke: new Stroke({
          color: theme.palette.mode === 'dark' ? '#555' : '#9aa5af',
          width: 2,
        }),
      }),
    );
  }, [extent, theme.palette.mode]);

  // 오버레이 존 — 데이터/선택/테마 어느 쪽이 바뀌어도 다시 그린다.
  useEffect(() => {
    const source = zoneSourceRef.current;
    const map = mapRef.current;
    if (!source || !map) return;

    source.clear();
    source.addFeatures(
      zones.map((zone) => {
        const ring = [...zone.polygon, zone.polygon[0]];
        const feature = new Feature(new Polygon([ring]));
        feature.setId(zone.id);
        feature.set('zoneId', zone.id);
        return feature;
      }),
    );

    const layer = map.getLayers().item(1) as VectorLayer<VectorSource>;
    layer.setStyle((feature) => {
      const zoneId = feature.get('zoneId') as string;
      const zone = zones.find((z) => z.id === zoneId);
      if (!zone) return undefined;
      const color = colors[zone.taxonomy];
      const selected = zone.id === selectedZoneId;
      return new Style({
        fill: new Fill({ color: alpha(color, theme.palette.mode === 'dark' ? 0.16 : 0.12) }),
        stroke: new Stroke({
          color: selected ? theme.palette.primary.main : color,
          width: selected ? 3.5 : 2.5,
        }),
        text: zone.name
          ? new Text({
              text: zone.name,
              font: '700 13px Pretendard, Roboto, sans-serif',
              fill: new Fill({ color }),
              overflow: true,
            })
          : undefined,
      });
    });
  }, [zones, selectedZoneId, colors, theme.palette.mode, theme.palette.primary.main]);

  return (
    <Box
      ref={containerRef}
      data-testid="layout-canvas"
      sx={{
        position: 'absolute',
        inset: 0,
        bgcolor: theme.palette.mode === 'dark' ? '#181c1f' : '#eef1f4',
        '& .ol-viewport': { borderRadius: 0 },
      }}
    />
  );
}
