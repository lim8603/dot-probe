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

describe('server document and editor document', () => {
  it('round-trips unchanged when nothing is edited', () => {
    expect(toVectorSource(fromVectorSource(SERVER))).toEqual(SERVER);
  });

  it('deleting a layer takes its segments and shifts the remaining layer indices', () => {
    const source = removeLayer(fromVectorSource(SERVER), 'L0');
    expect(toVectorSource(source)).toEqual({
      layers: [{ name: 'A-DOOR', semantic: 'drawing' }],
      segments: [{ layer: 0, x1: 2000, y1: 0, x2: 3000, y2: 0 }],
    });
  });

  it('trims layer names in the save body', () => {
    const source = updateLayer(fromVectorSource(SERVER), 'L1', { name: '  doors ' });
    expect(toVectorSource(source).layers[1].name).toBe('doors');
  });
});

describe('layer names', () => {
  it('server rule: not empty and unique after trimming', () => {
    const source = fromVectorSource(SERVER);
    expect(layerNameProblem(source, 'L1', '  ')).toBe('empty');
    expect(layerNameProblem(source, 'L1', ' WALLS ')).toBe('duplicate');
    expect(layerNameProblem(source, 'L1', 'A-DOOR')).toBeNull();
  });

  it('a new name takes the first free number', () => {
    const source = addLayer(fromVectorSource(SERVER), { id: 'x', name: '레이어 1', semantic: 'drawing' });
    expect(nextLayerName(source, '레이어')).toBe('레이어 2');
  });
});

describe('change counting', () => {
  it('no edits means no changes, including edits undone', () => {
    const base = baseline();
    expect(docChanges(base, base)).toEqual([]);
    const moved = updateSegment(base.source, 'S0', { x2: 9000 });
    const back = updateSegment(moved, 'S0', { x2: 10000 });
    expect(docChanges(base, { ...base, source: back })).toEqual([]);
  });

  it('one line per kind', () => {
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

  it('a layer deletion counts the layer plus its segments', () => {
    const base = baseline();
    expect(docChanges(base, { ...base, source: removeLayer(base.source, 'L0') })).toEqual([
      { kind: 'segmentsRemoved', count: 2 },
      { kind: 'layersRemoved', count: 1 },
    ]);
  });
});
