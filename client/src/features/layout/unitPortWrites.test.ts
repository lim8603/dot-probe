import { describe, expect, it } from 'vitest';

import { EMPTY_OVERLAY, type OverlayDocument, type OverlayPort } from './overlayTypes';
import { applyUnitPortChanges, unitPortChanges } from './unitPortWrites';

const unitPort = (patch: Partial<OverlayPort>): OverlayPort => ({
  id: 'op-1',
  equip_id: 'pl-1',
  equipment_port_id: 'A1',
  ...patch,
});

const doc = (ports: OverlayPort[]): OverlayDocument => ({
  ...EMPTY_OVERLAY,
  equipments: [{ id: 'pl-1', equipment_id: 'unit-1', pose: { x: 0, y: 0, theta: 0 } } as OverlayDocument['equipments'][number]],
  ports,
});

describe('unitPortChanges', () => {
  // Master #201 「편집기 저장 때 함께」 — 편집기에서 고친 개체 값만 골라 개체에 쓴다.
  it('picks a unit port whose offset or comm id changed since the baseline', () => {
    const base = doc([unitPort({ offset: { x: 0, y: 0, z: 0 } })]);
    const next = doc([unitPort({ offset: { x: 120, y: 0, z: 900 }, comm_id: 'STK-A1' })]);
    expect(unitPortChanges(base, next)).toEqual([
      { unitId: 'unit-1', key: 'A1', offset: { x: 120, y: 0, z: 900 }, comm_id: 'STK-A1' },
    ]);
  });

  it('writes nothing when the values match, or for a port that was only just placed', () => {
    const same = doc([unitPort({ offset: { x: 1, y: 2, z: 3 } })]);
    expect(unitPortChanges(same, doc([unitPort({ offset: { x: 1, y: 2, z: 3 } })]))).toEqual([]);
    expect(unitPortChanges(doc([]), doc([unitPort({ comm_id: 'X' })]))).toEqual([]);
  });

  it('leaves a physical-only port to the overlay', () => {
    const physical: OverlayPort = { id: 'op-2', label: '옛 포트' };
    expect(unitPortChanges(doc([physical]), doc([{ ...physical, comm_id: 'X' }]))).toEqual([]);
  });
});

describe('applyUnitPortChanges', () => {
  it('changes only the offset and comm id of the matching key', () => {
    const ports = [
      { id: 'A1', label: '입고', enabled: true },
      { id: 'A2', enabled: false },
    ];
    const out = applyUnitPortChanges(ports, [{ unitId: 'unit-1', key: 'A2', offset: { x: 5, y: 0, z: 0 }, comm_id: null }]);
    expect(out[0]).toBe(ports[0]);
    expect(out[1]).toEqual({ id: 'A2', enabled: false, offset: { x: 5, y: 0, z: 0 }, comm_id: null });
  });
});
