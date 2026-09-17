import { describe, expect, it } from 'vitest';
import {
  addLayer,
  addSegment,
  type BackgroundDoc,
  docChanges,
  fromVectorSource,
  layerNameProblem,
  nextLayerName,
  removeLayer,
  removeSegment,
  toVectorSource,
  updateLayer,
  updateSegment,
} from './backgroundDoc';

const SERVER = {
  layers: [
    { name: 'WALLS', semantic: 'structure' as const },
    { name: 'A-DOOR', semantic: 'drawing' as const },
  ],
  segments: [
    { layer: 0, x1: 0, y1: 0, x2: 10000, y2: 0 },
    { layer: 0, x1: 10000, y1: 0, x2: 10000, y2: 6000 },
    { layer: 1, x1: 2000, y1: 0, x2: 3000, y2: 0 },
  ],
};
const CRS = { unit_scale: 0.001, origin_x: 0, origin_y: 0, y_axis_down: false, rotation_deg: 0 };

function baseline(): BackgroundDoc {
  return { source: fromVectorSource(SERVER), crs: CRS };
}

describe('서버 문서 ↔ 편집기 문서', () => {
  it('고치지 않으면 그대로 돌아간다', () => {
    expect(toVectorSource(fromVectorSource(SERVER))).toEqual(SERVER);
  });

  it('레이어를 지우면 선분이 함께 가고 남은 선분의 자리 번호가 당겨진다', () => {
    const source = removeLayer(fromVectorSource(SERVER), 'L0');
    expect(toVectorSource(source)).toEqual({
      layers: [{ name: 'A-DOOR', semantic: 'drawing' }],
      segments: [{ layer: 0, x1: 2000, y1: 0, x2: 3000, y2: 0 }],
    });
  });

  it('저장 본문의 레이어 이름은 다듬는다', () => {
    const source = updateLayer(fromVectorSource(SERVER), 'L1', { name: '  doors ' });
    expect(toVectorSource(source).layers[1].name).toBe('doors');
  });
});

describe('레이어 이름', () => {
  it('서버 규칙 — 비어 있지 않고, 다듬은 뒤 겹치지 않는다', () => {
    const source = fromVectorSource(SERVER);
    expect(layerNameProblem(source, 'L1', '  ')).toBe('empty');
    expect(layerNameProblem(source, 'L1', ' WALLS ')).toBe('duplicate');
    expect(layerNameProblem(source, 'L1', 'A-DOOR')).toBeNull();
  });

  it('새 이름은 비어 있는 번호를 찾는다', () => {
    const source = addLayer(fromVectorSource(SERVER), { id: 'x', name: '레이어 1', semantic: 'drawing' });
    expect(nextLayerName(source, '레이어')).toBe('레이어 2');
  });
});

describe('변경 세기', () => {
  it('고친 것이 없으면 없다 — 고쳤다 되돌려도 없다', () => {
    const base = baseline();
    expect(docChanges(base, base)).toEqual([]);
    const moved = updateSegment(base.source, 'S0', { x2: 9000 });
    const back = updateSegment(moved, 'S0', { x2: 10000 });
    expect(docChanges(base, { ...base, source: back })).toEqual([]);
  });

  it('종류마다 한 줄', () => {
    const base = baseline();
    let source = addSegment(base.source, { id: 'new', layerId: 'L1', x1: 0, y1: 0, x2: 1, y2: 1 });
    source = removeSegment(source, 'S1');
    source = updateSegment(source, 'S0', { x2: 9000 });
    source = updateSegment(source, 'S2', { layerId: 'L0' });
    source = addLayer(source, { id: 'added', name: 'NOTES', semantic: 'excluded' });
    source = updateLayer(source, 'L1', { semantic: 'structure' });
    expect(docChanges(base, { source, crs: { ...CRS, rotation_deg: -1.4 } })).toEqual([
      { kind: 'segmentsAdded', count: 1 },
      { kind: 'segmentsRemoved', count: 1 },
      { kind: 'segmentsMoved', count: 1 },
      { kind: 'segmentsRelayered', count: 1 },
      { kind: 'layersAdded', count: 1 },
      { kind: 'layersChanged', count: 1 },
      { kind: 'rotation', from: 0, to: -1.4 },
    ]);
  });

  it('레이어 삭제 = 레이어 하나 + 그 위의 선분', () => {
    const base = baseline();
    expect(docChanges(base, { ...base, source: removeLayer(base.source, 'L0') })).toEqual([
      { kind: 'segmentsRemoved', count: 2 },
      { kind: 'layersRemoved', count: 1 },
    ]);
  });
});
