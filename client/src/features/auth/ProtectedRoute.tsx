import type { ReactNode } from 'react';
import { Box, Typography } from '@mui/material';
import { Navigate, useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { useAppSelector } from '../../app/hooks';
import { hasPermission, type Permission } from './rbac';

interface ProtectedRouteProps {
  children: ReactNode;
  /** Required permission; when omitted only authentication is checked. */
  permission?: Permission;
}

function Forbidden() {
  const { t } = useTranslation('auth');
  return (
    <Box sx={{ height: '100%', display: 'flex', alignItems: 'center', justifyContent: 'center', p: 4 }}>
      <Typography color="text.secondary">{t('forbidden')}</Typography>
    </Box>
  );
}

/**
 * Authentication and permission guard.
 * - Not signed in: redirects to /login, keeping the original location in `state.from`.
 * - Missing permission: shows Forbidden.
 */
export default function ProtectedRoute({ children, permission }: ProtectedRouteProps) {
  const status = useAppSelector((s) => s.auth.status);
  const role = useAppSelector((s) => s.auth.user?.role);
  const location = useLocation();

  if (status !== 'authenticated') {
    return <Navigate to="/login" state={{ from: location }} replace />;
  }
  if (permission && !hasPermission(role, permission)) {
    return <Forbidden />;
  }
  return <>{children}</>;
}
