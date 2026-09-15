import { type EquipmentPort, type PortOffset } from '../../components/master/equipmentPortList';
import { isUnitPort, type OverlayDocument } from './overlayTypes';

/** 편집기가 개체에 쓸 포트 값 한 줄 — 디자인 4차 M2(오프셋 · 통신 ID). */
export interface UnitPortChange {
  unitId: string;
  key: string;
  offset: PortOffset | null;
  comm_id: string | null;
}

/** 값 없음(`undefined` · `null`)은 같은 뜻이다 — 서버도 둘을 「재본 적 없음」으로 읽는다. */
function sameOffset(a: PortOffset | null | undefined, b: PortOffset | null | undefined): boolean {
  if (!a || !b) return !a && !b;
  return a.x === b.x && a.y === b.y && a.z === b.z;
}

function sameComm(a: string | null | undefined, b: string | null | undefined): boolean {
  return (a ?? null) === (b ?? null);
}

/**
 * 개체에 쓸 **후보** 포트 값을 고른다(Master #201 「편집기 저장 때 함께」). 참조 포트의 오프셋 ·
 * 통신 ID 는 개체의 값이라 오버레이 저장이 벗긴다 — 여기서 골라 개체에 먼저 쓰지 않으면 조용히
 * 사라진다.
 *
 * 저장 기준선과 다른 포트, 그리고 **기준선에 없는 포트**(방금 놓았다)가 후보다. 놓을 때 개체의
 * 값을 그대로 복사해 오므로 고치지 않았다면 개체와 같다 — 실제로 쓸지는 개체의 지금 값과 견주는
 * `applyUnitPortChanges` 가 가린다.
 */
export function unitPortChanges(base: OverlayDocument, next: OverlayDocument): UnitPortChange[] {
  const before = new Map(base.ports.map((port) => [port.id, port]));
  return next.ports.flatMap((port) => {
    if (!isUnitPort(port) || !port.equipment_port_id) return [];
    const was = before.get(port.id);
    if (was && sameOffset(was.offset, port.offset) && sameComm(was.comm_id, port.comm_id)) return [];
    const unitId = next.equipments.find((e) => e.id === port.equip_id)?.equipment_id;
    if (!unitId) return [];
    return [{ unitId, key: port.equipment_port_id, offset: port.offset ?? null, comm_id: port.comm_id ?? null }];
  });
}

/**
 * 개체 포트 목록에 후보 값을 얹는다 — 키가 같은 포트의 오프셋 · 통신 ID 만 바뀐다. 개체의 지금
 * 값과 모두 같으면 `null`(쓸 것이 없다).
 */
export function applyUnitPortChanges(ports: EquipmentPort[], changes: UnitPortChange[]): EquipmentPort[] | null {
  let changed = false;
  const next = ports.map((port) => {
    const change = changes.find((c) => c.key === port.id);
    if (!change || (sameOffset(port.offset, change.offset) && sameComm(port.comm_id, change.comm_id))) return port;
    changed = true;
    return { ...port, offset: change.offset, comm_id: change.comm_id };
  });
  return changed ? next : null;
}
