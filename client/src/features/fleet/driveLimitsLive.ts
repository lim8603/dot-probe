import type { components } from '../../api/generatedFleet';
import type { AxisKey, AxisLimit, LimitSource } from '../master/driveLimits';
import { fleetRequest } from './fleetRest';

type RobotDriveLimits = components['schemas']['RobotDriveLimits'];
type AxisLimitLive = components['schemas']['AxisLimitLive'];

/** The robot's limits by axis as it reports them; `null` = it reports none (yet). */
export type LiveDriveLimits = Partial<Record<AxisKey, AxisLimit>> | null;

/** One reported axis's source in the shape the console names sources in; an unknown kind stays unknown. */
export function sourceOfLive(axis: AxisLimitLive): LimitSource {
  switch (axis.source) {
    case 'pair':
    case 'pinned':
      return { kind: axis.source, payload: axis.payload ?? '' };
    case 'tag':
      return { kind: 'tag', payload: axis.payload ?? '', tag: axis.tag ?? '' };
    case 'calculated':
      return { kind: 'calculated', payload: axis.payload ?? '', rule: axis.rule ?? '' };
    case 'hardware':
    case 'site_tuning':
    case 'gross_mass':
    case 'battery':
    case 'slowing_held':
      return { kind: axis.source };
    default:
      return { kind: 'unknown' };
  }
}

/** The reported axes keyed by name; axes a newer robot names that this build does not know are left out. */
export function liveLimitsOf(body: RobotDriveLimits): LiveDriveLimits {
  if (!body.reported) return null;
  const out: Partial<Record<AxisKey, AxisLimit>> = {};
  for (const axis of body.reported.axes) {
    out[axis.axis as AxisKey] = { value: axis.value, source: sourceOfLive(axis) };
  }
  return out;
}

/**
 * The limits `robotId` drives by now, as the fleet holds its last report. The fleet keeps them off
 * the fanout frame, so a screen asks for one robot when it shows them. See ADR-099.
 *
 * @throws {@link FleetRequestError} when the fleet refuses (404 = it holds no such robot).
 */
export async function fetchRobotDriveLimits(robotId: string, token: string, signal?: AbortSignal): Promise<LiveDriveLimits> {
  const response = await fleetRequest(`/robots/${encodeURIComponent(robotId)}/drive-limits`, token, { signal });
  return liveLimitsOf((await response.json()) as RobotDriveLimits);
}
