import type { components } from '../../api/types';
import { type CrsChange, type CrsParams, crsChanges } from './crs';

type VectorSource = components['schemas']['VectorSource'];
export type LayerSemantic = components['schemas']['LayerSemantic'];

/**
 * The document inside the editor. In the server document (`VectorSource`) a segment points
 * at its layer by array index and segments have no name. Editing deletes layers and adds
 * or removes segments, so both get ids: a reference survives shifted indices, and what
 * changed can be counted by matching ids against the baseline version.
 */
export interface EditorLayer {
  id: string;
  name: string;
  semantic: LayerSemantic;
}

export interface EditorSegment {
  id: string;
  layerId: string;
  /** Drawing coordinates before calibration; calibration never rewrites them (ADR-064). */
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export interface EditorSource {
  layers: EditorLayer[];
  segments: EditorSegment[];
}

export interface BackgroundDoc {
  source: EditorSource;
  crs: CrsParams;
}

export function fromVectorSource(source: VectorSource): EditorSource {
  const layers = source.layers.map((layer, index) => ({ id: `L${index}`, name: layer.name, semantic: layer.semantic }));
  return {
    layers,
    segments: source.segments.map((segment, index) => ({
      id: `S${index}`,
      layerId: layers[segment.layer]?.id ?? layers[0]?.id ?? '',
      x1: segment.x1,
      y1: segment.y1,
      x2: segment.x2,
      y2: segment.y2,
    })),
  };
}

/**
 * To the save body: keeps layer order and drops segments whose layer is gone (deleting a
 * layer removes them too).
 */
export function toVectorSource(source: EditorSource): VectorSource {
  const indexOf = new Map(source.layers.map((layer, index) => [layer.id, index]));
  return {
    layers: source.layers.map((layer) => ({ name: layer.name.trim(), semantic: layer.semantic })),
    segments: source.segments.flatMap((segment) => {
      const layer = indexOf.get(segment.layerId);
      return layer === undefined ? [] : [{ layer, x1: segment.x1, y1: segment.y1, x2: segment.x2, y2: segment.y2 }];
    }),
  };
}

/** Snap grid in site metres: the spacing a point snaps to when it is not on an endpoint or edge. */
export const SNAP_GRID_M = 0.1;

let sequence = 0;
/** Id for something created in this session; never collides with the baseline's `L0` / `S0` form. */
export function newId(prefix: 'layer' | 'segment'): string {
  sequence += 1;
  return `${prefix}-${sequence}`;
}

export function addSegment(source: EditorSource, segment: EditorSegment): EditorSource {
  return { ...source, segments: [...source.segments, segment] };
}

export function updateSegment(source: EditorSource, id: string, patch: Partial<Omit<EditorSegment, 'id'>>): EditorSource {
  return { ...source, segments: source.segments.map((segment) => (segment.id === id ? { ...segment, ...patch } : segment)) };
}

export function removeSegment(source: EditorSource, id: string): EditorSource {
  return { ...source, segments: source.segments.filter((segment) => segment.id !== id) };
}

export function addLayer(source: EditorSource, layer: EditorLayer): EditorSource {
  return { ...source, layers: [...source.layers, layer] };
}

export function updateLayer(source: EditorSource, id: string, patch: Partial<Omit<EditorLayer, 'id'>>): EditorSource {
  return { ...source, layers: source.layers.map((layer) => (layer.id === id ? { ...layer, ...patch } : layer)) };
}

/** Deleting a layer takes its segments along; the server rejects segments without a layer. */
export function removeLayer(source: EditorSource, id: string): EditorSource {
  return {
    layers: source.layers.filter((layer) => layer.id !== id),
    segments: source.segments.filter((segment) => segment.layerId !== id),
  };
}

/** Default name for a new layer; the server rejects duplicate (trimmed) names. */
export function nextLayerName(source: EditorSource, base: string): string {
  const taken = new Set(source.layers.map((layer) => layer.name.trim()));
  for (let n = 1; ; n += 1) {
    const candidate = `${base} ${n}`;
    if (!taken.has(candidate)) return candidate;
  }
}

/** Whether a layer name meets the server rule: not empty and unique after trimming. */
export function layerNameProblem(source: EditorSource, id: string, name: string): 'empty' | 'duplicate' | null {
  const trimmed = name.trim();
  if (!trimmed) return 'empty';
  return source.layers.some((layer) => layer.id !== id && layer.name.trim() === trimmed) ? 'duplicate' : null;
}

/** Changes counted by the save and close confirmations; one line per kind. */
export type DocChange =
  | { kind: 'segmentsAdded' | 'segmentsRemoved' | 'segmentsMoved' | 'segmentsRelayered'; count: number }
  | { kind: 'layersAdded' | 'layersRemoved' | 'layersChanged'; count: number }
  | CrsChange;

export function docChanges(baseline: BackgroundDoc, doc: BackgroundDoc): DocChange[] {
  const changes: DocChange[] = [];
  if (baseline.source !== doc.source) {
    const before = new Map(baseline.source.segments.map((segment) => [segment.id, segment]));
    let added = 0;
    let moved = 0;
    let relayered = 0;
    for (const segment of doc.source.segments) {
      const was = before.get(segment.id);
      if (!was) {
        added += 1;
        continue;
      }
      before.delete(segment.id);
      if (was === segment) continue;
      if (was.x1 !== segment.x1 || was.y1 !== segment.y1 || was.x2 !== segment.x2 || was.y2 !== segment.y2) moved += 1;
      if (was.layerId !== segment.layerId) relayered += 1;
    }
    const layersBefore = new Map(baseline.source.layers.map((layer) => [layer.id, layer]));
    let layersAdded = 0;
    let layersChanged = 0;
    for (const layer of doc.source.layers) {
      const was = layersBefore.get(layer.id);
      if (!was) layersAdded += 1;
      else {
        layersBefore.delete(layer.id);
        if (was.name.trim() !== layer.name.trim() || was.semantic !== layer.semantic) layersChanged += 1;
      }
    }
    const push = (kind: Exclude<DocChange['kind'], CrsChange['kind']>, count: number) => {
      if (count > 0) changes.push({ kind, count });
    };
    push('segmentsAdded', added);
    push('segmentsRemoved', before.size);
    push('segmentsMoved', moved);
    push('segmentsRelayered', relayered);
    push('layersAdded', layersAdded);
    push('layersRemoved', layersBefore.size);
    push('layersChanged', layersChanged);
  }
  return [...changes, ...crsChanges(baseline.crs, doc.crs)];
}
