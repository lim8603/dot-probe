/**
 * Background editor canvas. Before publishing, the client draws the vectors itself; tiles
 * exist only after saving (ADR-064). Segments in drawing coordinates are placed in site
 * metres with the current calibration (CRS), so a calibration edit shows its result at
 * once. Overlays (zones, nodes, ports, equipment) are not shown; they belong to the layout
 * editor.
 *
 * The canvas never edits the document: it only reports picked points, drawn segments and
 * moved endpoints in site metres, and the caller converts them back to drawing coordinates.
 * Features are always rebuilt from the document.
 *
 * A raster (PNG) has no segments: the published tiles lie where they were published, as
 * the backdrop for picking, and the document is the picture's frame (a pixel rectangle),
 * which shows where the picture lands under the new calibration.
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

/**
 * Picked points: one draws a marker, two draw a dashed line with a label in the middle.
 * Coordinates in site metres.
 */
export interface CanvasMark {
  id: string;
  points: Point[];
  label?: string;
}

export interface BackgroundCanvasProps {
  source: EditorSource;
  crs: CrsParams;
  /** Baseline version drawn underneath for comparison; `null` hides it. */
  ghost: { source: EditorSource; crs: CrsParams } | null;
  ghostLabel: string;
  originLabel: string;
  hiddenLayers: ReadonlySet<string>;
  tool: BackgroundTool;
  /** Snaps to the grid (`SNAP_GRID_M`), endpoints and edges. */
  snap: boolean;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  onDrawSegment: (a: Point, b: Point) => void;
  onMoveSegment: (id: string, a: Point, b: Point) => void;
  marks: CanvasMark[];
  /** Pick mode: the next click goes to `onPickPoint`, ahead of the active tool. */
  picking: boolean;
  onPickPoint: (site: Point) => void;
  onPointerMove?: (site: Point | null) => void;
  onResolutionChange?: (resolution: number) => void;
  /** Published tiles laid over the version's extent, the backdrop for raster calibration; `null` when absent. */
  tiles?: BackgroundTiles | null;
}

export interface BackgroundTiles {
  mapId: string;
  versionId: string;
  maxZoom: number;
  /** Extent of the published version: the tile grid origin and the initial view. */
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
      // Calibration moves and stretches the drawing, so the view is not bound to the site extent,
      // unlike the layout editor.
      view: new View({ projection: createMapProjection(DEFAULT_SITE_EXTENT), center: [0, 0], resolution: 0.05 }),
    });
    mapRef.current = map;
    // A new map has not been fitted yet; keeping the previous map's memory would skip the fit.
    fittedCrsRef.current = null;

    map.on('singleclick', (event) => {
      const current = propsRef.current;
      if (current.picking) {
        // Endpoint snap: calibration reference points are usually drawing corners, and a point off
        // by a few pixels multiplies its error across the whole site when it sets the scale.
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

    // E2E-only hook, present only under the vite dev server: browser tests read site metres to
    // screen pixels through it.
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

  // Published tiles, fetched like the layout canvas does (behind auth, so fetch then object
  // URL). The grid is built from the version's extent and the projection is this view's own
  // (both in site metres, no reprojection).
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

  // Segments redraw when the document, calibration or hidden layers change. The view refits
  // only when the calibration changes: moving it on every segment edit would lose the spot
  // for the next point.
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

  // Tool interactions: drawing (segment) and endpoint moves (select). They must attach after
  // the features are rebuilt, so they depend on the document too.
  useEffect(() => {
    const map = mapRef.current;
    const sources = sourcesRef.current;
    if (!map || !sources || picking) return undefined;
    const added: (Draw | Modify | Snap)[] = [];
    const cleanups: (() => void)[] = [];
    // Whether OL Snap attached the point to an endpoint or edge; only unattached points go to
    // the grid, since pushing an attached point to the grid would detach it.
    let snapped = false;
    const adjust = (coordinate: number[]) => (snap && !snapped ? [toGrid(coordinate[0]), toGrid(coordinate[1])] : coordinate);
    const asPoint = (coordinate: number[]): Point => ({ x: coordinate[0], y: coordinate[1] });

    if (tool === 'segment') {
      // Each clicked point is frozen with the snap in effect when it was clicked; only the last
      // coordinate is the moving point. OL opens the sketch with the same point twice on the first
      // click, so when there is nothing frozen yet that point is snapped in place.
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
      // Esc discards the segment being drawn; OL Draw has no default cancel key.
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
      // A segment is two endpoints; dragging its middle to bend it is blocked.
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

  // Markers. The site origin (0, 0) is always shown: an origin calibration lands exactly there.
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

  // Not colour alone (WCAG): each semantic has its own line pattern, and the baseline
  // version is dashed.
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
          // Grid paper so empty space still reads as a plane; decoration, unrelated to the 0.1 m snap grid.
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
