/**
 * Monitoring KPIs for the KPI strip, derived only from values a frame already carries.
 *
 * Time-window metrics that need server aggregation or accumulation (shift throughput, mean
 * mission duration) do not belong here.
 *
 * Inputs are `Robot[]` because during rewind the screen reads a robot array built from the replayed
 * frame; taking the same array makes the KPIs follow that source and show the past moment.
 *
 * Only metrics no other surface already states live here; per-status robot counts, the robot
 * total and connection state are shown elsewhere.
 */
import { robotLabel, severityOfGrade, type Severity } from './fleetSlice';
import type { AlarmLive, ChargerLive, MissionLive, Robot, ZoneLive } from './fleetTypes';

/**
 * Standstill threshold in m/s. Real robots never report exactly 0, so a strict `=== 0` would miss
 * robots that are standing still.
 */
export const STALL_EPSILON = 0.02;

/** Ratio with numerator and denominator, so the screen can also show the "5/8" form. */
export interface Ratio {
  ratio: number;
  count: number;
  total: number;
}

/** Every KPI of the strip for one moment. */
export interface FleetKpi {
  /** Utilization: working / in-service fleet; null when the fleet is empty. */
  utilization: Ratio | null;
  /** Lowest battery in the fleet and its robot; null when no robot reports a battery. */
  lowestBattery: { value: number; robotId: string; label: string } | null;
  /** Mission task progress: completed / total tasks; null when there are no tasks. */
  missionProgress: Ratio | null;
  /** Robots working but standing still (stall candidates), by robot id; the strip counts them. */
  stalled: string[];
  /** Zones occupied or reserved. */
  contendedZones: number;
  /** Charger utilization: charging / all chargers; null when there are none. */
  chargerUtilization: Ratio | null;
  /**
   * Robots the site has disabled (ADR-068), i.e. those **left out of** the utilization denominator.
   *
   * Reported alongside because a shrunken denominator alone would read "2/8 working" on a ten-robot
   * site without saying where the other two went. It is normally 0, so the subtitle stays short.
   */
  offDuty: number;
}

const ratio = (count: number, total: number): Ratio | null =>
  total > 0 ? { ratio: count / total, count, total } : null;

/**
 * The fleet is the robots the **server knows** (`lastFrameMs != null`). Entries that only have a
 * manual seed are client-side and would silently lower utilization if counted.
 */
function fleetRobots(robots: Robot[]): Robot[] {
  return robots.filter((r) => r.lastFrameMs != null);
}

/**
 * The fleet utilization counts: known robots the site keeps **enabled** (ADR-068). Keeping robots
 * taken out for repair in the denominator would show a site running all eight of its ten robots,
 * with two disabled, as 80%, which measures ownership rather than utilization.
 *
 * `undefined` comes from rewind segments recorded before the field existed and reads as enabled.
 *
 * The lowest battery deliberately skips this filter: a disabled robot's battery is still a fact.
 */
function inServiceRobots(robots: Robot[]): Robot[] {
  return fleetRobots(robots).filter((r) => r.enabled !== false);
}

/** Number of disabled known robots, which the subtitle uses to explain the denominator. */
export function offDutyOf(robots: Robot[]): number {
  return fleetRobots(robots).filter((r) => r.enabled === false).length;
}

export function utilizationOf(robots: Robot[]): Ratio | null {
  const fleet = inServiceRobots(robots);
  return ratio(fleet.filter((r) => r.status === 'Working').length, fleet.length);
}

export function lowestBatteryOf(robots: Robot[]): FleetKpi['lowestBattery'] {
  let worst: FleetKpi['lowestBattery'] = null;
  for (const robot of fleetRobots(robots)) {
    const value = robot.battery;
    if (value == null) continue;
    if (worst === null || value < worst.value) {
      worst = { value, robotId: robot.robotId, label: robotLabel(robot) };
    }
  }
  return worst;
}

export function missionProgressOf(missions: MissionLive[]): Ratio | null {
  let completed = 0;
  let total = 0;
  for (const mission of missions) {
    completed += mission.completed_tasks;
    total += mission.total_tasks;
  }
  return ratio(completed, total);
}

/**
 * Robots that are working but standing still.
 *
 * Robots that report no velocity are not counted: unknown is not zero. In-place work such as
 * lifting or docking also matches, so this is a count of stall **candidates**, not a verdict.
 */
export function stalledOf(robots: Robot[]): string[] {
  return fleetRobots(robots)
    .filter((r) => r.status === 'Working' && r.velocity != null && Math.abs(r.velocity) < STALL_EPSILON)
    .map((r) => r.robotId);
}

/** Frames carry only active zones, but an empty entry is still not counted. */
export function contendedZonesOf(zones: ZoneLive[]): number {
  return zones.filter((z) => z.occupants.length > 0 || z.reserved.length > 0).length;
}

export function chargerUtilizationOf(chargers: ChargerLive[]): Ratio | null {
  return ratio(chargers.filter((c) => c.status === 'Charging').length, chargers.length);
}

// --- Alarms on the strip ---------------------------------------------------

/** Maximum alarms in the rotation; more would make one cycle too long to read anything. */
export const ALARM_STRIP_LIMIT = 3;

/** One alarm shown on the strip. */
export interface StripAlarm {
  /** Identifies the same alarm across the rotation. */
  key: string;
  severity: Severity;
  simTimeMs: number;
  robotId: string | null;
  /** Event kind; the screen builds the text through i18n. */
  kind: string;
  detail: string | null;
  /** Alarm code and values; the screen words the sentence from them. */
  code: string | null;
  params: Record<string, string> | null;
}

/**
 * The standing critical alarms the strip shows in place of the KPIs, newest first.
 *
 * Only alarms that still stand and fold to critical (Danger and above) take the strip, and they keep
 * it until they clear: a site of fifty robots raises warnings all the time, and a strip that showed
 * every recent one would hide the KPIs for good. The rest stays in the operations panel and the
 * bell. `alarms` are the frame's standing alarms, live or at the rewind playhead, so the strip
 * replays the past along with the map.
 */
export function stripAlarms(alarms: AlarmLive[], limit: number = ALARM_STRIP_LIMIT): StripAlarm[] {
  return alarms
    .filter((a) => severityOfGrade(a.grade) === 'critical')
    .sort((a, b) => b.raised_at_ms - a.raised_at_ms)
    .slice(0, limit)
    .map((a) => ({
      key: `${a.code}-${a.source}`,
      severity: 'critical' as const,
      simTimeMs: a.raised_at_ms,
      robotId: a.source,
      kind: 'AlarmRaised',
      detail: a.message,
      code: a.code,
      params: (a.params as Record<string, string> | null | undefined) ?? null,
    }));
}

/** Computes every strip KPI from one moment's robots, missions, zones and chargers. */
export function computeFleetKpi(
  robots: Robot[],
  missions: MissionLive[],
  zones: ZoneLive[],
  chargers: ChargerLive[],
): FleetKpi {
  return {
    utilization: utilizationOf(robots),
    lowestBattery: lowestBatteryOf(robots),
    missionProgress: missionProgressOf(missions),
    stalled: stalledOf(robots),
    contendedZones: contendedZonesOf(zones),
    chargerUtilization: chargerUtilizationOf(chargers),
    offDuty: offDutyOf(robots),
  };
}
