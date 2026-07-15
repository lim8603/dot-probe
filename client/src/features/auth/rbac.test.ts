import { describe, expect, it } from 'vitest';
import { canAccessView, hasPermission } from './rbac';

describe('rbac 매트릭스 (ui_spec §7.1)', () => {
  it('developer/administrator 는 전체 권한', () => {
    for (const role of ['developer', 'administrator'] as const) {
      expect(hasPermission(role, 'solution:write')).toBe(true);
      expect(hasPermission(role, 'fleet:manualTask')).toBe(true);
      expect(hasPermission(role, 'robot:manualControl')).toBe(true);
    }
  });

  it('manager 는 솔루션 운영 가능하나 설정(write) 불가', () => {
    expect(hasPermission('manager', 'solution:operate')).toBe(true);
    expect(hasPermission('manager', 'solution:write')).toBe(false);
    expect(hasPermission('manager', 'fleet:manualTask')).toBe(true);
  });

  it('operator 는 솔루션 조회만, 관제/주행 수동 조작은 가능', () => {
    expect(hasPermission('operator', 'solution:read')).toBe(true);
    expect(hasPermission('operator', 'solution:operate')).toBe(false);
    expect(hasPermission('operator', 'solution:write')).toBe(false);
    expect(hasPermission('operator', 'fleet:manualTask')).toBe(true);
    expect(hasPermission('operator', 'robot:manualControl')).toBe(true);
  });

  it('users:manage 는 developer/administrator 만 (IA-Q1)', () => {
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
