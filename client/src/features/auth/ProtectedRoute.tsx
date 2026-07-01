import type { ReactNode } from 'react';
import { Box, Typography } from '@mui/material';
import { Navigate, useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { useAppSelector } from '../../app/hooks';
import { hasPermission, type Permission } from './rbac';

interface ProtectedRouteProps {
  children: ReactNode;
  /** 요구 권한 — 미지정 시 인증만 확인. */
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
 * 인증/권한 가드 (ui_spec §7.1).
 * - 미인증 → /login 리다이렉트(원래 위치를 state.from 으로 보존)
 * - 권한 부족 → Forbidden 표시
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
