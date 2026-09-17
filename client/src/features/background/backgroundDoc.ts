import type { components } from '../../api/types';
import { type CrsChange, type CrsParams, crsChanges } from './crs';

type VectorSource = components['schemas']['VectorSource'];
export type LayerSemantic = components['schemas']['LayerSemantic'];

/**
 * 편집기 안의 문서 — 서버 문서(`VectorSource`)는 선분이 레이어를 **배열 자리**로 가리키고 선분에
 * 이름이 없다. 편집 중에는 레이어가 지워지고 선분이 드나들므로 둘 다 id 를 준다: 자리가 밀려도
 * 가리키는 것이 바뀌지 않고, 「무엇이 바뀌었나」를 출발 버전과 id 로 맞대어 셀 수 있다.
 */
export interface EditorLayer {
  id: string;
  name: string;
  semantic: LayerSemantic;
}

export interface EditorSegment {
  id: string;
  layerId: string;
  /** 도면 좌표(보정 전) — 보정은 좌표를 고치지 않는다(ADR-064 결정 3). */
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

/** 저장 본문으로 — 레이어 순서를 지키고, 레이어를 잃은 선분은 싣지 않는다(레이어 삭제가 함께 지운다). */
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

/** 스냅 격자(현장 m) — 끝점 · 변에 붙지 않은 점이 맞춰지는 간격. */
export const SNAP_GRID_M = 0.1;

let sequence = 0;
/** 이 세션에서 새로 만든 것의 id — 출발 버전의 `L0` · `S0` 꼴과 겹치지 않는다. */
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

/** 레이어를 지우면 그 위의 선분도 함께 간다 — 주인 없는 선분은 서버가 받지 않는다. */
export function removeLayer(source: EditorSource, id: string): EditorSource {
  return {
    layers: source.layers.filter((layer) => layer.id !== id),
    segments: source.segments.filter((segment) => segment.layerId !== id),
  };
}

/** 새 레이어의 기본 이름 — 서버는 (다듬은) 이름의 중복을 거절한다. */
export function nextLayerName(source: EditorSource, base: string): string {
  const taken = new Set(source.layers.map((layer) => layer.name.trim()));
  for (let n = 1; ; n += 1) {
    const candidate = `${base} ${n}`;
    if (!taken.has(candidate)) return candidate;
  }
}

/** 레이어 이름이 서버 규칙(비어 있지 않음 · 다듬은 뒤 중복 없음)에 맞는가. */
export function layerNameProblem(source: EditorSource, id: string, name: string): 'empty' | 'duplicate' | null {
  const trimmed = name.trim();
  if (!trimmed) return 'empty';
  return source.layers.some((layer) => layer.id !== id && layer.name.trim() === trimmed) ? 'duplicate' : null;
}

/** 저장 확인 · 닫기 확인이 세는 변경 — 종류마다 한 줄. */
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
