import { describe, expect, it } from 'vitest';
import { parseOverlay, portEnabled, serializeOverlay } from './overlayTypes';

const pose = (x: number, y: number, theta = 0) => ({ x, y, theta });

describe('parseOverlay', () => {
  it('parses the five collections and keeps unknown keys in preserved', () => {
    const doc = parseOverlay({
      zones: [{ id: 'z1', name: '픽존', taxonomy: 'work', polygon: [[0, 0], [1, 0], [1, 1]] }],
      nodes: [{ id: 'n1', label: '픽업', position: pose(1, 2), constraints: ['no-stop'] }],
      links: [{ id: 'l1', from: 'n1', to: 'n1' }],
      ports: [{ id: 'p1', node_id: 'n1', level: 2 }],
      equipments: [{ id: 'e1', equipment_type: 'Charger', pose: pose(5, 6) }],
      annotations: { future: 'kind' },
    });
    expect(doc.zones).toHaveLength(1);
    expect(doc.nodes[0]).toEqual({ id: 'n1', label: '픽업', position: pose(1, 2), constraints: ['no-stop'] });
    expect(doc.links).toHaveLength(1);
    expect(doc.ports[0].node_id).toBe('n1');
    expect(doc.ports[0].level).toBe(2);
    expect(doc.equipments[0].equipment_type).toBe('Charger');
    expect(doc.preserved).toEqual({ annotations: { future: 'kind' } });
  });

  it('parses port direction; a missing or unknown value means no direction (both ways)', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      ports: [
        { id: 'in', node_id: 'n1', direction: 'In' },
        { id: 'plain', node_id: 'n1' },
        { id: 'bogus', node_id: 'n1', direction: 'inbound' },
      ],
    });
    const byId = Object.fromEntries(doc.ports.map((p) => [p.id, p]));
    expect(byId.in.direction).toBe('In');
    expect(byId.plain.direction).toBeUndefined();
    expect(byId.bogus.direction).toBeUndefined();
  });

  it('keeps a port owner (equip_id) only when it is a string; without one the port is physical-only', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      ports: [
        { id: 'owned', node_id: 'n1', equip_id: 'e1' },
        { id: 'free', node_id: 'n1' },
        { id: 'blank', node_id: 'n1', equip_id: '' },
        { id: 'odd', node_id: 'n1', equip_id: 7 },
      ],
    });
    const byId = Object.fromEntries(doc.ports.map((p) => [p.id, p]));
    expect(byId.owned.equip_id).toBe('e1');
    expect(byId.free.equip_id).toBeUndefined();
    expect(byId.blank.equip_id).toBeUndefined();
    expect(byId.odd.equip_id).toBeUndefined();
  });

  it('keeps a port comm id only when it is a non-empty string, and it stays in the saved envelope', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      ports: [
        { id: 'rf', node_id: 'n1', equip_id: 'e1', comm_id: 'STK02-A' },
        { id: 'blank', node_id: 'n1', comm_id: '  ' },
        { id: 'odd', node_id: 'n1', comm_id: 7 },
      ],
    });
    const byId = Object.fromEntries(doc.ports.map((p) => [p.id, p]));
    expect(byId.rf.comm_id).toBe('STK02-A');
    expect(byId.blank.comm_id).toBeUndefined();
    expect(byId.odd.comm_id).toBeUndefined();
    const out = serializeOverlay(doc) as { ports: { id: string; comm_id?: string }[] };
    expect(out.ports.find((p) => p.id === 'rf')?.comm_id).toBe('STK02-A');
    expect(out.ports.find((p) => p.id === 'blank')).not.toHaveProperty('comm_id');
  });

  it('drops a dangling link (unknown node) since it cannot be drawn', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      links: [
        { id: 'ok', from: 'n1', to: 'n1' },
        { id: 'dangling', from: 'n1', to: 'ghost' },
      ],
    });
    expect(doc.links.map((l) => l.id)).toEqual(['ok']);
  });

  it('drops malformed items silently (a missing theta becomes 0)', () => {
    const doc = parseOverlay({
      nodes: [
        { id: 'good', position: { x: 1, y: 2 } },
        { id: 'bad', position: { x: 'left', y: 2 } },
        { position: pose(0, 0) },
      ],
      // A port without a contact node is valid (the tray); an item without an id is dropped.
      ports: [{ id: 'p1' }, { node_id: 'good' }],
      equipments: [{ id: 'e1', pose: pose(0, 0) }],
    });
    expect(doc.nodes).toHaveLength(1);
    expect(doc.nodes[0].position.theta).toBe(0);
    expect(doc.ports).toHaveLength(1);
    expect(doc.ports[0].node_id).toBeUndefined();
    expect(doc.equipments).toHaveLength(0);
  });

  it('a unit port reference reads instance values but saves only the reference, contact node and enabled flag (ADR-066)', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0), enabled: false }],
      links: [{ id: 'l1', from: 'n1', to: 'n1', enabled: 'no' }],
      ports: [
        { id: 'pl-A1', equip_id: 'pl', equipment_port_id: 'A1', label: '좌측', level: 0, comm_id: 'STK-A', direction: 'In', offset: { x: 250, y: 0, z: 1200 }, contact_offset: { x: 0, y: -40, z: 1250 }, senses_payload: true, equipment_enabled: false, enabled: true, node_id: 'n1' },
        { id: 'free', node_id: 'n1', label: '물리', direction: 'Out', enabled: false },
      ],
    });
    expect(doc.nodes[0].enabled).toBe(false);
    expect(doc.links[0].enabled, 'a non-boolean means enabled (absent)').toBeUndefined();
    const unit = doc.ports.find((p) => p.id === 'pl-A1');
    expect(unit).toMatchObject({
      equipment_port_id: 'A1', label: '좌측', comm_id: 'STK-A', direction: 'In',
      contact_offset: { x: 0, y: -40, z: 1250 }, senses_payload: true, equipment_enabled: false, enabled: true,
    });
    expect(unit, 'the retired offset from the equipment origin is not read').not.toHaveProperty('offset');
    const out = serializeOverlay(doc) as { ports: Record<string, unknown>[] };
    const saved = out.ports.find((p) => p.id === 'pl-A1');
    expect(saved, 'the placement writes only the contact node and the enabled flag').toEqual({
      id: 'pl-A1', equip_id: 'pl', equipment_port_id: 'A1', node_id: 'n1', enabled: true,
    });
    expect(
      out.ports.find((p) => p.id === 'free'),
      'a physical-only port keeps its own direction; no instance fills it in',
    ).toMatchObject({ label: '물리', direction: 'Out', enabled: false });
  });

  it('a physical port on equipment keeps its own contact offset; a floor spot drops it', () => {
    const offset = { x: 400, y: 0, z: 300 };
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      ports: [
        { id: 'owned', equip_id: 'pl', node_id: 'n1', contact_offset: offset },
        { id: 'floor', node_id: 'n1', contact_offset: offset },
      ],
    });
    const out = serializeOverlay(doc) as { ports: Record<string, unknown>[] };
    expect(
      out.ports.find((p) => p.id === 'owned')?.contact_offset,
      'no instance holds it, and the promotion gate asks for it (ADR-094)',
    ).toEqual(offset);
    expect(out.ports.find((p) => p.id === 'floor')).not.toHaveProperty('contact_offset');
  });

  it('port effective enabled = placement ?? instance ?? enabled (ADR-066)', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      ports: [
        { id: 'a', node_id: 'n1', equip_id: 'pl', equipment_port_id: 'A1', equipment_enabled: false },
        { id: 'b', node_id: 'n1', equip_id: 'pl', equipment_port_id: 'A2', equipment_enabled: false, enabled: true },
        { id: 'c', node_id: 'n1', equip_id: 'pl', equipment_port_id: 'A3', equipment_enabled: true, enabled: false },
        { id: 'd', node_id: 'n1' },
      ],
    });
    const of = (id: string) => portEnabled(doc.ports.find((p) => p.id === id)!);
    expect(of('a'), 'the instance disabled it').toBe(false);
    expect(of('b'), 'the placement enabled it').toBe(true);
    expect(of('c'), 'the placement disabled it').toBe(false);
    expect(of('d'), 'enabled when no value is set').toBe(true);
  });

  it('a legacy anchor (coordinates only, no contact node) does not become a port', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      anchors: [{ id: 'a1', pose: pose(3, 4, 1.5) }],
    });
    expect(doc.ports).toHaveLength(0);
    expect(doc.preserved.anchors, 'kept in the envelope, not erased').toBeDefined();
  });

  it('accepts several ports on one node (a multi-level rack)', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n100', position: pose(0, 0) }],
      ports: [
        { id: 'p-1f', node_id: 'n100', level: 1 },
        { id: 'p-2f', node_id: 'n100', level: 2 },
      ],
    });
    expect(doc.ports).toHaveLength(2);
    expect(doc.ports.every((p) => p.node_id === 'n100')).toBe(true);
  });

  it('keeps speed_limit and cost only when numeric', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }, { id: 'n2', position: pose(1, 1) }],
      links: [{ id: 'l1', from: 'n1', to: 'n2', speed_limit: '3', cost: 4 }],
    });
    expect(doc.links[0]).not.toHaveProperty('speed_limit');
    expect(doc.links[0].cost).toBe(4);
  });
});

describe('serializeOverlay', () => {
  it('a roundtrip keeps the keys of a node, link or port that the editor does not read', () => {
    const original = {
      nodes: [
        { id: 'a', position: pose(0, 0), from_generator: { lane: 3 } },
        { id: 'b', position: pose(2, 2) },
      ],
      links: [{ id: 'l', from: 'a', to: 'b', x_lane_pair: 'l~r', direction: 'Bidirectional' }],
      ports: [{ id: 'p', node_id: 'b', workspace: 'cell-1' }],
    };
    const out = serializeOverlay(parseOverlay(original));
    expect((out.nodes as Record<string, unknown>[])[0].from_generator).toEqual({ lane: 3 });
    const link = (out.links as Record<string, unknown>[])[0];
    expect(link.x_lane_pair).toBe('l~r');
    // A retired key the server refuses is not sent back.
    expect(link.direction).toBeUndefined();
    expect((out.ports as Record<string, unknown>[])[0].workspace).toBe('cell-1');
  });

  it('a roundtrip keeps the models that may wait on a node or in a zone, and a zone key it does not read (ADR-104)', () => {
    const square: [number, number][] = [
      [0, 0],
      [1, 0],
      [1, 1],
    ];
    const original = {
      zones: [{ id: 'bank', name: 'bank', taxonomy: 'wait', polygon: square, wait_models: ['m-1'], from_generator: 'cell-2' }],
      nodes: [
        { id: 'a', position: pose(0, 0), service_point: true, wait_models: ['m-2'] },
        { id: 'b', position: pose(2, 2), wait_models: [] },
      ],
    };
    const out = serializeOverlay(parseOverlay(original));
    const zone = (out.zones as Record<string, unknown>[])[0];
    expect(zone.wait_models).toEqual(['m-1']);
    expect(zone.from_generator).toBe('cell-2');
    const nodes = out.nodes as Record<string, unknown>[];
    expect(nodes[0].wait_models).toEqual(['m-2']);
    // An empty list means every model, which is what an absent one says.
    expect(nodes[1].wait_models).toBeUndefined();
  });

  it('a roundtrip keeps a curved link and drops a malformed curve (ADR-096)', () => {
    const trajectory = {
      degree: 2,
      knot_vector: [0, 0, 0, 1, 1, 1],
      control_points: [{ x: 0, y: 0 }, { x: 2, y: 0, weight: Math.SQRT1_2 }, { x: 2, y: 2 }],
    };
    const nodes = [
      { id: 'a', position: pose(0, 0) },
      { id: 'b', position: pose(2, 2) },
    ];
    const kept = serializeOverlay(parseOverlay({ nodes, links: [{ id: 'l', from: 'a', to: 'b', trajectory }] }));
    expect((kept.links as Record<string, unknown>[])[0].trajectory).toEqual(trajectory);

    const broken = { ...trajectory, control_points: [{ x: 0, y: 'north' }, { x: 2, y: 2 }] };
    const dropped = serializeOverlay(parseOverlay({ nodes, links: [{ id: 'l', from: 'a', to: 'b', trajectory: broken }] }));
    expect((dropped.links as Record<string, unknown>[])[0].trajectory).toBeUndefined();
  });

  it('a roundtrip returns the preserved keys', () => {
    const original = {
      zones: [{ id: 'z1', name: '', taxonomy: 'work', polygon: [[0, 0], [1, 0], [1, 1]] }],
      nodes: [{ id: 'n1', position: pose(1, 2) }],
      links: [],
      anchors: [],
      equipments: [],
      annotations: { future: 'kind' },
    };
    const out = serializeOverlay(parseOverlay(original));
    expect(out.annotations).toEqual({ future: 'kind' });
    expect(out.zones).toHaveLength(1);
    expect(out.nodes).toHaveLength(1);
  });

  it('a roundtrip keeps how links are driven and how near a node counts as reached', () => {
    const original = {
      nodes: [
        { id: 'entry', position: pose(0, 0) },
        { id: 'contact', position: pose(2, 0), constraints: ['dock', 'no-rotation'], arrival_radius: 0.05 },
      ],
      links: [
        {
          id: 'in',
          from: 'entry',
          to: 'contact',
          drive: { orientation: Math.PI, rotation_allowed: false, precise: true, stray: 1 },
        },
        { id: 'out', from: 'contact', to: 'entry', drive: { orientation_type: 'sideways' } },
      ],
      node_arrival_radius: 0.3,
    };
    const out = serializeOverlay(parseOverlay(original));
    expect(out.node_arrival_radius).toBe(0.3);
    expect((out.nodes as { arrival_radius?: number }[])[1].arrival_radius).toBe(0.05);
    const links = out.links as { drive?: unknown }[];
    expect(links[0].drive).toEqual({ orientation: Math.PI, rotation_allowed: false, precise: true });
    // Nothing of the right type left: the link drives with the defaults.
    expect(links[1].drive).toBeUndefined();
  });
});

describe('equipment placement = instance reference (ADR-062)', () => {
  const unitId = '6f1c1e2a-0000-4000-8000-000000000001';

  it('reads a placement with only equipment_id and keeps the server-filled derived values', () => {
    const doc = parseOverlay({
      equipments: [
        {
          id: 'pl-1',
          equipment_id: unitId,
          pose: pose(3, 4),
          label: 'STK-02',
          equipment_type: 'Charger',
          type_name: '고속 충전기 C2',
          manufacturer_id: null,
          type_is_system: false,
        },
        // Neither a reference nor a kind means it points at nothing, so it is dropped.
        { id: 'pl-none', pose: pose(0, 0) },
      ],
    });
    expect(doc.equipments).toHaveLength(1);
    expect(doc.equipments[0]).toMatchObject({
      id: 'pl-1',
      equipment_id: unitId,
      label: 'STK-02',
      equipment_type: 'Charger',
      type_name: '고속 충전기 C2',
      manufacturer_id: null,
      type_is_system: false,
    });
  });

  it('the saved envelope strips derived values from reference placements and leaves legacy ones as is', () => {
    const out = serializeOverlay(
      parseOverlay({
        equipments: [
          {
            id: 'pl-1',
            equipment_id: unitId,
            pose: pose(3, 4),
            label: 'STK-02',
            equipment_type: 'Charger',
            properties: { a: 1 },
            type_name: 'x',
          },
          { id: 'legacy', equipment_type: 'charger', label: '옛 충전기', pose: pose(1, 1) },
        ],
      }),
    );
    const equipments = out.equipments as Record<string, unknown>[];
    expect(equipments[0]).toEqual({ id: 'pl-1', equipment_id: unitId, pose: pose(3, 4) });
    expect(equipments[1]).toMatchObject({ id: 'legacy', equipment_type: 'charger', label: '옛 충전기' });
  });

  it('a roundtrip keeps a placement key it does not read and still drops the retired protocol', () => {
    const out = serializeOverlay(
      parseOverlay({
        equipments: [
          {
            id: 'pl-1',
            equipment_id: unitId,
            pose: pose(3, 4),
            label: 'STK-02',
            from_generator: 'cell-2',
            mount: { height_mm: 1200 },
            direct_comm: { protocol_id: 'p-1' },
          },
          { id: 'legacy', equipment_type: 'charger', pose: pose(1, 1), from_generator: 'cell-3', direct_comm: { protocol_id: 'p-2' } },
        ],
      }),
    );
    const equipments = out.equipments as Record<string, unknown>[];
    expect(equipments[0]).toEqual({
      id: 'pl-1',
      equipment_id: unitId,
      pose: pose(3, 4),
      from_generator: 'cell-2',
      mount: { height_mm: 1200 },
    });
    expect(equipments[1].from_generator).toBe('cell-3');
    expect(equipments[1], 'the protocol belongs to the port (ADR-063)').not.toHaveProperty('direct_comm');
  });
});

describe('direct_comm (ADR-063: owned by the port)', () => {
  it('reads the port pause limit with the protocol reference', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      ports: [{ id: 'pl-A1', node_id: 'n1', equip_id: 'pl', equipment_port_id: 'A1', direct_comm: { protocol_id: 'p-1', pause_limit_s: 90 } }],
    });
    expect(doc.ports[0].direct_comm).toEqual({ protocol_id: 'p-1', pause_limit_s: 90 });
  });

  it('reads the port protocol reference but does not save it (the instance owns it)', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      ports: [
        {
          id: 'pl-A1',
          node_id: 'n1',
          equip_id: 'pl',
          equipment_port_id: 'A1',
          direct_comm: {
            protocol_id: 'p-1',
            timeout_overrides: { '2': 240 },
            protocol_name: 'Probe standard transfer RF',
            protocol_medium: 'RF',
            protocol_version: 1,
            protocol_stage_count: 11,
            protocol_is_system: true,
          },
        },
      ],
    });
    expect(doc.ports[0].direct_comm).toEqual({
      protocol_id: 'p-1',
      timeout_overrides: { '2': 240 },
      protocol_name: 'Probe standard transfer RF',
      protocol_medium: 'RF',
      protocol_version: 1,
      protocol_stage_count: 11,
      protocol_is_system: true,
    });
    const out = serializeOverlay(doc) as { ports: Array<Record<string, unknown>> };
    expect('direct_comm' in out.ports[0], 'edited in equipment master data').toBe(false);
  });

  it('reads who runs the handshake, and ignores a value it does not know', () => {
    const port = (executor: unknown) =>
      parseOverlay({
        nodes: [{ id: 'n1', position: pose(0, 0) }],
        ports: [{ id: 'p', node_id: 'n1', direct_comm: { protocol_id: 'p-1', executor } }],
      }).ports[0].direct_comm;
    expect(port('fleet')?.executor).toBe('fleet');
    expect(port('door')?.executor).toBeUndefined();
  });

  it('drops a protocol left on an equipment placement by the old model', () => {
    const doc = parseOverlay({
      equipments: [
        { id: 'e1', equipment_type: 'Door', pose: pose(0, 0), direct_comm: { protocol_id: 'p-1' } },
      ],
    });
    const out = serializeOverlay(doc) as { equipments: Array<Record<string, unknown>> };
    expect('direct_comm' in out.equipments[0]).toBe(false);
  });

  it('a port without a protocol is physical-only and gets no key in the saved envelope', () => {
    const doc = parseOverlay({ nodes: [{ id: 'n1', position: pose(0, 0) }], ports: [{ id: 'free', node_id: 'n1' }] });
    expect(doc.ports[0].direct_comm).toBeUndefined();
    const out = serializeOverlay(doc) as { ports: Array<Record<string, unknown>> };
    expect('direct_comm' in out.ports[0]).toBe(false);
  });
});
