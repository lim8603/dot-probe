import { useAppSelector } from '../../app/hooks';
import { hasPermission, type Permission } from './rbac';

/** Whether the current user's role has a given permission. */
export function usePermission(permission: Permission): boolean {
  const role = useAppSelector((s) => s.auth.user?.role);
  return hasPermission(role, permission);
}
