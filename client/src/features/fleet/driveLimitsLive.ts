import type { components } from '../../api/generatedFleet';
import type { AxisKey, AxisLimit, LimitSource } from '../master/driveLimits';
import { fleetRequest } from './fleetRest';

type RobotDriveLimits = components['schemas']['RobotDriveLimits'];
type AxisLimitLive = components['schemas']['AxisLimitLive'];

/**
 * The robot's limits by axis as it reports them, whether it drives without the drive settings a
 * fleet hands it, on its hardware and site tuning alone, and what its hardware can do at all by axis
 * as it announced it (the end of a gauge, never a limit; empty when it announced none). `reported`
 * is false while it reports no limits but announced its hardware; `null` = neither (yet). See ADR-099.
 */
export type LiveDriveLimits = {
  reported: boolean;
  axes: Partial<Record<AxisKey, AxisLimit>>;
  withoutSettings: boolean;
  hardware: Partial<Record<AxisKey, number>>;
} | null;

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
    case 'alarm_grade':
    case 'fleet_traffic':
      return { kind: axis.source };
    default:
      return { kind: 'unknown' };
  }
}

/**
 * The reported axes keyed by name; axes a newer robot names that this build does not know are left out.
 * The hardware is read apart from the report: a robot announces it at boot, before it reports a limit.
 */
export function liveLimitsOf(body: RobotDriveLimits): LiveDriveLimits {
  const hardware: Partial<Record<AxisKey, number>> = {};
  for (const ceiling of body.hardware ?? []) {
    if (ceiling.value > 0) hardware[ceiling.axis as AxisKey] = ceiling.value;
  }
  if (!body.reported) {
    return Object.keys(hardware).length > 0 ? { reported: false, axes: {}, withoutSettings: false, hardware } : null;
  }
  const axes: Partial<Record<AxisKey, AxisLimit>> = {};
  for (const axis of body.reported.axes) {
    axes[axis.axis as AxisKey] = { value: axis.value, source: sourceOfLive(axis) };
  }
  // A fleet older than the flag leaves it out: its robots reported only once settings were in.
  return { reported: true, axes, withoutSettings: body.reported.without_settings === true, hardware };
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
