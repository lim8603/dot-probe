import type { components } from '../../api/generatedFleet';
import { FleetRequestError, fleetRequest } from './fleetRest';
import type { AlarmLive, Robot } from './fleetTypes';

type Schemas = components['schemas'];

/**
 * The fleet's emergency stops as the frame carries them. Letting go of a stop and driving on are two
 * acts: after `released` nobody moves until a person resumes all. See ADR-088.
 */
export type EstopLive = Schemas['EstopLive'];
export type EstopStop = Schemas['EstopStop'];
export type StandReason = Schemas['StandReason'];

/**
 * What a robot the fleet names asks of a person. `unanswered` is of a stop in force: the robot is not
 * known to have stopped, so someone presses its button. The others still stand after a release: a
 * person has to go to the robot, it drives on by itself, or nothing can be said until it is heard again.
 */
export const STANDING_GROUPS = ['unanswered', 'go', 'itself', 'offline'] as const;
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
  stop_not_taken: 'unanswered',
  stop_unconfirmed: 'unanswered',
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
  const groups: Record<StandingGroup, StandingRobot[]> = { unanswered: [], go: [], itself: [], offline: [] };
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
 * The alarms of a VDA 5050 robot that stands in a pause, which is what a stop is to it. They tell of
 * one that stands only beside `paused`: they may be raised while it still brakes.
 */
const STANDS_BY_PAUSE: ReadonlySet<string> = new Set(['VDA5050_STOPPED_BY_PAUSE', 'VDA5050_PAUSED_AT_ROBOT']);

/**
 * What a robot says to the stop that holds it. The fleet takes a stop at once and the robot stands
 * only when it says so: one out of contact may drive on to the end of what it was let drive.
 * `none` = no stop holds it. `unanswered` is the fleet's word, which gives a robot time to answer
 * first; until then it is `asked`.
 */
export type StopAnswer = 'none' | 'asked' | 'unanswered' | 'stands';

export function stopAnswer(
  estop: EstopLive | null | undefined,
  robot: Pick<Robot, 'robotId' | 'fault' | 'paused'>,
  alarms: readonly Pick<AlarmLive, 'code' | 'source'>[],
): StopAnswer {
  if (!stopOf(estop, robot.robotId)) return 'none';
  const told = estop?.standing.find((s) => s.robot_id === robot.robotId);
  if (told && GROUP_OF_REASON[told.reason] === 'unanswered') return 'unanswered';
  if (robot.fault === 'EmergencyStop') return 'stands';
  const byPause = robot.paused === true && alarms.some((a) => STANDS_BY_PAUSE.has(a.code) && a.source === robot.robotId);
  return byPause ? 'stands' : 'asked';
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

/** How long a stop may go unanswered before the person is sent to the robot's own button, ms. */
const STOP_DEADLINE_MS = 3_000;
/** The same for a release or a resume, whose dialog stays locked meanwhile, ms. */
const ACT_DEADLINE_MS = 10_000;

/**
 * Posts and waits so long for the answer. The request itself is not called off: a stop that reaches
 * the fleet late is still wanted, and the frame tells of it.
 *
 * @throws A `TimeoutError` when no answer came in time, and `FleetRequestError` with the server's reason.
 */
async function post(path: string, token: string, body: Record<string, unknown>, withinMs: number): Promise<void> {
  const request = fleetRequest(path, token, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new DOMException('The fleet did not answer in time.', 'TimeoutError')), withinMs);
  });
  try {
    await Promise.race([request, late]);
  } finally {
    clearTimeout(timer);
  }
}

/**
 * `POST /estop/release` for each of `stopIds`. No robot moves for it. Administrator.
 *
 * The stops are named rather than all released at once, so that one set while the person was asked
 * stays in force. One that is no longer in force was let go of by somebody else, which is what was
 * asked for.
 *
 * @throws At the first that fails; those before it are released.
 */
export async function releaseStops(token: string, stopIds: readonly string[]): Promise<void> {
  for (const stopId of stopIds) {
    try {
      await post('/estop/release', token, { stop_id: stopId }, ACT_DEADLINE_MS);
    } catch (error) {
      const gone = error instanceof FleetRequestError && error.problem?.reason_code === 'fleet.no_estop_latched';
      if (!gone) throw error;
    }
  }
}

/**
 * `POST /estop/resume`: lets the robots of every released stop go on; each sets off when it finds it
 * safe, and one whose own stop is still in force stays. Administrator.
 *
 * @throws `FleetRequestError` with the server's reason, 409 unless a released stop waits for it.
 */
export async function resumeAll(token: string): Promise<void> {
  await post('/estop/resume', token, {}, ACT_DEADLINE_MS);
}

/**
 * `POST /robots/{id}/estop`: stops one robot at once; the others go on. Asked again of one already
 * stopped, the fleet keeps the stop it has.
 */
export async function stopRobot(robotId: string, token: string): Promise<void> {
  await post(`/robots/${encodeURIComponent(robotId)}/estop`, token, {}, STOP_DEADLINE_MS);
}
