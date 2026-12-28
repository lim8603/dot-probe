import { ROLE_LADDER, type Role } from './authTypes';

/**
 * RBAC permission matrix.
 *
 * Permissions form a four-level inclusion: developer > administrator > manager > operator.
 * Every rule is one entry in `MINIMUM_ROLE`, and no exception vocabulary is needed.
 * A statement like "administrators only" therefore means administrator and above.
 */
export type Permission =
  | 'solution:read'
  | 'solution:write'
  /**
   * Putting package families and releases into the catalog. Only the top rung reaches it,
   * matching the server's `require_package_register` (`MIN_DEVELOPER`). See ADR-046.
   *
   * Something an administrator cannot do is not a second axis but a capability only the top
   * of the ladder has.
   */
  | 'solution:package:register'
  /**
   * Putting software on a host: installing, updating, starting and stopping an install,
   * approving a discovered agent, and settling a failed update. Administrator and above,
   * matching the server's `require_sw_install`. See ADR-046.
   *
   * Registering what can be installed is a separate, higher permission
   * (`solution:package:register`): a catalog entry runs nothing, while an install changes what
   * runs in the field.
   */
  | 'solution:sw:install'
  /**
   * Force-killing a host process; top rung only.
   *
   * A normal stop asks the lower layer for safety first and respects a refusal. A force-stop
   * skips that query because there is no response to ask, so nobody judges whether the robot
   * was working when the process goes away. The button must not sit where an operator in a
   * hurry reaches for it.
   *
   * Server contract: agent `CONTROL_FORCE_STOP` (kills by pid and skips `QuerySafety`) and
   * Solution `POST /sw-instances/{id}/force-stop` (`require_force_stop` = developer; installs
   * bound to an instance are refused by the control plane query). It opens only for an
   * unresponsive install, and the screen explains state, role and binding in separate tooltips.
   */
  | 'solution:forceStop'
  | 'solution:operate'
  /** Promotion (switching to live): administrator and above, matching the server's `require_administrator`. */
  | 'solution:promote'
  | 'users:manage'
  | 'fleet:read'
  | 'fleet:manualTask'
  /**
   * Turning map objects off and on in the fleet view: operational overrides of zones, nodes,
   * links, ports, equipment and robots. Manager and above, matching the server's
   * `require_override_write`. See ADR-068.
   *
   * Reading is not gated: operators must see what is off too. This permission gates the act
   * of toggling, and a user without it sees the control disabled.
   */
  | 'fleet:override'
  /**
   * Changing the fleet retention settings: operations history and rewind recording
   * retention. Administrator and above, matching the fleet server's
   * `role_at_least_administrator`. Every role can read the values (the dialog opens); only
   * saving is gated. See ADR-056.
   */
  | 'fleet:configRetention'
  /**
   * Changing how many live orders the fleet holds before it refuses new ones. Administrator and
   * above, matching the fleet server's `role_at_least_administrator`. Every role reads it.
   */
  | 'fleet:configIntake'
  /**
   * Changing how far a robot may stand from the route network, and how far an idle one may be moved
   * before a world swap. Administrator and above, matching the fleet server's
   * `role_at_least_administrator`. Every role reads it.
   */
  | 'fleet:configNetwork'
  /**
   * Changing how urgent an order waiting for a robot is. Manager and above, matching the fleet
   * server's gate on `POST /orders/{id}/priority`. Everyone sees the priority. See ADR-114.
   */
  | 'fleet:changePriority'
  /**
   * Changing how long a robot may stay silent before the fleet reads it as offline. Administrator
   * and above, matching the fleet server's `role_at_least_administrator`. Every role reads it.
   */
  | 'fleet:configComms'
  /**
   * Changing how long a robot held for a software update may wait for an outcome before the fleet
   * raises an alarm. Administrator and above, matching the fleet server's
   * `role_at_least_administrator`. Every role reads it.
   */
  | 'fleet:configSwUpdate'
  /**
   * Changing how long a robot holding a move may make no progress before the fleet raises an
   * alarm. Administrator and above, matching the fleet server's `role_at_least_administrator`.
   * Every role reads it.
   */
  | 'fleet:configDriveStall'
  /**
   * Changing how the robots fetch a reserved world's layout: how long a swap waits for them and how
   * many fetch at once. Administrator and above, matching the fleet server's
   * `role_at_least_administrator`. Every role reads it.
   */
  | 'fleet:configLayoutRollout'
  /**
   * Changing how far a robot's clock may stand from the fleet's before the fleet warns, and before it
   * gives the robot no new work. Administrator and above, matching the fleet server's
   * `role_at_least_administrator`. Every role reads it.
   */
  | 'fleet:configClockTolerance'
  /**
   * Withdrawing a world swap the fleet has reserved, so it keeps the current world. Administrator
   * and above, matching the fleet server's `role_at_least_administrator`. Everyone sees what the swap
   * waits on. See ADR-039 Amendment 4.
   */
  | 'fleet:withdrawWorld'
  /**
   * Releasing the emergency stop the fleet holds, so it assigns and resumes work again.
   * Administrator and above, matching the fleet server's `role_at_least_administrator`. Everyone
   * sees that the stop is held; only the release is gated. See ADR-088.
   */
  | 'fleet:releaseEstop'
  /**
   * Settling a solution's stop without its fleet's confirmation, for a fleet that will not come
   * back. Administrator and above, matching the server's `require_stop_confirm`; audited. See
   * PROP-003 D5.
   */
  | 'solution:confirmStop'
  /**
   * Changing Solution server-wide settings such as the default batch-create prefix.
   * Administrator and above; the server applies the master-data write layer
   * (`require_master_write`). Every role can read them.
   */
  | 'settings:write'
  | 'robot:read'
  | 'robot:manualControl'
  /**
   * Telling a robot that one of its parts was replaced, so that part's counters start again from
   * zero. Manager and above, matching the server's part replacement gate (`MIN_MANAGER`): the
   * maintenance crew records it as they fit the part. See ADR-091.
   */
  | 'robot:counters:replacePart'
  /**
   * Setting a robot's factory baseline, the values its "since delivery" counters are read against.
   * Top rung only, matching the server's `MIN_DEVELOPER`: it is set once, at the factory.
   */
  | 'robot:counters:baseline'
  /**
   * Giving a robot whose controller was replaced the counters the server held before. Manager and
   * above, matching the server's restore gate (`MIN_MANAGER`): like a part replacement, it records
   * maintenance on the robot. See ADR-091.
   */
  | 'robot:counters:restore'
  | 'analysis:read'
  /**
   * Simulation section. The only section not readable by every role: its actions shake the
   * world, and a field operator has no reason to see it.
   */
  | 'simulation:read';

/**
 * Minimum role per permission; this table is all of RBAC.
 *
 * It mirrors the `MIN_*` constants in the server's `auth.rs` one to one.
 */
const MINIMUM_ROLE: Record<Permission, Role> = {
  // Reading: every authenticated role.
  'solution:read': 'operator',
  'fleet:read': 'operator',
  'robot:read': 'operator',
  'analysis:read': 'operator',
  // Field operation: the operator's job.
  'fleet:manualTask': 'operator',
  'robot:manualControl': 'operator',
  // Operates but cannot change definitions.
  'solution:operate': 'manager',
  'fleet:override': 'manager',
  'fleet:changePriority': 'manager',
  'robot:counters:replacePart': 'manager',
  'robot:counters:restore': 'manager',
  // Definition changes, granting roles, switching to live and world-shaking surfaces.
  'solution:write': 'administrator',
  'users:manage': 'administrator',
  'solution:promote': 'administrator',
  'simulation:read': 'administrator',
  'fleet:configRetention': 'administrator',
  'fleet:configIntake': 'administrator',
  'fleet:configNetwork': 'administrator',
  'fleet:configComms': 'administrator',
  'fleet:configSwUpdate': 'administrator',
  'fleet:configDriveStall': 'administrator',
  'fleet:configLayoutRollout': 'administrator',
  'fleet:configClockTolerance': 'administrator',
  'fleet:withdrawWorld': 'administrator',
  'fleet:releaseEstop': 'administrator',
  'solution:confirmStop': 'administrator',
  'solution:sw:install': 'administrator',
  'settings:write': 'administrator',
  // Top of the ladder: even administrator does not reach these.
  'solution:package:register': 'developer',
  'solution:forceStop': 'developer',
  'robot:counters:baseline': 'developer',
};

function rank(role: Role): number {
  return ROLE_LADDER.indexOf(role);
}

/** Whether `role` reaches the minimum role of `permission`. */
export function hasPermission(role: Role | undefined, permission: Permission): boolean {
  return role ? rank(role) <= rank(MINIMUM_ROLE[permission]) : false;
}

/** Every permission a role has, for screens that list them. */
export function permissionsOf(role: Role): Permission[] {
  return (Object.keys(MINIMUM_ROLE) as Permission[]).filter((p) => hasPermission(role, p));
}
