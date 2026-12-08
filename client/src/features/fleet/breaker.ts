import { FleetRequestError, fleetRequest } from './fleetRest';
import type { AlarmLive } from './fleetTypes';

/** Alarm the fleet raises while it gives a robot no work for failing too many times in a row. */
export const BREAKER_TRIPPED_CODE = 'robot_circuit_breaker_tripped';

/** Whether the robot's breaker is tripped, as the fleet's standing alarm says. */
export function breakerTripped(alarms: readonly AlarmLive[], robotId: string): boolean {
  return alarms.some((a) => a.source === robotId && a.code === BREAKER_TRIPPED_CODE);
}

/**
 * `released` = released and recorded · `unrecorded` = released, but the fleet did not record who did
 * it · `notTripped` = the breaker was not tripped any more.
 */
export type BreakerReleaseResult = 'released' | 'unrecorded' | 'notTripped';

/**
 * A person who has seen to why the robot kept failing releases its breaker; the fleet offers it work
 * again.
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
    if (error instanceof FleetRequestError && error.status === 409) return 'notTripped';
    throw error;
  }
}
