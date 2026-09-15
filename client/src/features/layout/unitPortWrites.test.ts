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
  // Master #201 「편집기 저장 때 함께」 — 편집기에서 고친 개체 값을 골라 개체에 쓴다.
  it('picks a unit port whose offset or comm id changed since the baseline', () => {
    const base = doc([unitPort({ offset: { x: 0, y: 0, z: 0 } })]);
    const next = doc([unitPort({ offset: { x: 120, y: 0, z: 900 }, comm_id: 'STK-A1' })]);
    expect(unitPortChanges(base, next)).toEqual([
      { unitId: 'unit-1', key: 'A1', offset: { x: 120, y: 0, z: 900 }, comm_id: 'STK-A1' },
    ]);
  });

  it('skips a port whose values match the baseline, treating absent and null alike', () => {
    const base = doc([unitPort({ offset: { x: 1, y: 2, z: 3 } })]);
    expect(unitPortChanges(base, doc([unitPort({ offset: { x: 1, y: 2, z: 3 }, comm_id: undefined })]))).toEqual([]);
  });

  // 놓자마자 고친 값이 사라지면 안 된다 — 방금 놓은 포트도 후보다(쓸지는 개체와 견주어 가린다).
  it('offers a port that was only just placed', () => {
    expect(unitPortChanges(doc([]), doc([unitPort({ comm_id: 'X' })]))).toEqual([
      { unitId: 'unit-1', key: 'A1', offset: null, comm_id: 'X' },
    ]);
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
    expect(out?.[0]).toBe(ports[0]);
    expect(out?.[1]).toEqual({ id: 'A2', enabled: false, offset: { x: 5, y: 0, z: 0 }, comm_id: null });
  });

  // 방금 놓은 포트는 개체 값을 복사해 왔다 — 고치지 않았으면 쓸 것이 없다.
  it('returns null when every candidate already matches the unit', () => {
    const ports = [{ id: 'A1', offset: { x: 1, y: 2, z: 3 }, comm_id: 'X' }];
    expect(
      applyUnitPortChanges(ports, [{ unitId: 'unit-1', key: 'A1', offset: { x: 1, y: 2, z: 3 }, comm_id: 'X' }]),
    ).toBeNull();
  });
});
