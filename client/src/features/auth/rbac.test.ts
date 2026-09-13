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

  it('맨 위 칸 둘 — 카탈로그 등록과 강제 종료는 administrator 도 못 한다 (#147)', () => {
    // 등록은 서버 `require_package_register` = `MIN_DEVELOPER` 와 마주 본다.
    // 이 칸이 없던 동안 화면은 `solution:write` 로 판정해 **버튼은 보이고 요청은
    // 403** 이었다 — 포함관계에서 *"Admin 이 못 하는 것"* 은 두 번째 축이 아니라
    // 맨 위에만 있는 능력이다(Master #142).
    //
    // 강제 종료는 **안전 질의를 건너뛰는** 유일한 조작이다(Master #147). 서버
    // 계약은 B46 이 서야 생기므로 지금은 화면 게이트뿐이고, 그래서 더욱 여기서
    // 단언한다 — 계약이 붙을 때 이 표가 이미 답을 들고 있어야 한다.
    for (const permission of ['solution:package:register', 'solution:forceStop'] as const) {
      expect(hasPermission('developer', permission), permission).toBe(true);
      expect(hasPermission('administrator', permission), permission).toBe(false);
      expect(hasPermission('manager', permission), permission).toBe(false);
      expect(hasPermission('operator', permission), permission).toBe(false);
    }
  });

  it('manager 는 솔루션 운영 가능하나 설정(write)·승격 불가', () => {
    expect(hasPermission('manager', 'solution:operate')).toBe(true);
    expect(hasPermission('manager', 'solution:write')).toBe(false);
    expect(hasPermission('manager', 'solution:promote')).toBe(false);
    expect(hasPermission('manager', 'simulation:read')).toBe(false);
    expect(hasPermission('manager', 'fleet:manualTask')).toBe(true);
  });

  // 끄고 켜는 것은 운영 행위다 (ADR-068 결정 5ⓑ) — 서버 `require_override_write`
  // 와 같은 등급이어야 화면이 서버보다 느슨하거나 엄하지 않다.
  it('관제 오버라이드는 manager 부터 — operator 는 못 한다', () => {
    expect(hasPermission('manager', 'fleet:override')).toBe(true);
    expect(hasPermission('administrator', 'fleet:override')).toBe(true);
    expect(hasPermission('developer', 'fleet:override')).toBe(true);
    expect(hasPermission('operator', 'fleet:override')).toBe(false);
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
