import { type EquipmentPort, type ContactOffset } from '../../components/master/equipmentPortList';
import { isUnitPort, type OverlayDocument } from './overlayTypes';

/** One port value the editor writes back to an equipment instance (contact offset and comm id). */
export interface UnitPortChange {
  unitId: string;
  key: string;
  contact_offset: ContactOffset | null;
  comm_id: string | null;
}

/** No value (`undefined` or `null`) means the same thing; the server reads both as never measured. */
function sameOffset(a: ContactOffset | null | undefined, b: ContactOffset | null | undefined): boolean {
  if (!a || !b) return !a && !b;
  return a.x === b.x && a.y === b.y && a.z === b.z;
}

function sameComm(a: string | null | undefined, b: string | null | undefined): boolean {
  return (a ?? null) === (b ?? null);
}

/**
 * Picks candidate port values to write to equipment instances when the editor saves. A reference
 * port's contact offset and comm id belong to the instance, so the overlay save strips them; unless they
 * are written to the instance first, edits made here are silently lost.
 *
 * Candidates are ports that differ from the save baseline plus ports missing from it (just
 * placed). A placed port copies the instance's values, so it matches the instance unless edited;
 * `applyUnitPortChanges` decides what to actually write by comparing with the instance's current
 * values.
 */
export function unitPortChanges(base: OverlayDocument, next: OverlayDocument): UnitPortChange[] {
  const before = new Map(base.ports.map((port) => [port.id, port]));
  return next.ports.flatMap((port) => {
    if (!isUnitPort(port) || !port.equipment_port_id) return [];
    const was = before.get(port.id);
    if (was && sameOffset(was.contact_offset, port.contact_offset) && sameComm(was.comm_id, port.comm_id)) return [];
    const unitId = next.equipments.find((e) => e.id === port.equip_id)?.equipment_id;
    if (!unitId) return [];
    return [{ unitId, key: port.equipment_port_id, contact_offset: port.contact_offset ?? null, comm_id: port.comm_id ?? null }];
  });
}

/**
 * Applies candidate values to an instance's port list; only contact offset and comm id of ports with a
 * matching key change. Returns `null` when everything already matches (nothing to write).
 */
export function applyUnitPortChanges(ports: EquipmentPort[], changes: UnitPortChange[]): EquipmentPort[] | null {
  let changed = false;
  const next = ports.map((port) => {
    const change = changes.find((c) => c.key === port.id);
    if (!change || (sameOffset(port.contact_offset, change.contact_offset) && sameComm(port.comm_id, change.comm_id))) return port;
    changed = true;
    return { ...port, contact_offset: change.contact_offset, comm_id: change.comm_id };
  });
  return changed ? next : null;
}
