/**
 * OpenLayers 캔버스 — 배경(읽기 전용) 위에 솔루션 오버레이를 렌더/편집한다.
 *
 * **ADR-023 이후 OL 을 실제로 쓰는 첫 코드.** 좌표계는 비지리 미터(투영 변환
 * 없음), 줌 계단은 배경 타일 피라미드와 같은 해상도 배열이다 —
 * `mapProjection.ts` 참조. 편집은 OL 내장 `Draw`/`Modify`/`Snap` 을 쓴다(외부
 * 플러그인 없음 — ADR-023 결정 요인).
 *
 * 배경은 지금 **플레이스홀더 벡터**(현장 경계 + 벽 몇 개)다. 서버 타일 생성
 * 파이프라인이 생기면 이 레이어만 `TileLayer` + `createMapTileGrid()` 로
 * 바뀌고 나머지는 그대로다.
 *
 * 피처와 문서가 두 벌이라 재생성 시점이 중요하다: `renderKey` 가 바뀐 렌더에서만
 * 존 피처를 다시 만든다. 정점 드래그 직후에는 OL 이 이미 피처를 고쳐놨으므로
 * 재생성하지 않는다(진행 중 상호작용이 끊긴다).
 */
import { useEffect, useRef } from 'react';
import { Box, useTheme } from '@mui/material';
import { alpha } from '@mui/material/styles';
import OlMap from 'ol/Map';
import View from 'ol/View';
import Feature from 'ol/Feature';
import { LineString, Point, Polygon } from 'ol/geom';
import VectorLayer from 'ol/layer/Vector';
import VectorSource from 'ol/source/Vector';
import Draw from 'ol/interaction/Draw';
import Modify from 'ol/interaction/Modify';
import Snap from 'ol/interaction/Snap';
import { Fill, RegularShape, Stroke, Style, Text } from 'ol/style';
import type { Extent } from 'ol/extent';
import 'ol/ol.css';

import {
  DEFAULT_SITE_EXTENT,
  createMapProjection,
  extentCenter,
  pyramidResolutions,
} from './mapProjection';
import type { OverlayZone, Vertex, ZoneTaxonomy } from './overlayTypes';

export type EditorTool = 'select' | 'zone';

export interface LayoutCanvasProps {
  zones: OverlayZone[];
  selectedZoneId: string | null;
  renderKey: number;
  tool: EditorTool;
  readOnly: boolean;
  extent?: Extent;
  onSelectZone?: (id: string | null) => void;
  onDrawZone?: (polygon: Vertex[]) => void;
  onReshapeZone?: (id: string, polygon: Vertex[]) => void;
  onPointerMove?: (coordinate: number[] | undefined) => void;
  onResolutionChange?: (resolution: number | undefined) => void;
}

/** 분류별 색. 시안과 같은 매핑 — 5종은 테마 토큰, 대기존만 별도 상수. */
function taxonomyColors(theme: ReturnType<typeof useTheme>): Record<ZoneTaxonomy, string> {
  return {
    work: theme.palette.primary.main,
    route: theme.palette.secondary.main,
    restricted: theme.palette.error.main,
    charge: theme.palette.warning.main,
    wait: theme.palette.mode === 'dark' ? '#BA68C8' : '#8E24AA',
    safety: theme.palette.success.main,
  };
}

/** OL 링은 첫 점으로 닫힌다 — 문서 모델은 닫는 점을 갖지 않는다. */
function ringToPolygon(ring: number[][]): Vertex[] {
  const points = ring.map((p) => [p[0], p[1]] as Vertex);
  if (points.length > 1) {
    const [first] = points;
    const last = points[points.length - 1];
    if (first[0] === last[0] && first[1] === last[1]) points.pop();
  }
  return points;
}

export default function LayoutCanvas({
  zones,
  selectedZoneId,
  renderKey,
  tool,
  readOnly,
  extent = DEFAULT_SITE_EXTENT,
  onSelectZone,
  onDrawZone,
  onReshapeZone,
  onPointerMove,
  onResolutionChange,
}: LayoutCanvasProps) {
  const theme = useTheme();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mapRef = useRef<OlMap | null>(null);
  const zoneSourceRef = useRef<VectorSource | null>(null);
  const zoneLayerRef = useRef<VectorLayer<VectorSource> | null>(null);
  const vertexSourceRef = useRef<VectorSource | null>(null);

  // 지도는 마운트당 1회 만들고, 이후 변화는 ref 를 통해 읽는다. 렌더 중 ref
  // 쓰기는 concurrent 렌더에서 찢어지므로 대입은 전부 커밋 후 effect 에서 한다.
  const zonesRef = useRef(zones);
  const selectedRef = useRef(selectedZoneId);
  const toolRef = useRef(tool);
  const handlersRef = useRef({ onSelectZone, onDrawZone, onReshapeZone, onPointerMove, onResolutionChange });
  useEffect(() => {
    zonesRef.current = zones;
    selectedRef.current = selectedZoneId;
    toolRef.current = tool;
    handlersRef.current = {
      onSelectZone,
      onDrawZone,
      onReshapeZone,
      onPointerMove,
      onResolutionChange,
    };
  }, [
    zones,
    selectedZoneId,
    tool,
    onSelectZone,
    onDrawZone,
    onReshapeZone,
    onPointerMove,
    onResolutionChange,
  ]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return undefined;

    const projection = createMapProjection(extent);
    const backgroundSource = new VectorSource();
    const zoneSource = new VectorSource();
    const vertexSource = new VectorSource();
    zoneSourceRef.current = zoneSource;
    vertexSourceRef.current = vertexSource;

    const zoneLayer = new VectorLayer({ source: zoneSource });
    zoneLayerRef.current = zoneLayer;

    const map = new OlMap({
      target: container,
      controls: [],
      layers: [
        new VectorLayer({ source: backgroundSource }),
        zoneLayer,
        new VectorLayer({ source: vertexSource }),
      ],
      view: new View({
        projection,
        extent,
        resolutions: pyramidResolutions(extent),
        center: extentCenter(extent),
        zoom: 2,
      }),
    });
    mapRef.current = map;

    map.on('pointermove', (event) => handlersRef.current.onPointerMove?.(event.coordinate));
    const leave = () => handlersRef.current.onPointerMove?.(undefined);
    container.addEventListener('mouseleave', leave);

    // `click` 이 아니라 `singleclick` 이다: 그리기를 끝내는 더블클릭도 뒤에
    // click 을 하나 남기는데, 그 시점엔 새 존 피처가 아직 없어 "빈 곳 클릭"으로
    // 읽히고 방금 선택한 존을 도로 해제해 버린다. `singleclick` 은 더블클릭이
    // 뒤따르면 발화하지 않으므로 타이머 없이 이 경합이 사라진다.
    map.on('singleclick', (event) => {
      if (toolRef.current === 'zone') return;
      const hit = map.forEachFeatureAtPixel(event.pixel, (feature) => feature.get('zoneId'));
      handlersRef.current.onSelectZone?.((hit as string | undefined) ?? null);
    });

    const view = map.getView();
    const emitResolution = () => handlersRef.current.onResolutionChange?.(view.getResolution());
    view.on('change:resolution', emitResolution);
    emitResolution();

    return () => {
      container.removeEventListener('mouseleave', leave);
      map.setTarget(undefined);
      map.dispose();
      mapRef.current = null;
      zoneSourceRef.current = null;
      zoneLayerRef.current = null;
      vertexSourceRef.current = null;
    };
  }, [extent]);

  // 배경 플레이스홀더.
  useEffect(() => {
    const map = mapRef.current;
    if (!map) return;
    const layer = map.getLayers().item(0) as VectorLayer<VectorSource>;
    const source = layer.getSource();
    if (!source) return;

    const [minX, minY, maxX, maxY] = extent;
    const inset = 40;
    const midX = (minX + maxX) / 2;
    const midY = (minY + maxY) / 2;
    source.clear();
    source.addFeatures([
      new Feature(
        new Polygon([
          [
            [minX + inset, minY + inset],
            [maxX - inset, minY + inset],
            [maxX - inset, maxY - inset],
            [minX + inset, maxY - inset],
            [minX + inset, minY + inset],
          ],
        ]),
      ),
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
    ]);
    layer.setStyle(
      new Style({
        stroke: new Stroke({
          color: theme.palette.mode === 'dark' ? '#555' : '#9aa5af',
          width: 2,
        }),
      }),
    );
  }, [extent, theme.palette.mode]);

  // 존 스타일 — zonesRef 를 읽으므로 데이터가 바뀌면 다시 칠하라고만 알린다.
  useEffect(() => {
    const layer = zoneLayerRef.current;
    if (!layer) return;
    const colors = taxonomyColors(theme);
    layer.setStyle((feature) => {
      const zoneId = feature.get('zoneId') as string;
      const zone = zonesRef.current.find((z) => z.id === zoneId);
      if (!zone) return undefined;
      const color = colors[zone.taxonomy];
      const selected = zone.id === selectedRef.current;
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
    layer.changed();
  }, [theme, zones, selectedZoneId]);

  // 존 피처 재생성 — renderKey 가 바뀐 렌더에서만.
  useEffect(() => {
    const source = zoneSourceRef.current;
    if (!source) return;
    source.clear();
    source.addFeatures(
      zonesRef.current.map((zone) => {
        const feature = new Feature(new Polygon([[...zone.polygon, zone.polygon[0]]]));
        feature.setId(zone.id);
        feature.set('zoneId', zone.id);
        return feature;
      }),
    );
  }, [renderKey]);

  // 선택된 존의 정점 핸들 (시안 문법 — Modify 의 hover 핸들과 별개로 상시 표시).
  useEffect(() => {
    const source = vertexSourceRef.current;
    const map = mapRef.current;
    if (!source || !map) return;
    const zone = zones.find((z) => z.id === selectedZoneId);
    source.clear();
    if (!zone) return;
    source.addFeatures(zone.polygon.map((v) => new Feature(new Point(v))));
    const layer = map.getLayers().item(2) as VectorLayer<VectorSource>;
    layer.setStyle(
      new Style({
        image: new RegularShape({
          points: 4,
          radius: 5,
          angle: Math.PI / 4,
          fill: new Fill({ color: theme.palette.background.paper }),
          stroke: new Stroke({ color: theme.palette.primary.main, width: 1.5 }),
        }),
      }),
    );
  }, [zones, selectedZoneId, renderKey, theme.palette.background.paper, theme.palette.primary.main]);

  // 편집 상호작용 — 도구/권한에 따라 붙였다 뗀다. Snap 은 항상 마지막에.
  useEffect(() => {
    const map = mapRef.current;
    const zoneSource = zoneSourceRef.current;
    if (!map || !zoneSource || readOnly) return undefined;

    const interactions: (Draw | Modify | Snap)[] = [];

    if (tool === 'zone') {
      // source 를 주지 않는다 — 완성된 피처는 문서를 거쳐 다시 그려진다.
      const draw = new Draw({ type: 'Polygon' });
      draw.on('drawend', (event) => {
        const geometry = event.feature.getGeometry() as Polygon;
        const polygon = ringToPolygon(geometry.getCoordinates()[0]);
        if (polygon.length >= 3) handlersRef.current.onDrawZone?.(polygon);
      });
      interactions.push(draw);
    } else {
      const modify = new Modify({ source: zoneSource });
      modify.on('modifyend', (event) => {
        event.features.forEach((feature) => {
          const zoneId = feature.get('zoneId') as string | undefined;
          const geometry = feature.getGeometry();
          if (!zoneId || !(geometry instanceof Polygon)) return;
          handlersRef.current.onReshapeZone?.(zoneId, ringToPolygon(geometry.getCoordinates()[0]));
        });
      });
      interactions.push(modify);
    }

    // 정점·모서리 스냅 — 배경 벽에도 붙어야 도면에 맞춰 그릴 수 있다.
    const backgroundSource = (
      map.getLayers().item(0) as VectorLayer<VectorSource>
    ).getSource();
    interactions.push(new Snap({ source: zoneSource }));
    if (backgroundSource) interactions.push(new Snap({ source: backgroundSource }));

    interactions.forEach((interaction) => map.addInteraction(interaction));

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      const draw = interactions.find((i): i is Draw => i instanceof Draw);
      draw?.abortDrawing();
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      window.removeEventListener('keydown', onKeyDown);
      interactions.forEach((interaction) => map.removeInteraction(interaction));
    };
  }, [tool, readOnly]);

  return (
    <Box
      ref={containerRef}
      data-testid="layout-canvas"
      sx={{
        position: 'absolute',
        inset: 0,
        cursor: tool === 'zone' && !readOnly ? 'crosshair' : 'default',
        bgcolor: theme.palette.mode === 'dark' ? '#181c1f' : '#eef1f4',
      }}
    />
  );
}
