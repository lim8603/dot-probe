import type { FleetT } from './heldText';
import type { OrderLive } from './fleetTypes';

/** Why the fleet refused the upstream's withdrawal of an order; a reason newer than this console as its code. */
export function cancelRefusedWhy(t: FleetT, reason: string): string {
  return t(`orderList.cancelRefusedWhy.${reason}`, { defaultValue: reason });
}

/**
 * Whether two frames draw one order's row alike. Frames replace every order several times a
 * second, so a field the row shows and this leaves out would stay on screen as it first was.
 */
export function drawsAlike(a: OrderLive, b: OrderLive): boolean {
  return (
    a.order_id === b.order_id &&
    a.external_id === b.external_id &&
    a.origin === b.origin &&
    a.destination === b.destination &&
    a.destination_changed_from === b.destination_changed_from &&
    a.cancel_refusal?.at_ms === b.cancel_refusal?.at_ms &&
    a.cancel_refusal?.reason === b.cancel_refusal?.reason &&
    a.payload_type === b.payload_type &&
    a.priority === b.priority &&
    a.priority_by === b.priority_by
  );
}
