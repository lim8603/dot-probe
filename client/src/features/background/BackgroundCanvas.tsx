/**
 * 배경 편집기 캔버스 — 발행 전 미리보기는 **클라이언트가 벡터를 직접 그린다**(ADR-064 결정 5 ·
 * 타일은 저장 뒤에 생긴다). 도면 좌표의 선분을 현재 보정(CRS)으로 현장 m 에 옮겨 그리므로,
 * 보정을 고치면 그 자리에서 결과가 보인다. 오버레이(영역 · 노드 · 포트 · 설비)는 보지 않는다 —
 * 그것은 레이아웃 편집기의 것이다.
 */
import { useEffect, useRef } from 'react';
import { Box, useTheme } from '@mui/material';
import OlMap from 'ol/Map';
import View from 'ol/View';
import Feature from 'ol/Feature';
import { LineString, Point as OlPoint } from 'ol/geom';
import VectorLayer from 'ol/layer/Vector';
import OlVectorSource from 'ol/source/Vector';
import { Circle as CircleStyle, Fill, RegularShape, Stroke, Style, Text } from 'ol/style';
import { createEmpty, extend, isEmpty } from 'ol/extent';
import 'ol/ol.css';

import type { components } from '../../api/types';
import { DEFAULT_SITE_EXTENT, createMapProjection } from '../layout/mapProjection';
import { applyCrs, type CrsParams, type Point } from './crs';

type VectorSource = components['schemas']['VectorSource'];
type LayerSemantic = components['schemas']['LayerSemantic'];

/** 집은 점 — 한 점이면 표식, 두 점이면 점선 + 가운데 라벨. 좌표는 현장 m. */
export interface CanvasMark {
  id: string;
  points: Point[];
  label?: string;
}

export interface BackgroundCanvasProps {
  source: VectorSource;
  crs: CrsParams;
  /** 겹쳐 볼 옛 보정 — `null` 이면 끈다. 같은 선분을 출발 버전의 CRS 로 한 번 더 그린다. */
  ghostCrs: CrsParams | null;
  ghostLabel: string;
  originLabel: string;
  marks: CanvasMark[];
  /** 집기 모드 — 다음 클릭을 `onPickPoint` 로 넘긴다. */
  picking: boolean;
  onPickPoint: (site: Point) => void;
  onPointerMove?: (site: Point | null) => void;
  onResolutionChange?: (resolution: number) => void;
}

const FIT_PADDING = [48, 48, 48, 48];
const SNAP_PX = 10;

export default function BackgroundCanvas({
  source,
  crs,
  ghostCrs,
  ghostLabel,
  originLabel,
  marks,
  picking,
  onPickPoint,
  onPointerMove,
  onResolutionChange,
}: BackgroundCanvasProps) {
  const theme = useTheme();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mapRef = useRef<OlMap | null>(null);
  const sourcesRef = useRef<{ ghost: OlVectorSource; drawing: OlVectorSource; marks: OlVectorSource } | null>(null);
  const layersRef = useRef<{ ghost: VectorLayer<OlVectorSource>; drawing: VectorLayer<OlVectorSource>; marks: VectorLayer<OlVectorSource> } | null>(null);
  const callbacksRef = useRef({ picking, onPickPoint, onPointerMove, onResolutionChange });

  useEffect(() => {
    callbacksRef.current = { picking, onPickPoint, onPointerMove, onResolutionChange };
  }, [picking, onPickPoint, onPointerMove, onResolutionChange]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return undefined;
    const sources = { ghost: new OlVectorSource(), drawing: new OlVectorSource(), marks: new OlVectorSource() };
    const layers = {
      ghost: new VectorLayer({ source: sources.ghost }),
      drawing: new VectorLayer({ source: sources.drawing }),
      marks: new VectorLayer({ source: sources.marks }),
    };
    sourcesRef.current = sources;
    layersRef.current = layers;
    const map = new OlMap({
      target: container,
      controls: [],
      layers: [layers.ghost, layers.drawing, layers.marks],
      // 보정이 도면을 옮기고 늘리므로 뷰를 현장 범위에 묶지 않는다(레이아웃 편집기와 다른 점).
      view: new View({ projection: createMapProjection(DEFAULT_SITE_EXTENT), center: [0, 0], resolution: 0.05 }),
    });
    mapRef.current = map;

    map.on('singleclick', (event) => {
      const { picking: on, onPickPoint: pick } = callbacksRef.current;
      if (!on) return;
      // 끝점 스냅 — 보정의 기준점은 대개 도면의 모서리다. 픽셀만큼 빗나간 점으로 배율을 재면
      // 그 오차가 현장 전체에 곱해진다.
      let [x, y] = event.coordinate;
      const nearest = sources.drawing.getClosestFeatureToCoordinate(event.coordinate);
      const geometry = nearest?.getGeometry();
      if (geometry instanceof LineString) {
        for (const end of [geometry.getFirstCoordinate(), geometry.getLastCoordinate()]) {
          const pixel = map.getPixelFromCoordinate(end);
          if (pixel && Math.hypot(pixel[0] - event.pixel[0], pixel[1] - event.pixel[1]) <= SNAP_PX) {
            [x, y] = end;
            break;
          }
        }
      }
      pick({ x, y });
    });
    map.on('pointermove', (event) => {
      callbacksRef.current.onPointerMove?.({ x: event.coordinate[0], y: event.coordinate[1] });
    });
    map.getViewport().addEventListener('pointerleave', () => callbacksRef.current.onPointerMove?.(null));
    const view = map.getView();
    const reportResolution = () => {
      const resolution = view.getResolution();
      if (resolution) callbacksRef.current.onResolutionChange?.(resolution);
    };
    view.on('change:resolution', reportResolution);

    // E2E 전용 훅(vite dev 에서만 존재) — 브라우저 테스트가 현장 m → 화면 px 을 읽는다.
    if (import.meta.env.DEV) {
      (window as unknown as { __probeBackgroundTest?: unknown }).__probeBackgroundTest = { map, drawing: sources.drawing };
    }

    const observer = new ResizeObserver(() => map.updateSize());
    observer.observe(container);
    return () => {
      observer.disconnect();
      map.setTarget(undefined);
      mapRef.current = null;
      sourcesRef.current = null;
      layersRef.current = null;
    };
  }, []);

  // 선분 — 문서나 보정이 바뀌면 다시 그리고, 도면이 화면 밖으로 달아나지 않게 다시 맞춘다.
  useEffect(() => {
    const map = mapRef.current;
    const sources = sourcesRef.current;
    if (!map || !sources) return;
    const build = (with_: CrsParams) =>
      source.segments.map((segment) => {
        const a = applyCrs(with_, segment.x1, segment.y1);
        const b = applyCrs(with_, segment.x2, segment.y2);
        const feature = new Feature(new LineString([[a.x, a.y], [b.x, b.y]]));
        feature.set('semantic', source.layers[segment.layer]?.semantic ?? 'drawing');
        return feature;
      });
    sources.drawing.clear();
    sources.drawing.addFeatures(build(crs));
    sources.ghost.clear();
    if (ghostCrs) sources.ghost.addFeatures(build(ghostCrs));

    const extent = createEmpty();
    for (const drawn of [sources.drawing, sources.ghost]) {
      const bounds = drawn.getExtent();
      if (bounds && !isEmpty(bounds)) extend(extent, bounds);
    }
    if (!isEmpty(extent)) {
      map.updateSize();
      map.getView().fit(extent, { padding: FIT_PADDING, duration: 200 });
    }
  }, [source, crs, ghostCrs]);

  // 표식 — 현장 원점(0, 0)은 늘 보인다: 원점 보정의 결과가 곧 이 표식의 자리다.
  useEffect(() => {
    const sources = sourcesRef.current;
    if (!sources) return;
    sources.marks.clear();
    const origin = new Feature(new OlPoint([0, 0]));
    origin.set('role', 'origin');
    origin.set('label', originLabel);
    sources.marks.addFeature(origin);
    for (const mark of marks) {
      for (const point of mark.points) {
        const feature = new Feature(new OlPoint([point.x, point.y]));
        feature.set('role', 'pick');
        sources.marks.addFeature(feature);
      }
      if (mark.points.length === 2) {
        const line = new Feature(new LineString(mark.points.map((point) => [point.x, point.y])));
        line.set('role', 'span');
        line.set('label', mark.label ?? '');
        sources.marks.addFeature(line);
      }
    }
  }, [marks, originLabel]);

  // 색만으로 가르지 않는다(WCAG) — 시맨틱마다 선 패턴이 다르고, 옛 판은 점선 + 라벨이다.
  useEffect(() => {
    const layers = layersRef.current;
    if (!layers) return;
    const dark = theme.palette.mode === 'dark';
    const primary = theme.palette.primary.main;
    const paper = theme.palette.background.paper;
    const bySemantic: Record<LayerSemantic, Style> = {
      structure: new Style({ stroke: new Stroke({ color: dark ? '#e8e8e8' : '#37474F', width: 2.5 }) }),
      drawing: new Style({ stroke: new Stroke({ color: dark ? '#7E9AAE' : '#546E7A', width: 1.5, lineDash: [14, 6] }) }),
      excluded: new Style({ stroke: new Stroke({ color: dark ? '#8d8d8d' : '#90A4AE', width: 1, lineDash: [2, 6] }) }),
    };
    layers.drawing.setStyle((feature) => bySemantic[feature.get('semantic') as LayerSemantic] ?? bySemantic.drawing);
    layers.ghost.setStyle(new Style({ stroke: new Stroke({ color: dark ? '#5c6b74' : '#B0BEC5', width: 2, lineDash: [7, 5] }) }));

    const label = (text: string, offsetY: number) =>
      new Text({
        text,
        offsetY,
        font: `700 11px ${theme.typography.fontFamily ?? 'sans-serif'}`,
        fill: new Fill({ color: primary }),
        backgroundFill: new Fill({ color: paper }),
        backgroundStroke: new Stroke({ color: primary, width: 1 }),
        padding: [2, 6, 1, 6],
      });
    layers.marks.setStyle((feature) => {
      const role = feature.get('role') as 'origin' | 'pick' | 'span';
      if (role === 'origin') {
        return [
          new Style({ image: new RegularShape({ points: 4, radius: 13, radius2: 0, stroke: new Stroke({ color: primary, width: 2 }) }) }),
          new Style({
            image: new CircleStyle({ radius: 6, stroke: new Stroke({ color: primary, width: 2 }), fill: new Fill({ color: paper }) }),
            text: label(String(feature.get('label') ?? ''), 24),
          }),
        ];
      }
      if (role === 'pick') {
        return new Style({ image: new CircleStyle({ radius: 5, fill: new Fill({ color: primary }), stroke: new Stroke({ color: paper, width: 1.5 }) }) });
      }
      const text = String(feature.get('label') ?? '');
      return new Style({
        stroke: new Stroke({ color: primary, width: 1.5, lineDash: [6, 4] }),
        text: text ? label(text, -14) : undefined,
      });
    });
  }, [theme]);

  return (
    <Box sx={{ position: 'absolute', inset: 0 }}>
      <Box
        ref={containerRef}
        data-testid="background-canvas"
        sx={{
          position: 'absolute',
          inset: 0,
          cursor: picking ? 'crosshair' : 'default',
          bgcolor: theme.palette.mode === 'dark' ? '#171717' : '#fbfcfd',
          // 모눈 — 빈 자리도 「평면」으로 읽히게(시안 canvasGridBg).
          backgroundImage: `linear-gradient(${theme.palette.divider} 1px, transparent 1px), linear-gradient(90deg, ${theme.palette.divider} 1px, transparent 1px)`,
          backgroundSize: '24px 24px',
        }}
      />
      {ghostCrs && (
        <Box
          data-testid="background-ghost-tag"
          sx={{
            position: 'absolute',
            left: 12,
            top: 10,
            px: 1,
            height: 21,
            display: 'inline-flex',
            alignItems: 'center',
            borderRadius: 0.5,
            border: '1px dashed',
            borderColor: 'text.disabled',
            bgcolor: 'background.paper',
            color: 'text.secondary',
            fontSize: 11,
            fontWeight: 700,
            pointerEvents: 'none',
          }}
        >
          {ghostLabel}
        </Box>
      )}
    </Box>
  );
}
