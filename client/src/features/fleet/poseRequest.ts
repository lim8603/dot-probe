import type { useTranslation } from 'react-i18next';

import type { components } from '../../api/generatedFleet';
import { fleetRequest } from './fleetRest';
import type { Pose } from './fleetTypes';

/**
 * A position a person sent to a robot, as the robot's frame carries it.
 *
 * Whether to take it is the robot's to decide, and taking it is not finding itself there: that is
 * what `localized` says afterwards.
 */
export type PoseRequestLive = components['schemas']['PoseRequestLive'];

/** Why a robot refuses a position, as the frame and the operations history name it. */
const REFUSALS = [
  'pose_too_far',
  'pose_other_map',
  'pose_while_driving',
  'pose_not_supported',
  'pose_invalid',
] as const;

/** How a position was refused; the operations history has the same in its event. */
export type Refused = Pick<PoseRequestLive, 'refusal' | 'off_mm' | 'off_mrad' | 'robot_text'>;

/** How far off a refused position was, as shown: metres to a tenth and whole degrees; `null` where not said. */
export function offBy(refused: Refused): { m: string; deg: string } | null {
  if (typeof refused.off_mm !== 'number') return null;
  const deg = Math.round(((refused.off_mrad ?? 0) / 1000) * (180 / Math.PI));
  return { m: (refused.off_mm / 1000).toFixed(1), deg: String(Math.abs(deg)) };
}

/** Why the position was refused, in the viewer's language; the robot's own words where it gives no code. */
export function refusalWords(t: ReturnType<typeof useTranslation<'fleet'>>['t'], refused: Refused): string {
  const refusal = REFUSALS.find((known) => known === refused.refusal);
  const off = offBy(refused);
  if (refusal === 'pose_too_far' && off) return t('poseSend.refusal.pose_too_far_by', off);
  if (refusal) return t(`poseSend.refusal.${refusal}`);
  return refused.robot_text || refused.refusal || t('poseSend.refusal.unsaid');
}

/**
 * Where a sent position stands for the person who sent it. `finding` = the robot took it and does not
 * know its position yet, `lost` = still not after {@link FINDING_MS}, `found` = it knows it.
 */
export type PoseStage = 'sent' | 'working' | 'finding' | 'lost' | 'found' | 'refused' | 'noAnswer';

/** How long a robot that took the position may look for itself before the screen says it has not. */
export const FINDING_MS = 60_000;
/** How long an ended request stays on the popup of a robot that knows its position. */
export const SHOWN_MS = 5 * 60_000;

/**
 * The stage to show, `null` when there is nothing to say: none was sent, or it ended a while ago and
 * the robot knows its position. While it does not, how the last one ended stays: it is still the
 * person's next step.
 *
 * @param nowMs - The fleet's wall clock, which the request's times are of.
 */
export function poseStage(request: PoseRequestLive | null, localized: boolean, nowMs: number): PoseStage | null {
  if (!request) return null;
  if (request.state === 'sent' || request.state === 'working') return request.state;
  const ended = nowMs - (request.answered_ms ?? request.sent_ms);
  if (localized && ended > SHOWN_MS) return null;
  switch (request.state) {
    case 'taken':
      return localized ? 'found' : ended > FINDING_MS ? 'lost' : 'finding';
    case 'refused':
      return 'refused';
    case 'no_answer':
      return 'noAnswer';
    default:
      return null;
  }
}

/**
 * `POST /robots/{id}/pose`: sends the position to the robot; the answer comes in its frame.
 *
 * @throws `FleetRequestError` with the server's reason.
 */
export async function sendRobotPose(robotId: string, pose: Pose, token: string): Promise<void> {
  await fleetRequest(`/robots/${encodeURIComponent(robotId)}/pose`, token, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ x: pose.x, y: pose.y, theta: pose.theta }),
  });
}
