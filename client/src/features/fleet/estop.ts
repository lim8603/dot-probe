import type { components } from '../../api/generatedFleet';
import { fleetRequest } from './fleetRest';

type Schemas = components['schemas'];

/**
 * The fleet's emergency stops as the frame carries them. Letting go of a stop and driving on are two
 * acts: after `released` nobody moves until a person resumes all. See ADR-088.
 */
export type EstopLive = Schemas['EstopLive'];
export type EstopStop = Schemas['EstopStop'];
export type StandReason = Schemas['StandReason'];

/**
 * What becomes of a robot that still stands: a person has to go to it, it drives on by itself, or
 * nothing can be said until it is heard again.
 */
export const STANDING_GROUPS = ['go', 'itself', 'offline'] as const;
export type StandingGroup = (typeof STANDING_GROUPS)[number];

export const GROUP_OF_REASON: Readonly<Record<StandReason, StandingGroup>> = {
  not_automatic: 'go',
  paused_at_robot: 'go',
  estop_input: 'go',
  hw_protective: 'go',
  fault: 'go',
  release_refused: 'go',
  field_occupied: 'itself',
  traffic: 'itself',
  start_warning: 'itself',
  offline: 'offline',
};

export interface StandingRobot {
  robotId: string;
  /** `null` for a reason this console does not know. */
  reason: StandReason | null;
}

/**
 * The standing robots by group, in the order the fleet lists them. A reason this console does not
 * know goes with the robots to be visited: waiting for a robot that never moves is the worse mistake.
 */
export function standingByGroup(standing: EstopLive['standing']): Record<StandingGroup, StandingRobot[]> {
  const groups: Record<StandingGroup, StandingRobot[]> = { go: [], itself: [], offline: [] };
  for (const { robot_id, reason } of standing) {
    const group = (GROUP_OF_REASON as Partial<Record<string, StandingGroup>>)[reason];
    groups[group ?? 'go'].push({ robotId: robot_id, reason: group ? reason : null });
  }
  return groups;
}

/** The stop that holds this robot: its own, else the fleet's; `null` when none does. */
export function stopOf(estop: EstopLive | null | undefined, robotId: string): EstopStop | null {
  const stops = estop?.stops ?? [];
  return stops.find((s) => s.scope === 'robot' && s.robot_id === robotId) ?? stops.find((s) => s.scope === 'fleet') ?? null;
}

/**
 * Where the head bar's cell stands. `robots` parts the stops of single robots from one of the whole
 * fleet, since the others drive on; `unread` is a fleet that has not read its stored stops yet, which
 * is not the same as none. `null` = nothing to show.
 *
 * Read from the phase, never from whether a stop is in force: a robot's own stop outlasts the release
 * and the resume of the others.
 */
export type EstopStage = 'unread' | 'engaged' | 'robots' | 'released' | 'resuming';

export function estopStage(estop: EstopLive | null | undefined): EstopStage | null {
  // A frame without the field at all is of a fleet that does not send it.
  if (estop === undefined) return null;
  if (estop === null) return 'unread';
  if (estop.phase === 'none') return null;
  if (estop.phase !== 'engaged') return estop.phase;
  return estop.stops.some((s) => s.scope === 'fleet') ? 'engaged' : 'robots';
}

const post = (path: string, token: string, body: Record<string, unknown>) =>
  fleetRequest(path, token, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });

/**
 * `POST /estop/release`: lets go of one stop, or of all when none is named. No robot moves for it.
 * Administrator.
 *
 * @throws `FleetRequestError` with the server's reason.
 */
export async function releaseStop(token: string, stopId?: string): Promise<void> {
  await post('/estop/release', token, stopId === undefined ? {} : { stop_id: stopId });
}

/**
 * `POST /estop/resume`: lets the robots of every released stop go on; each sets off when it finds it
 * safe, and one whose own stop is still in force stays. Administrator.
 *
 * @throws `FleetRequestError` with the server's reason, 409 unless a released stop waits for it.
 */
export async function resumeAll(token: string): Promise<void> {
  await post('/estop/resume', token, {});
}

/** `POST /robots/{id}/estop`: stops one robot at once; the others go on. */
export async function stopRobot(robotId: string, token: string): Promise<void> {
  await post(`/robots/${encodeURIComponent(robotId)}/estop`, token, {});
}
