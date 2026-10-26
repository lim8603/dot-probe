import type { OverlayEquipment } from '../layout/overlayTypes';
import type { AlarmLive, ZoneLive } from './fleetTypes';
import { FleetRequestError, fleetRequest as send } from './fleetRest';

/**
 * Doors on the route network (ADR-102): who holds a door's traffic zone, a door a robot left open,
 * and a person saying they saw it closed. The fleet draws a door's zone itself, so its outline rides
 * on the live frame rather than the overlay.
 */

/** Alarm the fleet raises against a door a robot drove through and could not get closed. */
export const DOOR_LEFT_OPEN_CODE = 'door_left_open';

/** Whether a placement is a door: its type's kind, as the overlay reads it back. */
export function isDoor(equipment: Pick<OverlayEquipment, 'equipment_type'>): boolean {
  return equipment.equipment_type.toLowerCase() === 'door';
}

/** The fleet's traffic zone of a door placement. */
export function doorZoneId(doorId: string): string {
  return `door:${doorId}`;
}

/** The placement a door zone belongs to, or `null` for any other zone. */
export function doorOfZone(zoneId: string): string | null {
  return zoneId.startsWith('door:') ? zoneId.slice('door:'.length) : null;
}

/** The left-open alarm standing against a door, or `null`. */
export function doorLeftOpen(alarms: readonly AlarmLive[], doorId: string): AlarmLive | null {
  return alarms.find((a) => a.code === DOOR_LEFT_OPEN_CODE && a.source === doorId) ?? null;
}

/** Who holds a door's zone: the robot in it and the robots granted it that have not come in. */
export interface DoorHolders {
  occupants: string[];
  reserved: string[];
}

/** Who holds `doorId`'s zone in a frame's zones; empty when the frame does not list it. */
export function doorHolders(zones: readonly ZoneLive[], doorId: string): DoorHolders {
  const zone = zones.find((z) => z.zone_id === doorZoneId(doorId));
  return { occupants: zone?.occupants ?? [], reserved: zone?.reserved ?? [] };
}

/**
 * A person says they saw `doorId` closed on site; the fleet clears its left-open alarm and records
 * who said so.
 *
 * @returns `confirmed`, or `notOpen` when no left-open alarm stood any more (a robot closed it, or
 *   someone confirmed it first).
 * @throws `Error` with the server's reason for anything else.
 */
export async function confirmDoorClosed(doorId: string, token: string): Promise<'confirmed' | 'notOpen'> {
  try {
    await send(`/doors/${encodeURIComponent(doorId)}/closed`, token, { method: 'POST' });
    return 'confirmed';
  } catch (err) {
    if (err instanceof FleetRequestError && err.status === 409) return 'notOpen';
    throw err;
  }
}
