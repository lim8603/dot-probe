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
    // 셸은 **뷰포트에 고정**하고 긴 내용은 아울렛 안에서 스크롤한다(`min-height`
    // 아님). min 으로 두면 셸 전체가 내용을 따라 자라는데, 그러면 "height:
    // 100%" 로 뷰포트에 맞추려는 화면(관제)이 기준을 잃는다 — 되감기 피드가
    // 길어지자 맵이 피드 높이(수천 px)만큼 늘어나며 화면이 통째로 커졌다(#119
    // Master 실측). 부수 효과로 상태바·브레드크럼이 스크롤에도 항상 보인다.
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
            <Outlet />
          </Box>
        </Box>
      </Box>
      {/* 상태바는 셸 전폭 — 메뉴 아래까지 깐다(TASK-189 A10). */}
      <StatusBar />
    </Box>
  );
}
