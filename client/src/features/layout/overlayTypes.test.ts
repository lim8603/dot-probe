import { describe, expect, it } from 'vitest';
import { parseOverlay, portEnabled, serializeOverlay } from './overlayTypes';

const pose = (x: number, y: number, theta = 0) => ({ x, y, theta });

describe('parseOverlay', () => {
  it('컬렉션 5종을 파싱하고 모르는 키는 preserved 로 보존한다', () => {
    const doc = parseOverlay({
      zones: [{ id: 'z1', name: '픽존', taxonomy: 'work', polygon: [[0, 0], [1, 0], [1, 1]] }],
      nodes: [{ id: 'n1', label: '픽업', position: pose(1, 2), constraints: ['no-stop'] }],
      links: [{ id: 'l1', from: 'n1', to: 'n1', direction: 'Forward' }],
      ports: [{ id: 'p1', node_id: 'n1', level: 2, pose: pose(3, 4, 1.5) }],
      equipments: [{ id: 'e1', equipment_type: 'Charger', pose: pose(5, 6) }],
      annotations: { future: 'kind' },
    });
    expect(doc.zones).toHaveLength(1);
    expect(doc.nodes[0]).toEqual({ id: 'n1', label: '픽업', position: pose(1, 2), constraints: ['no-stop'] });
    expect(doc.links).toHaveLength(1);
    expect(doc.ports[0].node_id).toBe('n1');
    expect(doc.ports[0].level).toBe(2);
    expect(doc.ports[0].pose?.theta).toBe(1.5);
    expect(doc.equipments[0].equipment_type).toBe('Charger');
    expect(doc.preserved).toEqual({ annotations: { future: 'kind' } });
  });

  it('포트 방향을 파싱하고, 없거나 모르는 값은 방향 없음(=양방향)으로 둔다', () => {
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

  it('포트 소유(equip_id)는 문자열일 때만 싣는다 — 없으면 물리만 있는 포트', () => {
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

  it('포트 통신 ID(comm_id)는 비어 있지 않은 문자열일 때만 싣고 저장 봉투에 그대로 남는다', () => {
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

  it('끊어진 링크(없는 노드 참조)는 버린다 — 그릴 수 없는 데이터', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      links: [
        { id: 'ok', from: 'n1', to: 'n1', direction: 'Bidirectional' },
        { id: 'dangling', from: 'n1', to: 'ghost', direction: 'Forward' },
      ],
    });
    expect(doc.links.map((l) => l.id)).toEqual(['ok']);
  });

  it('형태가 어긋난 항목은 조용히 버린다 (theta 누락은 0 보정)', () => {
    const doc = parseOverlay({
      nodes: [
        { id: 'good', position: { x: 1, y: 2 } },
        { id: 'bad', position: { x: 'left', y: 2 } },
        { position: pose(0, 0) },
      ],
      // 접점 없는 포트는 정상(트레이 · ADR-066 Amendment 2); id 없는 항목은 버린다.
      ports: [{ id: 'p1' }, { node_id: 'good' }],
      equipments: [{ id: 'e1', pose: pose(0, 0) }],
    });
    expect(doc.nodes).toHaveLength(1);
    expect(doc.nodes[0].position.theta).toBe(0);
    expect(doc.ports).toHaveLength(1);
    expect(doc.ports[0].node_id).toBeUndefined();
    expect(doc.equipments).toHaveLength(0);
  });

  it('개체 포트 참조는 개체의 값을 읽되 저장 봉투에는 참조 · 접점 · 「사용」만 남긴다 (ADR-066 A2 · A3 · A4)', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0), enabled: false }],
      links: [{ id: 'l1', from: 'n1', to: 'n1', direction: 'Forward', enabled: 'no' }],
      ports: [
        { id: 'pl-A1', equip_id: 'pl', equipment_port_id: 'A1', label: '좌측', level: 0, comm_id: 'STK-A', direction: 'In', offset: { x: 250, y: 0, z: 1200 }, equipment_enabled: false, enabled: true, node_id: 'n1' },
        { id: 'free', node_id: 'n1', label: '물리', direction: 'Out', enabled: false },
      ],
    });
    expect(doc.nodes[0].enabled).toBe(false);
    expect(doc.links[0].enabled, 'bool 이 아니면 켜짐(없음)').toBeUndefined();
    const unit = doc.ports.find((p) => p.id === 'pl-A1');
    expect(unit).toMatchObject({
      equipment_port_id: 'A1', label: '좌측', comm_id: 'STK-A', direction: 'In',
      offset: { x: 250, y: 0, z: 1200 }, equipment_enabled: false, enabled: true,
    });
    const out = serializeOverlay(doc) as { ports: Record<string, unknown>[] };
    const saved = out.ports.find((p) => p.id === 'pl-A1');
    expect(saved, '배치가 쓰는 것은 접점 노드와 「사용」 둘뿐이다 (A4 결정 22)').toEqual({
      id: 'pl-A1', equip_id: 'pl', equipment_port_id: 'A1', node_id: 'n1', enabled: true,
    });
    expect(
      out.ports.find((p) => p.id === 'free'),
      '물리 전용 포트는 제 방향을 든다 — 채워 줄 개체가 없다',
    ).toMatchObject({ label: '물리', direction: 'Out', enabled: false });
  });

  it('포트의 「사용」 실효값 = 배치 ?? 개체 ?? 켜짐 (ADR-066 Amendment 3 결정 16)', () => {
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
    expect(of('a'), '개체가 껐다').toBe(false);
    expect(of('b'), '배치가 켰다').toBe(true);
    expect(of('c'), '배치가 껐다').toBe(false);
    expect(of('d'), '아무 값도 없으면 켜짐').toBe(true);
  });

  it('#132 이전 앵커(좌표만 있고 접점 노드 없음)는 포트가 되지 않는다', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }],
      anchors: [{ id: 'a1', pose: pose(3, 4, 1.5) }],
    });
    expect(doc.ports).toHaveLength(0);
    expect(doc.preserved.anchors, '지우지 않고 봉투에 남겨 둔다').toBeDefined();
  });

  it('포트 여럿이 한 노드를 가리키는 것은 정상이다 — 다단 적재 랙', () => {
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

  it('speed_limit·cost 는 숫자일 때만 싣는다', () => {
    const doc = parseOverlay({
      nodes: [{ id: 'n1', position: pose(0, 0) }, { id: 'n2', position: pose(1, 1) }],
      links: [{ id: 'l1', from: 'n1', to: 'n2', direction: 'Forward', speed_limit: '3', cost: 4 }],
    });
    expect(doc.links[0]).not.toHaveProperty('speed_limit');
    expect(doc.links[0].cost).toBe(4);
  });
});

describe('serializeOverlay', () => {
  it('roundtrip 이 preserved 키를 되돌려준다', () => {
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
});

describe('설비 배치 = 개체 참조 (ADR-062 ③→②)', () => {
  const unitId = '6f1c1e2a-0000-4000-8000-000000000001';

  it('equipment_id 만 있는 배치를 읽고, 서버가 채운 파생값을 든다', () => {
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
        // 참조도 종류도 없으면 아무것도 가리키지 않는다 — 버린다.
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

  it('저장 봉투는 참조 배치의 파생값을 벗기고, 옛 오버레이는 그대로 둔다', () => {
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
});

describe('direct_comm (ADR-063 Amendment 1 — 주인은 포트다)', () => {
  it('포트의 규약 참조를 읽고, 저장 봉투에는 싣지 않는다 (개체가 소유한다)', () => {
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
            protocol_name: '프로브 표준 이재 RF',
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
      protocol_name: '프로브 표준 이재 RF',
      protocol_medium: 'RF',
      protocol_version: 1,
      protocol_stage_count: 11,
      protocol_is_system: true,
    });
    const out = serializeOverlay(doc) as { ports: Array<Record<string, unknown>> };
    expect('direct_comm' in out.ports[0], '고치는 곳은 설비 기준정보다').toBe(false);
  });

  it('은퇴한 설비 배치의 규약은 저장 봉투에서 걷는다', () => {
    const doc = parseOverlay({
      equipments: [
        { id: 'e1', equipment_type: 'Door', pose: pose(0, 0), direct_comm: { protocol_id: 'p-1' } },
      ],
    });
    const out = serializeOverlay(doc) as { equipments: Array<Record<string, unknown>> };
    expect('direct_comm' in out.equipments[0]).toBe(false);
  });

  it('규약 없는 포트는 물리만 — 저장 봉투에 키를 만들지 않는다', () => {
    const doc = parseOverlay({ nodes: [{ id: 'n1', position: pose(0, 0) }], ports: [{ id: 'free', node_id: 'n1' }] });
    expect(doc.ports[0].direct_comm).toBeUndefined();
    const out = serializeOverlay(doc) as { ports: Array<Record<string, unknown>> };
    expect('direct_comm' in out.ports[0]).toBe(false);
  });
});
