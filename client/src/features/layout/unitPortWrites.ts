import { type EquipmentPort, type PortOffset } from '../../components/master/equipmentPortList';
import { isUnitPort, type OverlayDocument } from './overlayTypes';

/** 편집기가 개체에 쓸 포트 값 한 줄 — 디자인 4차 M2(오프셋 · 통신 ID). */
export interface UnitPortChange {
  unitId: string;
  key: string;
  offset: PortOffset | null;
  comm_id: string | null;
}

function sameOffset(a: PortOffset | null | undefined, b: PortOffset | null | undefined): boolean {
  if (!a || !b) return !a && !b;
  return a.x === b.x && a.y === b.y && a.z === b.z;
}

/**
 * 저장 기준선과 지금 문서를 견주어 **개체에 쓸** 포트 값을 고른다(Master #201 「편집기 저장 때
 * 함께」). 참조 포트의 오프셋 · 통신 ID 는 개체의 값이라 오버레이 저장이 벗긴다 — 여기서 골라
 * 개체에 먼저 쓰지 않으면 조용히 사라진다. 새로 놓인 포트(기준선에 없다)는 개체 값을 그대로
 * 읽어 왔으므로 쓸 것이 없다.
 */
export function unitPortChanges(base: OverlayDocument, next: OverlayDocument): UnitPortChange[] {
  const before = new Map(base.ports.map((port) => [port.id, port]));
  return next.ports.flatMap((port) => {
    if (!isUnitPort(port) || !port.equipment_port_id) return [];
    const was = before.get(port.id);
    if (!was) return [];
    if (sameOffset(was.offset, port.offset) && (was.comm_id ?? null) === (port.comm_id ?? null)) return [];
    const unitId = next.equipments.find((e) => e.id === port.equip_id)?.equipment_id;
    if (!unitId) return [];
    return [{ unitId, key: port.equipment_port_id, offset: port.offset ?? null, comm_id: port.comm_id ?? null }];
  });
}

/** 개체 포트 목록에 고친 값을 얹는다 — 키가 같은 포트의 오프셋 · 통신 ID 만 바뀐다. */
export function applyUnitPortChanges(ports: EquipmentPort[], changes: UnitPortChange[]): EquipmentPort[] {
  return ports.map((port) => {
    const change = changes.find((c) => c.key === port.id);
    return change ? { ...port, offset: change.offset, comm_id: change.comm_id } : port;
  });
}
