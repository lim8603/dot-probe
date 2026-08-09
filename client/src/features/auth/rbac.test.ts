import { describe, expect, it } from 'vitest';
import { ROLE_LADDER } from './authTypes';
import { canAccessView, hasPermission, permissionsOf } from './rbac';

describe('rbac 매트릭스 (ui_spec §7.1)', () => {
  it('상위 등급은 하위 등급의 권한을 전부 포함한다 (#142)', () => {
    // 이 스위트에 없던 단언이고, 없었기 때문에 `solution:promote` 가
    // administrator 에만 붙어 사다리를 뒤집은 채로 통과하고 있었다.
    for (let i = 0; i + 1 < ROLE_LADDER.length; i += 1) {
      const higher = ROLE_LADDER[i];
      const lower = ROLE_LADDER[i + 1];
      for (const permission of permissionsOf(lower)) {
        expect(
          hasPermission(higher, permission),
          `${higher} 는 ${lower} 의 ${permission} 를 포함해야 한다`,
        ).toBe(true);
      }
    }
  });

  it('developer 는 전 권한 — 승격 포함 (#142 정정)', () => {
    for (const permission of permissionsOf('administrator')) {
      expect(hasPermission('developer', permission)).toBe(true);
    }
    expect(hasPermission('developer', 'solution:promote')).toBe(true);
  });

  it('developer/administrator 는 전체 권한', () => {
    for (const role of ['developer', 'administrator'] as const) {
      expect(hasPermission(role, 'solution:write')).toBe(true);
      expect(hasPermission(role, 'fleet:manualTask')).toBe(true);
      expect(hasPermission(role, 'robot:manualControl')).toBe(true);
      expect(hasPermission(role, 'simulation:read')).toBe(true);
    }
  });

  it('카탈로그 등록은 사다리 맨 위 한 칸 — administrator 도 못 한다 (#147)', () => {
    // 서버 `require_package_register` = `MIN_DEVELOPER` 와 마주 보는 단언이다.
    // 이 칸이 없던 동안 화면은 `solution:write` 로 판정해 **버튼은 보이고 요청은
    // 403** 이었다 — 포함관계에서 *"Admin 이 못 하는 것"* 은 두 번째 축이 아니라
    // 맨 위에만 있는 능력이다(Master #142).
    expect(hasPermission('developer', 'solution:package:register')).toBe(true);
    expect(hasPermission('administrator', 'solution:package:register')).toBe(false);
    expect(hasPermission('manager', 'solution:package:register')).toBe(false);
    expect(hasPermission('operator', 'solution:package:register')).toBe(false);
  });

  it('manager 는 솔루션 운영 가능하나 설정(write)·승격 불가', () => {
    expect(hasPermission('manager', 'solution:operate')).toBe(true);
    expect(hasPermission('manager', 'solution:write')).toBe(false);
    expect(hasPermission('manager', 'solution:promote')).toBe(false);
    expect(hasPermission('manager', 'simulation:read')).toBe(false);
    expect(hasPermission('manager', 'fleet:manualTask')).toBe(true);
  });

  it('operator 는 솔루션 조회만, 관제/주행 수동 조작은 가능', () => {
    expect(hasPermission('operator', 'solution:read')).toBe(true);
    expect(hasPermission('operator', 'solution:operate')).toBe(false);
    expect(hasPermission('operator', 'solution:write')).toBe(false);
    expect(hasPermission('operator', 'fleet:manualTask')).toBe(true);
    expect(hasPermission('operator', 'robot:manualControl')).toBe(true);
  });

  it('users:manage 는 administrator 등급 이상 (IA-Q1)', () => {
    expect(hasPermission('developer', 'users:manage')).toBe(true);
    expect(hasPermission('administrator', 'users:manage')).toBe(true);
    expect(hasPermission('manager', 'users:manage')).toBe(false);
    expect(hasPermission('operator', 'users:manage')).toBe(false);
  });

  it('역할이 없으면 모두 거부', () => {
    expect(hasPermission(undefined, 'fleet:read')).toBe(false);
  });

  it('canAccessView 는 read 권한으로 판정', () => {
    expect(canAccessView('operator', 'fleet')).toBe(true);
    expect(canAccessView(undefined, 'fleet')).toBe(false);
  });
});
