import { Suspense } from 'react';
import { Box, Button, Toolbar } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Link, Navigate, Outlet, useLocation } from 'react-router-dom';
import { useAppSelector } from '../../app/hooks';
import ErrorBoundary from '../ErrorBoundary';
import AppTopBar from './AppTopBar';
import Breadcrumb from './Breadcrumb';
import { isFullScreenPath } from './navConfig';
import SideNav, { DRAWER_WIDTH, DRAWER_WIDTH_COLLAPSED } from './SideNav';
import StatusBar from './StatusBar';

/**
 * App shell layout: app bar, SideNav, breadcrumb, main outlet and status bar; a full-screen editor
 * gets the window alone (see `isFullScreenPath`). The whole shell sits behind login; per-route
 * permissions are left to each route's ProtectedRoute. A screen that fails leaves the shell standing, so
 * the monitor stays one click away.
 */
export default function AppShell() {
  const { t } = useTranslation();
  const status = useAppSelector((s) => s.auth.status);
  const navCollapsed = useAppSelector((s) => s.ui.navCollapsed);
  const location = useLocation();

  if (status !== 'authenticated') {
    return <Navigate to="/login" state={{ from: location }} replace />;
  }

  if (isFullScreenPath(location.pathname)) {
    return (
      <Box component="main" sx={{ height: '100vh', overflow: 'hidden' }}>
        <ErrorBoundary
          inset
          place={location.pathname}
          exit={
            <Button component={Link} to="/fleet">
              {t('error.toMonitor')}
            </Button>
          }
        >
          <Suspense fallback={null}>
            <Outlet />
          </Suspense>
        </ErrorBoundary>
      </Box>
    );
  }

  const navWidth = navCollapsed ? DRAWER_WIDTH_COLLAPSED : DRAWER_WIDTH;

  return (
    // The shell is **fixed to the viewport** and long content scrolls inside the outlet (not
    // `min-height`). With a min-height the whole shell grows with its content, and screens that fit
    // the viewport with "height: 100%" (fleet monitoring) lose their reference: a long rewind feed
    // once stretched the map to the feed's height, thousands of px. As a side effect the status bar
    // and breadcrumb stay visible while scrolling.
    <Box sx={{ display: 'flex', flexDirection: 'column', height: '100vh' }}>
      <Box sx={{ display: 'flex', flex: 1, minHeight: 0 }}>
        <AppTopBar />
        <SideNav />
        <Box
          component="main"
          sx={{
            flexGrow: 1,
            width: { md: `calc(100% - ${navWidth}px)` },
            display: 'flex',
            flexDirection: 'column',
            minHeight: 0,
          }}
        >
          <Toolbar variant="dense" />
          <Breadcrumb />
          <Box sx={{ flexGrow: 1, minHeight: 0, overflow: 'auto' }}>
            {/* A screen still being fetched leaves its place empty; the shell stays. */}
            <ErrorBoundary inset place={location.pathname}>
              <Suspense fallback={null}>
                <Outlet />
              </Suspense>
            </ErrorBoundary>
          </Box>
        </Box>
      </Box>
      {/* The status bar spans the full shell width, under the menu too. */}
      <StatusBar />
    </Box>
  );
}
