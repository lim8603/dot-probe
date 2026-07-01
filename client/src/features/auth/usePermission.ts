import { useAppSelector } from '../../app/hooks';
import { hasPermission, type Permission } from './rbac';

/** 현재 사용자 역할이 특정 권한을 가지는지 (ui_spec §7.1). */
export function usePermission(permission: Permission): boolean {
  const role = useAppSelector((s) => s.auth.user?.role);
  return hasPermission(role, permission);
}
