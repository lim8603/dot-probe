import { describe, expect, it } from 'vitest';
import { ROLE_LADDER } from './authTypes';
import { canAccessView, hasPermission, permissionsOf } from './rbac';

describe('rbac matrix', () => {
  it('a higher role includes every permission of the role below', () => {
    // Without this assertion a permission granted to administrator but not developer inverted
    // the ladder and still passed.
    for (let i = 0; i + 1 < ROLE_LADDER.length; i += 1) {
      const higher = ROLE_LADDER[i];
      const lower = ROLE_LADDER[i + 1];
      for (const permission of permissionsOf(lower)) {
        expect(
          hasPermission(higher, permission),
          `${higher} must include ${lower}'s ${permission}`,
        ).toBe(true);
      }
    }
  });

  it('developer has every permission, promotion included', () => {
    for (const permission of permissionsOf('administrator')) {
      expect(hasPermission('developer', permission)).toBe(true);
    }
    expect(hasPermission('developer', 'solution:promote')).toBe(true);
  });

  it('developer and administrator hold the full set', () => {
    for (const role of ['developer', 'administrator'] as const) {
      expect(hasPermission(role, 'solution:write')).toBe(true);
      expect(hasPermission(role, 'fleet:manualTask')).toBe(true);
      expect(hasPermission(role, 'robot:manualControl')).toBe(true);
      expect(hasPermission(role, 'simulation:read')).toBe(true);
    }
  });

  it('the two top-rung permissions, catalog registration and force-stop, exclude administrator', () => {
    // Registration mirrors the server's `require_package_register` (`MIN_DEVELOPER`).
    // Something an administrator cannot do is a capability only the top rung has, not a
    // second axis.
    //
    // Force-stop is the only action that skips the safety query; the server's
    // `require_force_stop` gates it at the same role.
    for (const permission of ['solution:package:register', 'solution:forceStop'] as const) {
      expect(hasPermission('developer', permission), permission).toBe(true);
      expect(hasPermission('administrator', permission), permission).toBe(false);
      expect(hasPermission('manager', permission), permission).toBe(false);
      expect(hasPermission('operator', permission), permission).toBe(false);
    }
  });

  // A robot's counters: the maintenance crew records a part replacement (`MIN_MANAGER`); the
  // factory baseline is set once, at the factory (`MIN_DEVELOPER`).
  it('a part replacement starts at manager; the factory baseline is the top rung alone', () => {
    expect(hasPermission('manager', 'robot:counters:replacePart')).toBe(true);
    expect(hasPermission('operator', 'robot:counters:replacePart')).toBe(false);
    expect(hasPermission('developer', 'robot:counters:baseline')).toBe(true);
    expect(hasPermission('administrator', 'robot:counters:baseline')).toBe(false);
    expect(hasPermission('manager', 'robot:counters:restore')).toBe(true);
    expect(hasPermission('operator', 'robot:counters:restore')).toBe(false);
  });

  // Putting software on a host mirrors the server's `require_sw_install`: one rung below
  // registering it into the catalog.
  it('installing and updating software starts at administrator; registering it does not', () => {
    expect(hasPermission('developer', 'solution:sw:install')).toBe(true);
    expect(hasPermission('administrator', 'solution:sw:install')).toBe(true);
    expect(hasPermission('manager', 'solution:sw:install')).toBe(false);
    expect(hasPermission('operator', 'solution:sw:install')).toBe(false);
    expect(hasPermission('administrator', 'solution:package:register')).toBe(false);
  });

  it('manager operates solutions but cannot write or promote', () => {
    expect(hasPermission('manager', 'solution:operate')).toBe(true);
    expect(hasPermission('manager', 'solution:write')).toBe(false);
    expect(hasPermission('manager', 'solution:promote')).toBe(false);
    expect(hasPermission('manager', 'simulation:read')).toBe(false);
    expect(hasPermission('manager', 'fleet:manualTask')).toBe(true);
  });

  // Toggling is an operational act (ADR-068). It must match the server's
  // `require_override_write` so the screen is neither looser nor stricter than the server.
  it('fleet override starts at manager; operator cannot', () => {
    expect(hasPermission('manager', 'fleet:override')).toBe(true);
    expect(hasPermission('administrator', 'fleet:override')).toBe(true);
    expect(hasPermission('developer', 'fleet:override')).toBe(true);
    expect(hasPermission('operator', 'fleet:override')).toBe(false);
  });

  it('operator only reads solutions but can run manual fleet tasks and robot control', () => {
    expect(hasPermission('operator', 'solution:read')).toBe(true);
    expect(hasPermission('operator', 'solution:operate')).toBe(false);
    expect(hasPermission('operator', 'solution:write')).toBe(false);
    expect(hasPermission('operator', 'fleet:manualTask')).toBe(true);
    expect(hasPermission('operator', 'robot:manualControl')).toBe(true);
  });

  it('users:manage is administrator and above', () => {
    expect(hasPermission('developer', 'users:manage')).toBe(true);
    expect(hasPermission('administrator', 'users:manage')).toBe(true);
    expect(hasPermission('manager', 'users:manage')).toBe(false);
    expect(hasPermission('operator', 'users:manage')).toBe(false);
  });

  it('no role denies everything', () => {
    expect(hasPermission(undefined, 'fleet:read')).toBe(false);
  });

  it('canAccessView decides by the read permission', () => {
    expect(canAccessView('operator', 'fleet')).toBe(true);
    expect(canAccessView(undefined, 'fleet')).toBe(false);
  });
});
