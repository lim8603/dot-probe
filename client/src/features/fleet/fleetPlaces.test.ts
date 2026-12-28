import { describe, expect, it } from 'vitest';
import { EMPTY_OVERLAY, parseOverlay, type OverlayDocument, type OverlayNode } from '../layout/overlayTypes';
import { endsAtDestination, placeLabel, plannedNode, routeEnds, shownOrigin, standPlaces } from './fleetPlaces';
import { toOverrideMap, type SolutionOverride } from './useSolutionOverrides';

const node = (id: string, x: number, extra: Partial<OverlayNode> = {}): OverlayNode => ({
  id,
  position: { x, y: 0, theta: 0 },
  constraints: [],
  ...extra,
});

const doc: OverlayDocument = {
  ...EMPTY_OVERLAY,
  nodes: [
    node('N-1', 0),
    node('N-2', 10, { constraints: ['no-stop'] }),
    node('N-3', 20, { constraints: ['charging-only'] }),
    node('N-4', 30),
    node('N-5', 40, { enabled: false }),
    node('N-6', 50),
  ],
  ports: [
    { id: 'P-4', node_id: 'N-4', label: 'Drop 4' },
    { id: 'P-4b', node_id: 'N-4' },
    { id: 'P-2', node_id: 'N-2' },
    { id: 'P-off', node_id: 'N-1', enabled: false },
    { id: 'P-eq', node_id: 'N-1', equip_id: 'E-1' },
  ],
  equipments: [{ id: 'E-1', equipment_type: 'conveyor', pose: { x: 0, y: 0, theta: 0 }, enabled: false }],
  zones: [
    {
      id: 'Z-1',
      name: 'Guard',
      taxonomy: 'safety',
      polygon: [
        [45, -5],
        [55, -5],
        [55, 5],
        [45, 5],
      ],
    },
  ],
};

const overridesOf = (rows: Pick<SolutionOverride, 'kind' | 'object_id' | 'enabled'>[]) =>
  toOverrideMap(rows as SolutionOverride[]);

describe('standPlaces', () => {
  it('offers only the ports and nodes the fleet lets a move end at, ports first', () => {
    const ids = standPlaces(doc, overridesOf([])).map((p) => p.id);
    expect(ids).toEqual(['P-4', 'P-4b', 'N-1', 'N-4']);
  });

  it('reads a port by its contact node and keeps its label', () => {
    expect(standPlaces(doc, overridesOf([]))[0]).toEqual({ id: 'P-4', name: 'Drop 4', node: 'N-4' });
  });

  it('follows the runtime overrides over the design values', () => {
    const ids = standPlaces(
      doc,
      overridesOf([
        { kind: 'node', object_id: 'N-4', enabled: false },
        { kind: 'node', object_id: 'N-5', enabled: true },
        { kind: 'equipment', object_id: 'E-1', enabled: true },
        { kind: 'zone', object_id: 'Z-1', enabled: false },
      ]),
    ).map((p) => p.id);
    expect(ids).toEqual(['P-eq', 'N-1', 'N-5', 'N-6']);
  });
});

describe('endsAtDestination', () => {
  const places = standPlaces(doc, overridesOf([]));

  it('reads a port, its contact node and a port sharing that node as the same destination', () => {
    expect(endsAtDestination(doc, places, 'P-4', 'P-4')).toBe(true);
    expect(endsAtDestination(doc, places, 'N-4', 'P-4')).toBe(true);
    expect(endsAtDestination(doc, places, 'P-4b', 'P-4')).toBe(true);
    expect(endsAtDestination(doc, places, 'P-4', 'N-4')).toBe(true);
  });

  it('reads any other place, an empty one or an unknown destination as not completing', () => {
    expect(endsAtDestination(doc, places, 'N-1', 'P-4')).toBe(false);
    expect(endsAtDestination(doc, places, '', 'P-4')).toBe(false);
    expect(endsAtDestination(doc, places, 'P-4', null)).toBe(false);
  });

  it('falls back to the same id when the layout has not loaded', () => {
    expect(endsAtDestination(EMPTY_OVERLAY, [], 'P-4', 'P-4')).toBe(true);
    expect(endsAtDestination(EMPTY_OVERLAY, [], 'N-4', 'P-4')).toBe(false);
  });
});

describe('plannedNode', () => {
  it('reads a port as its contact node, switched on or not, and a node as itself', () => {
    expect(plannedNode(doc, 'P-4')).toBe('N-4');
    expect(plannedNode(doc, 'P-off')).toBe('N-1');
    expect(plannedNode(doc, 'N-6')).toBe('N-6');
  });
});

describe('routeEnds', () => {
  // N-1, N-3 and N-5 are plain nodes; N-2 carries an unnamed port, N-4 two ports.
  const named: OverlayDocument = {
    ...EMPTY_OVERLAY,
    nodes: [
      node('N-1', 0, { label: 'Infeed' }),
      node('N-2', 10),
      node('N-3', 20, { label: 'Outfeed' }),
      node('N-4', 30),
      node('N-5', 40),
    ],
    ports: [
      { id: 'P-2', node_id: 'N-2' },
      { id: 'P-4', node_id: 'N-4', label: 'Drop 4' },
      { id: 'P-4b', node_id: 'N-4' },
    ],
  };

  it('names a plain node by its name or else id', () => {
    expect(routeEnds(named, ['N-1', 'N-5', 'N-3'])).toEqual({ from: 'Infeed', to: 'Outfeed' });
    expect(routeEnds(named, ['N-5', 'N-3'])).toEqual({ from: 'N-5', to: 'Outfeed' });
    expect(routeEnds(null, ['N-1', 'N-3'])).toEqual({ from: 'N-1', to: 'N-3' });
  });

  it('names an end that is a port by the port, and one with two ports on its node by both', () => {
    expect(routeEnds(named, ['N-2', 'N-3', 'N-1'])).toEqual({ from: 'P-2', to: 'Infeed' });
    expect(routeEnds(named, ['N-1', 'N-4'])).toEqual({ from: 'Infeed', to: 'Drop 4 · P-4b' });
  });

  it('names no start for a route of one node or one that ends where it began, and nothing for no route', () => {
    expect(routeEnds(named, ['N-3'])).toEqual({ from: null, to: 'Outfeed' });
    expect(routeEnds(named, ['N-1', 'N-2', 'N-1'])).toEqual({ from: null, to: 'Infeed' });
    expect(routeEnds(named, [])).toEqual({ from: null, to: null });
  });
});

describe('placeLabel', () => {
  it('names a port by its label and an unnamed place by its id', () => {
    expect(placeLabel(doc, 'P-4')).toBe('Drop 4');
    expect(placeLabel(doc, 'P-4b')).toBe('P-4b');
    expect(placeLabel({ ...doc, nodes: [node('N-9', 0, { label: 'Dock' })] }, 'N-9')).toBe('Dock');
  });

  it('keeps the id when the place is not in the layout, or there is no layout', () => {
    expect(placeLabel(doc, 'gone')).toBe('gone');
    expect(placeLabel(null, 'P-4')).toBe('P-4');
  });
});

describe('shownOrigin', () => {
  it('shows the start of a drive between two places that share a name', () => {
    const doc = parseOverlay({
      nodes: [
        { id: 'N1', position: { x: 0, y: 0, theta: 0 } },
        { id: 'N2', position: { x: 5, y: 0, theta: 0 } },
      ],
      ports: [
        { id: 'P1', node_id: 'N1', label: '투입' },
        { id: 'P2', node_id: 'N2', label: '투입' },
      ],
    });
    const ends = routeEnds(doc, ['N1', 'N2']);
    expect(ends).toEqual({ from: '투입', to: '투입' });
    expect(shownOrigin(ends.from, true)).toBe('투입');
  });

  it('shows nothing while the robot is not driving or the route has no separate start', () => {
    expect(shownOrigin('P1', false)).toBeNull();
    expect(shownOrigin(null, true)).toBeNull();
  });
});
