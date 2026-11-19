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
import { isRaisedAlarm, robotLabel, severityOf, type Severity } from './fleetSlice';
import type { ChargerLive, FleetEvent, MissionLive, Robot, ZoneLive } from './fleetTypes';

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
  /** Robots working but standing still (stall candidates). */
  stalled: number;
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
export function stalledOf(robots: Robot[]): number {
  return fleetRobots(robots).filter(
    (r) => r.status === 'Working' && r.velocity != null && Math.abs(r.velocity) < STALL_EPSILON,
  ).length;
}

/** Frames carry only active zones, but an empty entry is still not counted. */
export function contendedZonesOf(zones: ZoneLive[]): number {
  return zones.filter((z) => z.occupants.length > 0 || z.reserved.length > 0).length;
}

export function chargerUtilizationOf(chargers: ChargerLive[]): Ratio | null {
  return ratio(chargers.filter((c) => c.status === 'Charging').length, chargers.length);
}

// --- Alarms on the strip ---------------------------------------------------

/**
 * How long an alarm event holds the strip, in sim ms; after that the strip returns to the KPIs.
 *
 * The strip replays recent alarm events by time rather than tracking acknowledgement, so an alarm
 * nobody acknowledges cannot occupy the screen forever. Standing alarms have their own panel.
 */
export const ALARM_HOLD_MS = 60_000;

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
 * Recent alarm events for the strip, newest first.
 *
 * `nowMs` is the latest frame time when live and the playhead during rewind, so the strip replays
 * the past along with the map.
 */
export function recentAlarms(
  events: FleetEvent[],
  nowMs: number | null,
  holdMs: number = ALARM_HOLD_MS,
  limit: number = ALARM_STRIP_LIMIT,
): StripAlarm[] {
  if (nowMs === null) return [];
  const since = nowMs - holdMs;
  // The same alarm can reach the list twice (a frame sent again carries its events again), and two
  // rows sharing a key are drawn as one or both: a repeat gets a running count, as timeline rows do.
  const seen = new Map<string, number>();
  return events
    .filter((e) => isRaisedAlarm(e) && e.sim_time_ms > since && e.sim_time_ms <= nowMs)
    .sort((a, b) => b.sim_time_ms - a.sim_time_ms)
    .slice(0, limit)
    .map((e) => {
      const identity = `${e.kind}-${e.code ?? ''}-${e.sim_time_ms}-${e.robot_id ?? ''}`;
      const n = seen.get(identity) ?? 0;
      seen.set(identity, n + 1);
      return { e, key: n === 0 ? identity : `${identity}#${n}` };
    })
    .map(({ e, key }) => ({
      key,
      severity: severityOf(e),
      simTimeMs: e.sim_time_ms,
      robotId: e.robot_id ?? null,
      kind: e.kind,
      detail: e.detail ?? null,
      code: e.code ?? null,
      params: e.params ?? null,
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
