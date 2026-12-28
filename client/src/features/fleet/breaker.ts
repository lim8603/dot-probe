import { FleetRequestError, fleetRequest } from './fleetRest';
import type { AlarmLive } from './fleetTypes';

/**
 * What the fleet holds a robot for until a person has seen to it: `breaker`, it failed its work too
 * many times in a row; `position`, the position it reports failed to add up again and again;
 * `uncommanded`, it moved on automatic with no order.
 */
export const RELEASE_REASONS = ['breaker', 'position', 'uncommanded'] as const;
export type ReleaseReason = (typeof RELEASE_REASONS)[number];

/**
 * Which standing alarm says so of each reason. The last two share their codes with alarms no release
 * lets go: a position in doubt that clears by itself once it holds, and work reported that differs
 * from the fleet's, which has no `moved_m`.
 */
const HELD_BY: Readonly<Record<ReleaseReason, (alarm: AlarmLive) => boolean>> = {
  breaker: (a) => a.code === 'robot_circuit_breaker_tripped',
  position: (a) => a.code === 'robot_position_implausible' && a.grade === 'Danger',
  uncommanded: (a) => a.code === 'robot_task_mismatch' && Boolean(a.params?.moved_m),
};

/** What holds the robot that a release lets go, as the fleet's standing alarms say. One release lets go of all. */
export function releaseReasons(alarms: readonly AlarmLive[], robotId: string): ReleaseReason[] {
  const own = alarms.filter((a) => a.source === robotId);
  return RELEASE_REASONS.filter((reason) => own.some(HELD_BY[reason]));
}

/**
 * `released` = released and recorded · `unrecorded` = released, but the fleet did not record who did
 * it · `nothingHeld` = nothing a release lets go held the robot any more.
 */
export type BreakerReleaseResult = 'released' | 'unrecorded' | 'nothingHeld';

/**
 * A person who has seen to the robot lets it go from every {@link ReleaseReason} that holds it; the
 * fleet offers it work again.
 *
 * @throws `Error` with the server's reason for anything else (404 = the fleet holds no such robot).
 */
export async function releaseBreaker(robotId: string, token: string): Promise<BreakerReleaseResult> {
  try {
    const response = await fleetRequest(`/robots/${encodeURIComponent(robotId)}/breaker/release`, token, {
      method: 'POST',
    });
    return response.status === 202 ? 'unrecorded' : 'released';
  } catch (error) {
    if (error instanceof FleetRequestError && error.status === 409) return 'nothingHeld';
    throw error;
  }
}
