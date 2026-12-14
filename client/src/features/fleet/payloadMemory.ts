import type { components } from '../../api/generatedFleet';
import type { AlarmLive, Robot } from './fleetTypes';
import { FleetRequestError, fleetRequest as send } from './fleetRest';

/**
 * The payload the fleet remembers aboard a robot between orders (ADR-035), and a
 * person's settlement of it. A robot so remembered takes only work pinned to it and does not leave
 * for a charger; the memory is the fleet's, the load sensor the robot's.
 */

/** Alarm the fleet raises while a robot's load sensor disagrees with its memory. */
export const PAYLOAD_MISMATCH_CODE = 'robot_payload_mismatch';

/** `unexpected` = a payload the fleet does not know of · `missing` = none where it remembers one. */
export type PayloadMismatch = 'unexpected' | 'missing';

export interface RobotPayload {
  /** What the fleet remembers aboard. */
  aboard: boolean;
  /** The robot's load sensor; `null` = it has none, so the fleet runs on its memory alone. */
  sensor: boolean | null;
  /** The fleet's standing mismatch on this robot, or `null`. */
  mismatch: PayloadMismatch | null;
}

/**
 * A robot's payload as the fleet sees it, or `null` on a rewind frame recorded before the fleet sent
 * its memory.
 *
 * The mismatch is read from the fleet's alarm, not from comparing memory and sensor here: the fleet
 * judges only a robot with no work under way, where the sensor of a working robot reads ahead of the
 * step it is on.
 */
export function robotPayload(
  robot: Pick<Robot, 'robotId' | 'payloadAboard' | 'load'>,
  alarms: readonly AlarmLive[],
): RobotPayload | null {
  if (robot.payloadAboard === undefined) return null;
  const alarm = alarms.find((a) => a.source === robot.robotId && a.code === PAYLOAD_MISMATCH_CODE);
  let mismatch: PayloadMismatch | null = null;
  if (alarm) {
    const variant = alarm.params?.variant;
    mismatch =
      variant === 'unexpected' || variant === 'missing'
        ? variant
        : robot.payloadAboard
          ? 'missing'
          : 'unexpected';
  }
  return { aboard: robot.payloadAboard, sensor: robot.load ?? null, mismatch };
}

/** The mark a robot carries on the map and in lists: a mismatch outranks a remembered payload. */
export function payloadMark(payload: RobotPayload | null): 'laden' | 'mismatch' | null {
  if (!payload) return null;
  if (payload.mismatch) return 'mismatch';
  return payload.aboard ? 'laden' : null;
}

/**
 * How a person's settlement ended. A refusal names the robot's work that says where its payload is,
 * so the person settles it there: `held` = a held mission, settled on the hold · `under_way` = work
 * under way · `refused` = a reason this console does not know.
 */
export type PayloadSettleResult = 'settled' | 'held' | 'under_way' | 'refused';

type PayloadSettleRefused = components['schemas']['PayloadSettleRefused'];

/**
 * Which work a 409 body names. A body that is not the fleet's JSON (a proxy's page, an empty body)
 * names none: the write was still refused, so it reads as a refusal rather than a failure.
 */
function refusalOf(body: string): PayloadSettleResult {
  let code: unknown;
  try {
    code = (JSON.parse(body) as PayloadSettleRefused).reason_code;
  } catch {
    return 'refused';
  }
  return code === 'held' || code === 'under_way' ? code : 'refused';
}

/**
 * A person says whether a payload is aboard `robotId`; recorded with who did it.
 *
 * @returns `settled`, or the refusal the fleet answered when the robot's own work says where its
 *   payload is.
 * @throws `Error` with the server's reason for anything else (404 = the fleet holds no such robot).
 */
export async function settleRobotPayload(
  robotId: string,
  aboard: boolean,
  token: string,
): Promise<PayloadSettleResult> {
  try {
    await send(`/robots/${encodeURIComponent(robotId)}/payload`, token, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ aboard }),
    });
    return 'settled';
  } catch (err) {
    if (err instanceof FleetRequestError && err.status === 409) return refusalOf(err.message);
    throw err;
  }
}
