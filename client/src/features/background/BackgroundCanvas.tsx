/**
 * 배경 편집기 캔버스 — 발행 전 미리보기는 **클라이언트가 벡터를 직접 그린다**(ADR-064 결정 5 ·
 * 타일은 저장 뒤에 생긴다). 도면 좌표의 선분을 현재 보정(CRS)으로 현장 m 에 옮겨 그리므로,
 * 보정을 고치면 그 자리에서 결과가 보인다. 오버레이(영역 · 노드 · 포트 · 설비)는 보지 않는다 —
 * 그것은 레이아웃 편집기의 것이다.
 *
 * 캔버스는 문서를 고치지 않는다 — 집은 점 · 그린 선분 · 옮긴 끝점을 **현장 m 로 알릴 뿐**이고,
 * 도면 좌표로 되돌려 문서에 쓰는 것은 부르는 쪽이다. 피처는 문서에서 늘 다시 만든다.
 *
 * 래스터(PNG · B68)는 선분이 없다 — 발행된 타일을 **발행 자리에** 깔고(집기의 바탕), 문서는 그림의
 * 틀(픽셀 사각형)이라 새 보정으로 그림이 어디에 놓일지는 틀이 보여 준다.
 */
import { useEffect, useRef } from 'react';
import { Box, useTheme } from '@mui/material';
import Collection from 'ol/Collection';
import OlMap from 'ol/Map';
import View from 'ol/View';
import Feature from 'ol/Feature';
import { LineString, Point as OlPoint } from 'ol/geom';
import VectorLayer from 'ol/layer/Vector';
import TileLayer from 'ol/layer/Tile';
import OlVectorSource from 'ol/source/Vector';
import TileImage from 'ol/source/TileImage';
import TileState from 'ol/TileState';
import type ImageTile from 'ol/ImageTile';
import Draw from 'ol/interaction/Draw';
import Modify from 'ol/interaction/Modify';
import Snap from 'ol/interaction/Snap';
import { never } from 'ol/events/condition';
import { Circle as CircleStyle, Fill, RegularShape, Stroke, Style, Text } from 'ol/style';
import { createEmpty, extend, isEmpty } from 'ol/extent';
import 'ol/ol.css';

import { apiClient } from '../../api/client';
import { DEFAULT_SITE_EXTENT, createMapProjection, createMapTileGrid } from '../layout/mapProjection';
import { type EditorSource, type LayerSemantic, SNAP_GRID_M } from './backgroundDoc';
import { applyCrs, type CrsParams, type Point } from './crs';
import { fs } from '../../theme/tokens';

export type BackgroundTool = 'select' | 'segment' | 'layer' | 'calibrate';

/** 집은 점 — 한 점이면 표식, 두 점이면 점선 + 가운데 라벨. 좌표는 현장 m. */
export interface CanvasMark {
  id: string;
  points: Point[];
  label?: string;
}

export interface BackgroundCanvasProps {
  source: EditorSource;
  crs: CrsParams;
  /** 겹쳐 볼 출발 버전 — `null` 이면 끈다. */
  ghost: { source: EditorSource; crs: CrsParams } | null;
  ghostLabel: string;
  originLabel: string;
  hiddenLayers: ReadonlySet<string>;
  tool: BackgroundTool;
  /** 격자(`SNAP_GRID_M`) · 끝점 · 변에 붙는다. */
  snap: boolean;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  onDrawSegment: (a: Point, b: Point) => void;
  onMoveSegment: (id: string, a: Point, b: Point) => void;
  marks: CanvasMark[];
  /** 집기 모드 — 다음 클릭을 `onPickPoint` 로 넘긴다(도구보다 앞선다). */
  picking: boolean;
  onPickPoint: (site: Point) => void;
  onPointerMove?: (site: Point | null) => void;
  onResolutionChange?: (resolution: number) => void;
  /** 발행된 타일을 그 버전의 범위에 깐다(래스터 보정의 바탕). `null` 이면 없다. */
  tiles?: BackgroundTiles | null;
}

export interface BackgroundTiles {
  mapId: string;
  versionId: string;
  maxZoom: number;
  /** 발행 버전의 범위 — 타일 격자의 원점이자 처음 맞출 화면. */
  extent: [number, number, number, number];
}

const FIT_PADDING = [48, 48, 48, 48];
const SNAP_PX = 10;
const HIT_PX = 6;

const toGrid = (value: number) => Math.round(value / SNAP_GRID_M) * SNAP_GRID_M;

export default function BackgroundCanvas(props: BackgroundCanvasProps) {
  const { source, crs, ghost, ghostLabel, originLabel, hiddenLayers, tool, snap, selectedId, marks, picking, tiles } = props;
  const theme = useTheme();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mapRef = useRef<OlMap | null>(null);
  const sourcesRef = useRef<{ ghost: OlVectorSource; drawing: OlVectorSource; marks: OlVectorSource } | null>(null);
  const layersRef = useRef<{ ghost: VectorLayer<OlVectorSource>; drawing: VectorLayer<OlVectorSource>; marks: VectorLayer<OlVectorSource> } | null>(null);
  const tileLayerRef = useRef<TileLayer<TileImage> | null>(null);
  const propsRef = useRef(props);
  const fittedCrsRef = useRef<CrsParams | null>(null);

  useEffect(() => {
    propsRef.current = props;
  });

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
    const tileLayer = new TileLayer<TileImage>({ opacity: 0.85 });
    tileLayerRef.current = tileLayer;
    const map = new OlMap({
      target: container,
      controls: [],
      layers: [tileLayer, layers.ghost, layers.drawing, layers.marks],
      // 보정이 도면을 옮기고 늘리므로 뷰를 현장 범위에 묶지 않는다(레이아웃 편집기와 다른 점).
      view: new View({ projection: createMapProjection(DEFAULT_SITE_EXTENT), center: [0, 0], resolution: 0.05 }),
    });
    mapRef.current = map;
    // 새 지도는 아직 아무 데도 맞춰지지 않았다 — 이전 지도의 기억을 들고 있으면 맞춤을 건너뛴다.
    fittedCrsRef.current = null;

    map.on('singleclick', (event) => {
      const current = propsRef.current;
      if (current.picking) {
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
        current.onPickPoint({ x, y });
        return;
      }
      if (current.tool !== 'select') return;
      const hit = map.forEachFeatureAtPixel(event.pixel, (feature) => feature, {
        layerFilter: (layer) => layer === layers.drawing,
        hitTolerance: HIT_PX,
      });
      current.onSelect(hit ? String(hit.getId()) : null);
    });
    map.on('pointermove', (event) => {
      propsRef.current.onPointerMove?.({ x: event.coordinate[0], y: event.coordinate[1] });
    });
    map.getViewport().addEventListener('pointerleave', () => propsRef.current.onPointerMove?.(null));
    const view = map.getView();
    view.on('change:resolution', () => {
      const resolution = view.getResolution();
      if (resolution) propsRef.current.onResolutionChange?.(resolution);
    });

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
      tileLayerRef.current = null;
    };
  }, []);

  // 발행된 타일 — 레이아웃 캔버스와 같은 소스(인증 뒤라 fetch → objectURL). 격자는 그 버전의
  // 범위로 세우고 투영은 이 뷰의 것을 그대로 쓴다(둘 다 현장 m · 재투영 없음).
  useEffect(() => {
    const map = mapRef.current;
    const layer = tileLayerRef.current;
    if (!map || !layer) return undefined;
    if (!tiles) {
      layer.setSource(null);
      return undefined;
    }
    const { mapId, versionId, maxZoom, extent } = tiles;
    const tileSource = new TileImage({
      projection: map.getView().getProjection(),
      tileGrid: createMapTileGrid(extent, maxZoom),
      tileUrlFunction: ([z, x, y]) => `/maps/${mapId}/versions/${versionId}/tiles/${z}/${x}/${y}`,
      tileLoadFunction: (tile, src) => {
        const image = (tile as ImageTile).getImage() as HTMLImageElement;
        void apiClient
          .getBlob(src)
          .then((blob) => {
            const objectUrl = URL.createObjectURL(blob);
            image.onload = () => URL.revokeObjectURL(objectUrl);
            image.onerror = () => URL.revokeObjectURL(objectUrl);
            image.src = objectUrl;
          })
          .catch(() => tile.setState(TileState.ERROR));
      },
    });
    layer.setSource(tileSource);
    return () => {
      layer.setSource(null);
      tileSource.dispose();
    };
  }, [tiles]);

  // 선분 — 문서 · 보정 · 숨김이 바뀌면 다시 그린다. 화면은 **보정이 바뀔 때만** 다시 맞춘다:
  // 선분을 하나 고칠 때마다 화면이 움직이면 다음 점을 놓칠 자리를 잃는다.
  useEffect(() => {
    const map = mapRef.current;
    const sources = sourcesRef.current;
    if (!map || !sources) return;
    const build = (from: EditorSource, with_: CrsParams, skip: ReadonlySet<string>) => {
      const semantics = new Map(from.layers.map((layer) => [layer.id, layer.semantic]));
      return from.segments.flatMap((segment) => {
        if (skip.has(segment.layerId)) return [];
        const a = applyCrs(with_, segment.x1, segment.y1);
        const b = applyCrs(with_, segment.x2, segment.y2);
        const feature = new Feature(new LineString([[a.x, a.y], [b.x, b.y]]));
        feature.setId(segment.id);
        feature.set('semantic', semantics.get(segment.layerId) ?? 'drawing');
        return [feature];
      });
    };
    sources.drawing.clear();
    sources.drawing.addFeatures(build(source, crs, hiddenLayers));
    sources.ghost.clear();
    if (ghost) sources.ghost.addFeatures(build(ghost.source, ghost.crs, new Set()));

    if (fittedCrsRef.current !== crs) {
      const extent = createEmpty();
      for (const drawn of [sources.drawing, sources.ghost]) {
        const bounds = drawn.getExtent();
        if (bounds && !isEmpty(bounds)) extend(extent, bounds);
      }
      if (tiles) extend(extent, tiles.extent);
      if (!isEmpty(extent)) {
        map.updateSize();
        map.getView().fit(extent, { padding: FIT_PADDING, duration: 200 });
        fittedCrsRef.current = crs;
      }
    }
  }, [source, crs, ghost, hiddenLayers, tiles]);

  // 도구의 상호작용 — 그리기(선분) · 끝점 이동(선택). 피처를 다시 만든 뒤에 붙어야 하므로 문서에도 묶인다.
  useEffect(() => {
    const map = mapRef.current;
    const sources = sourcesRef.current;
    if (!map || !sources || picking) return undefined;
    const added: (Draw | Modify | Snap)[] = [];
    const cleanups: (() => void)[] = [];
    // OL Snap 이 끝점 · 변에 붙였는지 — 붙지 않은 점만 격자에 맞춘다(붙은 점을 격자로 밀면 떨어진다).
    let snapped = false;
    const adjust = (coordinate: number[]) => (snap && !snapped ? [toGrid(coordinate[0]), toGrid(coordinate[1])] : coordinate);
    const asPoint = (coordinate: number[]): Point => ({ x: coordinate[0], y: coordinate[1] });

    if (tool === 'segment') {
      // 찍은 점은 **찍힌 순간**의 맞춤(스냅 · 격자)으로 굳힌다 — 마지막 좌표만 움직이는 점이다.
      // OL 은 첫 클릭에 같은 점 둘로 스케치를 열므로, 굳힐 값이 아직 없으면 그 점을 그 자리에서 맞춘다.
      let committed: number[][] = [];
      let moving: number[] | null = null;
      const reset = () => {
        committed = [];
        moving = null;
      };
      const draw = new Draw({
        type: 'LineString',
        maxPoints: 2,
        stopClick: true,
        geometryFunction: (coordinates, geometry) => {
          const raw = coordinates as number[][];
          while (committed.length < raw.length - 1) committed.push(moving ?? adjust(raw[committed.length]));
          moving = adjust(raw[raw.length - 1]);
          const next = [...committed.slice(0, raw.length - 1), moving];
          const line = (geometry as LineString | undefined) ?? new LineString(next);
          line.setCoordinates(next);
          return line;
        },
      });
      draw.on('drawabort', reset);
      // Esc = 그리던 선분을 버린다(OL Draw 에는 기본 취소 키가 없다).
      const onKey = (event: KeyboardEvent) => {
        if (event.key === 'Escape') draw.abortDrawing();
      };
      window.addEventListener('keydown', onKey);
      cleanups.push(() => window.removeEventListener('keydown', onKey));
      draw.on('drawend', (event) => {
        reset();
        const [a, b] = (event.feature.getGeometry() as LineString).getCoordinates();
        if (a && b && (a[0] !== b[0] || a[1] !== b[1])) propsRef.current.onDrawSegment(asPoint(a), asPoint(b));
      });
      added.push(draw);
    }

    const selected = tool === 'select' && selectedId ? sources.drawing.getFeatureById(selectedId) : null;
    if (selected instanceof Feature) {
      const before = (selected.getGeometry() as LineString).getCoordinates();
      // 선분은 끝점 둘이다 — 가운데를 끌어 꺾는 것은 막는다.
      const modify = new Modify({ features: new Collection([selected]), insertVertexCondition: never, pixelTolerance: SNAP_PX });
      modify.on('modifyend', () => {
        const after = (selected.getGeometry() as LineString).getCoordinates();
        const [a, b] = after.map((coordinate, index) =>
          coordinate[0] === before[index][0] && coordinate[1] === before[index][1] ? coordinate : adjust(coordinate),
        );
        propsRef.current.onMoveSegment(String(selected.getId()), asPoint(a), asPoint(b));
      });
      added.push(modify);
    }

    if (snap && added.length > 0) {
      const snapper = new Snap({ source: sources.drawing, pixelTolerance: SNAP_PX });
      snapper.on('snap', () => {
        snapped = true;
      });
      snapper.on('unsnap', () => {
        snapped = false;
      });
      added.push(snapper);
    }
    for (const interaction of added) map.addInteraction(interaction);
    return () => {
      for (const interaction of added) map.removeInteraction(interaction);
      for (const cleanup of cleanups) cleanup();
    };
  }, [tool, snap, selectedId, picking, source, crs, hiddenLayers]);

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
    const handle = new CircleStyle({ radius: 6, fill: new Fill({ color: primary }), stroke: new Stroke({ color: paper, width: 1.5 }) });
    const selectedStyle = [
      new Style({ stroke: new Stroke({ color: primary, width: 5 }) }),
      new Style({ image: handle, geometry: (feature) => new OlPoint((feature.getGeometry() as LineString).getFirstCoordinate()) }),
      new Style({ image: handle, geometry: (feature) => new OlPoint((feature.getGeometry() as LineString).getLastCoordinate()) }),
    ];
    layers.drawing.setStyle((feature) =>
      feature.getId() === selectedId && tool === 'select'
        ? selectedStyle
        : (bySemantic[feature.get('semantic') as LayerSemantic] ?? bySemantic.drawing),
    );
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
      if (role === 'pick') return new Style({ image: handle });
      const text = String(feature.get('label') ?? '');
      return new Style({
        stroke: new Stroke({ color: primary, width: 1.5, lineDash: [6, 4] }),
        text: text ? label(text, -14) : undefined,
      });
    });
  }, [theme, selectedId, tool]);

  return (
    <Box sx={{ position: 'absolute', inset: 0 }}>
      <Box
        ref={containerRef}
        data-testid="background-canvas"
        sx={{
          position: 'absolute',
          inset: 0,
          cursor: picking || tool === 'segment' ? 'crosshair' : 'default',
          bgcolor: theme.palette.mode === 'dark' ? '#171717' : '#fbfcfd',
          // 모눈 — 빈 자리도 「평면」으로 읽히게(시안 canvasGridBg). 스냅 격자(0.1 m)와는 다른 장식이다.
          backgroundImage: `linear-gradient(${theme.palette.divider} 1px, transparent 1px), linear-gradient(90deg, ${theme.palette.divider} 1px, transparent 1px)`,
          backgroundSize: '24px 24px',
        }}
      />
      {ghost && (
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
            fontSize: fs.tag,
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
