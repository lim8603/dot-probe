import { heldCause, type FleetT } from './heldText';
import type { OrderLive } from './fleetTypes';

/** Why the fleet refused the upstream's withdrawal of an order; a reason newer than this console as its code. */
export function cancelRefusedWhy(t: FleetT, reason: string): string {
  return t(`orderList.cancelRefusedWhy.${reason}`, { defaultValue: reason });
}

/** The robots a cancelled order waits for, by name; one the roster does not know as the start of its id. */
export function cancelWaitsRobots(
  waits: NonNullable<OrderLive['cancel_waits_for']>,
  robotName: (robotId: string) => string | null,
): string {
  return waits.robot_ids.map((id) => robotName(id) ?? id.slice(0, 8)).join(', ');
}

/**
 * Why a cancelled order is still listed: what it was cancelled for and whose answer it waits for.
 * Just after a restart the fleet knows of the cancel before it knows the robot, and names none.
 */
export function cancelWaitsWhy(
  t: FleetT,
  waits: NonNullable<OrderLive['cancel_waits_for']>,
  robotName: (robotId: string) => string | null,
): string {
  const robots = cancelWaitsRobots(waits, robotName);
  return `${heldCause(t, waits.cause)} · ${robots ? t('orderList.cancelWaits', { robots }) : t('orderList.cancelWaitsUnnamed')}`;
}

/**
 * That the fleet gave the order's work out again: how often by now, and at which robot and why it
 * broke off last.
 */
export function givenAgainLine(
  t: FleetT,
  given: NonNullable<OrderLive['given_again']>,
  robotName: (robotId: string) => string | null,
): string {
  return t('orderList.givenAgain', {
    times: given.times,
    robot: robotName(given.robot_id) ?? given.robot_id.slice(0, 8),
    reason: heldCause(t, given.reason),
  });
}

/**
 * Whether two frames draw one order's row alike. Frames replace every order several times a
 * second, so a field the row shows and this leaves out would stay on screen as it first was. What
 * a cancel waits for and that the work was given out again are not here: the row takes them in
 * words, which change with a robot's name too.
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
    a.payload_identity?.state === b.payload_identity?.state &&
    a.payload_identity?.expected === b.payload_identity?.expected &&
    a.payload_identity?.scanned === b.payload_identity?.scanned &&
    a.priority === b.priority &&
    a.priority_by === b.priority_by
  );
}
