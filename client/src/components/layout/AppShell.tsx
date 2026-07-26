import { Box, Toolbar } from '@mui/material';
import { Navigate, Outlet, useLocation } from 'react-router-dom';
import { useAppSelector } from '../../app/hooks';
import AppTopBar from './AppTopBar';
import Breadcrumb from './Breadcrumb';
import SideNav, { DRAWER_WIDTH, DRAWER_WIDTH_COLLAPSED } from './SideNav';
import StatusBar from './StatusBar';

/**
 * 앱 셸 레이아웃 (ui_spec §2.1, §2.2) — AppBar + SideNav + 브레드크럼 + Main + StatusBar.
 * 셸 전체가 인증 뒤에 있으며, 세부 권한은 각 라우트의 ProtectedRoute 가 담당한다.
 */
export default function AppShell() {
  const status = useAppSelector((s) => s.auth.status);
  const navCollapsed = useAppSelector((s) => s.ui.navCollapsed);
  const location = useLocation();

  if (status !== 'authenticated') {
    return <Navigate to="/login" state={{ from: location }} replace />;
  }

  const navWidth = navCollapsed ? DRAWER_WIDTH_COLLAPSED : DRAWER_WIDTH;

  return (
    <Box sx={{ display: 'flex', minHeight: '100vh' }}>
      <AppTopBar />
      <SideNav />
      <Box
        component="main"
        sx={{
          flexGrow: 1,
          width: { md: `calc(100% - ${navWidth}px)` },
          display: 'flex',
          flexDirection: 'column',
          minHeight: '100vh',
        }}
      >
        <Toolbar variant="dense" />
        <Breadcrumb />
        <Box sx={{ flexGrow: 1, minHeight: 0 }}>
          <Outlet />
        </Box>
        <StatusBar />
      </Box>
    </Box>
  );
}
