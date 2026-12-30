/**
 * Fleet domain types: the live monitoring state.
 */
import type { components } from '../../api/generatedFleet';

/** Robot pose: x, y in meters, theta in radians. Shared by live frames and manual seeds. */
export interface Pose {
  x: number;
  y: number;
  theta: number;
}

/** Where a displayed pose comes from: live (measured, preferred), seed (manual) or unknown (neither). */
export type PoseSource = 'live' | 'seed' | 'unknown';

/** Roster status, decided by the server (`roster_status` in `wire.rs`); the client only displays it. */
export type RobotStatus = components['schemas']['RobotStatus'];

const ROBOT_STATUSES: readonly RobotStatus[] = ['Ready', 'Working', 'Charging', 'Fault', 'Offline', 'Starting'];

/**
 * Passes known roster status strings and maps anything else to null (unknown).
 *
 * A value outside the color table, from an old rewind segment or a newer server, would otherwise
 * crash the whole screen.
 */
export function toRobotStatus(value: unknown): RobotStatus | null {
  return ROBOT_STATUSES.includes(value as RobotStatus) ? (value as RobotStatus) : null;
}

/** Timeline lane; one per operations panel filter chip. */
export type EventCategory = components['schemas']['EventCategory'];

/** Timeline event flattened by the server; the client builds the text through i18n. */
export type FleetEvent = components['schemas']['FleetEvent'];

/** Summary of a mission in progress. */
export type MissionLive = components['schemas']['MissionLive'];

/**
 * Live state of one order.
 *
 * Finished orders keep arriving for a while (the server keeps a fixed number,
 * `TERMINAL_ORDER_RETENTION`); a row vanishing on completion would disappear before the operator
 * could read why it ended.
 */
export type OrderLive = components['schemas']['OrderLive'];

/** Live state of one robot (server contract). */
export type RobotLive = components['schemas']['RobotLive'];

/** A robot's wireless link (Wi-Fi or cellular) as it last read it; a value it could not read is `null`. */
export type LinkLive = components['schemas']['LinkLive'];

/** Whether a robot carries a payload now, as the fleet judges it. */
export type CarryingLive = components['schemas']['CarryingLive'];
export type SlotLive = components['schemas']['SlotLive'];

/** A redirect a robot is carrying out: where a person, or the site's put-away setting, sent the held payload. */
export type RedirectLive = components['schemas']['RedirectLive'];

/**
 * A robot's self check at boot or after a charge. A finished check stays until the next one
 * starts; a robot that sends none has none. See ADR-090.
 */
export type SelfCheckLive = components['schemas']['SelfCheckLive'];

/** What keeps new work from a robot, as the fleet judges its intake. See ADR-088. */
export type IntakeLive = components['schemas']['IntakeLive'];

/** One step of a self check, in the order the robot runs them. */
export type CheckStepLive = components['schemas']['CheckStepLive'];

/** Zone occupancy and reservations; a zone absent from the frame is empty. */
export type ZoneLive = components['schemas']['ZoneLive'];

/** Charging station state; the id joins with the overlay equipment id. */
export type ChargerLive = components['schemas']['ChargerLive'];

/**
 * One standing active alarm (ADR-054), the source of the active alarms panel.
 *
 * It is Fleet's current active set held by `AlarmManager`, unlike the transient alarms of the
 * timeline lane (order alarms stay events, ADR-050). A resolved alarm disappears from the next
 * frame; there is no operator acknowledgement.
 */
export type AlarmLive = components['schemas']['AlarmLive'];

/**
 * Operations day history counts, the `/timeline/summary` response. See ADR-056.
 *
 * The source of the critical/warning/info counts: the server aggregates **today** (calendar day)
 * from its index, so counts reset at midnight instead of accumulating over the session.
 */
export type TimelineSummary = components['schemas']['TimelineSummary'];
export type TimelineCount = components['schemas']['TimelineCount'];
export type TimelineThroughput = components['schemas']['TimelineThroughput'];
/** `/timeline/list` response: a page of today's events, newest first, plus the next cursor. */
export type TimelineList = components['schemas']['TimelineList'];
export type TimelineRow = components['schemas']['TimelineRow'];

/**
 * What each `GET /config/*` of the fleet answers, by the last segment of its path; `PUT` returns the
 * same shape. A value stands beside its accepted range and default as `min_…`, `max_…`, `default_…`.
 */
export interface FleetConfig {
  /** How long the operations history, the rewind recording (ADR-056) and ended orders are kept. */
  retention: components['schemas']['RetentionSettings'];
  /** How many live orders the fleet holds before it refuses new ones. */
  intake: components['schemas']['IntakeSettings'];
  /** How far a robot may stand from the route network, and be moved before a world swap. */
  network: components['schemas']['NetworkSettings'];
  /** How long a silent robot is waited for. */
  comms: components['schemas']['CommsSettings'];
  /** How long a robot held for a software update may wait for an outcome. */
  'sw-update': components['schemas']['SwUpdateSettings'];
  /** How long a robot holding a move may make no progress. */
  'drive-stall': components['schemas']['DriveStallSettings'];
  /** How the robots fetch a reserved world's layout. */
  'layout-rollout': components['schemas']['LayoutRolloutSettings'];
  /** How far a robot's clock may stand from the fleet's, either way, in ms. */
  'clock-tolerance': components['schemas']['ClockToleranceSettings'];
}

/** The `PUT` body of each part. */
export interface FleetConfigUpdate {
  retention: components['schemas']['RetentionUpdate'];
  intake: components['schemas']['IntakeSettingsUpdate'];
  network: components['schemas']['NetworkSettingsUpdate'];
  comms: components['schemas']['CommsUpdate'];
  'sw-update': components['schemas']['SwUpdateSettingsUpdate'];
  'drive-stall': components['schemas']['DriveStallSettingsUpdate'];
  'layout-rollout': components['schemas']['LayoutRolloutSettingsUpdate'];
  'clock-tolerance': components['schemas']['ClockToleranceSettingsUpdate'];
}

export type FleetConfigPart = keyof FleetConfig;

/**
 * Robot entity of the fleet slice.
 *
 * `livePose` (measured) and `seedPose` (manual seed) are stored separately, so the derived
 * selector `displayPose` enforces "a measurement always wins" by construction.
 */
export interface Robot {
  /** Id of the robot instance in master data; the only key a robot is matched by. */
  robotId: string;
  /** Display name, which may change while the robot runs; null when the server does not know it. */
  serialNumber: string | null;
  /**
   * Measured pose from the live stream; takes precedence.
   *
   * **Null for robots the server sends with `localized: false`.** Their x / y / theta are a
   * pre-localization placeholder, not a position; accepting them would draw an unlocalized robot at
   * the origin and let an unmeasured (0,0) override the operator's seed.
   */
  livePose: Pose | null;
  /** Operator-set initial pose (seed); displayed only while `livePose` is null. */
  seedPose: Pose | null;
  /**
   * Sim time of the last server frame that changed this robot (`FleetUpdate.sim_time_ms`); a frame
   * that leaves the robot as it was keeps the stored object, this value included.
   *
   * This is the "does the server know this robot" discriminator; seed-only entries (client-owned)
   * keep it null. `livePose` cannot serve instead: unlocalized robots also have a null `livePose`
   * and would look like seed-only entries.
   */
  lastFrameMs: number | null;
  /** Roster status; null until a live frame has arrived. */
  status: RobotStatus | null;
  /** Battery state of charge, 0.0 to 1.0. */
  battery: number | null;
  /** Reported speed in m/s; near zero while working marks a stall candidate. */
  velocity: number | null;
  /**
   * Reported **operating mode**, set by a person with a physical key; software only reads it
   * (ISO 3691-4, IEC 60204-1 §9.2.3.5).
   *
   * **The meaning of this string changed once.** In frames recorded before the axis split the same
   * field held eight values mixing activity and fault (`Idle`, `Navigating`, `Fault`, ...). Rewind
   * replays such segments, so the value alone does not prove it is a mode; the discriminator is
   * the presence of `runState`.
   */
  mode: string | null;
  /**
   * Execution state; with `paused` and `fault`, the axes split out of `mode`.
   *
   * **`undefined` does not mean "no value" but "recorded before the axis split".** Rewind
   * retention lets both shapes arrive side by side, and collapsing to `null` would lose the
   * distinction.
   */
  runState?: string;
  /** Whether the robot is paused; `undefined` = segment recorded before the split. */
  paused?: boolean;
  /** Reported fault; `undefined` = segment recorded before the split. */
  fault?: string;
  /**
   * Who can release an emergency stop: on site (`Manual`) or remotely (`Remote`); `null` when not
   * stopped. It decides the operator's **next action**.
   */
  estopRelease?: string | null;
  /**
   * The fleet's flow cap the robot says it holds (m/s); `0` stands it on its way, `null` = none.
   * The robot's word, which may trail what the fleet last sent.
   */
  speedCapMps?: number | null;
  /**
   * Why the fleet gives the robot no new work, item by item; an empty list is a robot nothing holds
   * back. `null` = the frame carries no intake (a recording from before the fleet sent one), which is
   * not the same as nothing held.
   */
  intake?: IntakeLive | null;
  /**
   * Whether the site keeps this robot enabled (ADR-068).
   *
   * **A separate axis from status.** A robot disabled mid-task keeps carrying its load: the
   * override blocks **new** work but does not recall assigned work, so a robot can be `Working` and
   * disabled at once.
   *
   * Robots have no design layer, so the value is either an override or absent, and absent means
   * enabled. `undefined` marks a rewind segment recorded before this field existed and is not
   * collapsed to `false`; nothing could be disabled back then.
   */
  enabled?: boolean;
  /**
   * Whether the fleet remembers a payload aboard between orders (ADR-035); a person can
   * settle it. `undefined` marks a rewind segment recorded before the field existed.
   */
  payloadAboard?: boolean;
  /**
   * Whether the robot carries a payload now, as the fleet judges it from its memory and the work under
   * way; `unknown` while a pick or a drop is in hand. `undefined` marks a rewind frame recorded before
   * the field existed.
   */
  carrying?: CarryingLive;
  /**
   * What each slot of the robot's payload deck holds, in its model's order. `undefined` = the robot
   * does not work its slots by name, so the fields above say all of its payload, or a rewind frame
   * recorded before the field existed. See ADR-115.
   */
  deck?: SlotLive[];
  /** Whether the fleet remembers a payload aboard and nobody has said in which slot of `deck`. */
  payloadInNoSlot?: boolean;
  /** The robot's own load sensor; `null` = it reports none, so the fleet runs on its memory alone. */
  load?: boolean | null;
  /**
   * Where a person sent the held payload instead, while the robot carries that out; `null` = none.
   * `place` is a port or node id as the person named it; `by` is the sender's user id, `null` when
   * not known. `undefined` marks a rewind segment recorded before the field existed.
   */
  redirect?: RedirectLive | null;
  /** The robot's latest self check; `null` = it sends none (an older robot, a recorded frame). */
  selfCheck?: SelfCheckLive | null;
  /** The position last sent to the robot and how it went; `null` = none was sent. */
  poseRequest?: components['schemas']['PoseRequestLive'] | null;
  /** Why no position can be sent to the robot now; `null` = one can. */
  poseBlocked?: components['schemas']['PoseBlock'] | null;
  /** The robot's wireless link as it last read it; `null` = it reports none (an older robot, a recorded frame). */
  link?: LinkLive | null;
  /** Id of the task being executed. */
  currentTask: string | null;
  /**
   * Planned route: the chain of node ids the server routed. No coordinates travel; the screen
   * resolves them from the live solution overlay, so the route and the route graph share one
   * geometry. Empty when no task is routed.
   */
  route: string[];
  /**
   * Recent polyline of measured (`localized`) positions, held by the client.
   *
   * Screen state, not a server contract: the server states the present, and only the receiver of
   * the frames knows where the robot has been. The slice caps its length.
   */
  trail: Array<[number, number]>;
}

/**
 * Reads one robot of a frame, live or recorded, into the slice's shape. Live monitoring and rewind
 * share this one mapping, so a field the frame gains reaches both screens.
 *
 * What only the receiver holds comes from `held`: the operator's seed, the trail and the frame time.
 * A field an older recorded frame lacks stays `undefined` rather than collapsing to `null`; the
 * screen tells "recorded before the field existed" from "none" by that.
 */
export function robotFromLive(r: RobotLive, held: Pick<Robot, 'seedPose' | 'lastFrameMs' | 'trail'>): Robot {
  return {
    robotId: r.robot_id,
    serialNumber: r.serial_number ?? null,
    // An unlocalized robot's x / y / theta are placeholders; accepting them would put a marker at
    // the origin and let it beat the seed.
    livePose: r.localized ? { x: r.x, y: r.y, theta: r.theta } : null,
    seedPose: held.seedPose,
    lastFrameMs: held.lastFrameMs,
    status: toRobotStatus(r.status),
    battery: r.battery ?? null,
    velocity: typeof r.velocity === 'number' ? r.velocity : null,
    mode: r.mode,
    runState: r.run_state ?? undefined,
    paused: r.paused ?? undefined,
    fault: r.fault ?? undefined,
    estopRelease: r.estop_release ?? null,
    speedCapMps: r.speed_cap_mps ?? null,
    intake: r.intake ?? null,
    enabled: r.enabled ?? undefined,
    payloadAboard: r.payload_aboard ?? undefined,
    carrying: r.carrying ?? undefined,
    deck: r.deck?.length ? r.deck : undefined,
    payloadInNoSlot: r.payload_in_no_slot,
    load: r.load ?? null,
    redirect: r.redirect,
    selfCheck: r.self_check ?? null,
    poseRequest: r.pose_request ?? null,
    poseBlocked: r.pose_blocked ?? null,
    link: r.link ?? null,
    currentTask: r.current_task ?? null,
    route: Array.isArray(r.route) ? r.route : [],
    trail: held.trail,
  };
}

/**
 * Message Fleet pushes on WS `/ws` every tick. The contract is the server schema
 * (`servers/fleet/openapi.json`, regenerated with `npm run gen:api:fleet`; ADR-025). Do not
 * mirror it by hand; the codegen drift guard catches server field changes.
 */
export type FleetUpdate = components['schemas']['FleetUpdate'];

function isWireRobot(value: unknown): value is RobotLive {
  if (typeof value !== 'object' || value === null) return false;
  const robot = value as Record<string, unknown>;
  return (
    typeof robot.robot_id === 'string' &&
    typeof robot.x === 'number' &&
    typeof robot.y === 'number' &&
    typeof robot.theta === 'number' &&
    typeof robot.status === 'string'
  );
}

function isWireEvent(value: unknown): value is FleetEvent {
  if (typeof value !== 'object' || value === null) return false;
  const event = value as Record<string, unknown>;
  return (
    typeof event.sim_time_ms === 'number' &&
    typeof event.kind === 'string' &&
    typeof event.category === 'string'
  );
}

function isWireMission(value: unknown): value is MissionLive {
  if (typeof value !== 'object' || value === null) return false;
  const mission = value as Record<string, unknown>;
  return typeof mission.mission_id === 'string' && typeof mission.state === 'string';
}

/**
 * Runtime guard for WS frames, in place of an unchecked `JSON.parse` cast (ADR-025).
 *
 * Filters out well-formed JSON of the wrong shape before it reaches the store; the channel is
 * best-effort, so it returns null rather than throwing. Only required fields are checked: a looser
 * check is no guard, and requiring optional fields would drop whole frames whenever the server
 * leaves one out.
 */
export function parseFleetUpdate(data: unknown): FleetUpdate | null {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) return null;
  const frame = data as Record<string, unknown>;
  if (typeof frame.sim_time_ms !== 'number') return null;
  if (!Array.isArray(frame.events) || !frame.events.every(isWireEvent)) return null;
  if (!Array.isArray(frame.robots) || !frame.robots.every(isWireRobot)) return null;
  if (!Array.isArray(frame.missions) || !frame.missions.every(isWireMission)) return null;
  return data as FleetUpdate;
}

/** WS connection state; `refused` = the fleet turned away a token fresh from a refresh, so it does not trust this console. */
export type ConnectionStatus = 'connecting' | 'connected' | 'disconnected' | 'refused';

/** Live Rewind window entry. See ADR-042. */
export type RewindEntry = components['schemas']['RewindEntry'];
export type RewindManifest = components['schemas']['RewindManifest'];
export type RewindSegment = components['schemas']['RewindSegment'];

/**
 * `kind` of a frame entry, whose payload is that moment's `FleetUpdate` JSON. Spelled the same as
 * the server's `wire::REWIND_FRAME_KIND`.
 */
export const REWIND_FRAME_KIND = 'Frame';
