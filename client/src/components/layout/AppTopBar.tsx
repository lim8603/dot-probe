import { AppBar, Badge, Box, IconButton, Stack, Toolbar, Tooltip, Typography } from '@mui/material';
import { Menu as MenuIcon, NotificationsNone as BellIcon } from '../icons';
import { useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { feedFilterChanged, statusFilterToggled } from '../../features/fleet/fleetSlice';
import { opsPanelCollapseToggled, sidebarToggled } from '../../features/ui/uiSlice';
import BrandMark from '../BrandMark';
import LanguageSwitcher from '../LanguageSwitcher';
import ColorModeToggle from '../../features/ui/ColorModeToggle';
import UserMenu from './UserMenu';
import { fs } from '../../theme/tokens';

/**
 * 상단 앱바 (ui_spec §2.2) — 브랜드, 모바일 메뉴, 알림·언어·테마·사용자 컨트롤.
 *
 * 브랜드는 **마크 + `Probe` + `Fleet Console`** 이다(시안 `logoMark`/`logoText`/
 * `logoSub`). 전에는 `app.title` 한 줄("Probe 관제")이었는데, 그러면 기준정보
 * 화면에서도 앱바가 "관제"라고 말해 SideNav 의 관제 항목과 충돌한다 — 제품
 * 이름이 화면 이름처럼 읽히는 자리였다.
 */
export default function AppTopBar() {
  const { t } = useTranslation();
  const theme = useTheme();
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  // 관제 활성 알람 수 — 소켓은 관제 화면에서만 열리므로 연결된 동안만 센다(끊긴 뒤의 스냅샷은 사실이 아니다).
  const alarms = useAppSelector((s) =>
    s.fleet.connectionStatus === 'connected' ? s.fleet.alarms.length : 0,
  );
  const opsPanelCollapsed = useAppSelector((s) => s.ui.opsPanelCollapsed);

  // 벨 = 운영 현황의 알람 탭 「활성」으로 간다.
  const openAlarms = () => {
    dispatch(feedFilterChanged('alarm'));
    dispatch(statusFilterToggled('active'));
    if (opsPanelCollapsed) dispatch(opsPanelCollapseToggled());
    void navigate('/fleet');
  };

  return (
    <AppBar position="fixed" color="default" sx={{ zIndex: theme.zIndex.drawer + 1 }}>
      <Toolbar variant="dense" sx={{ gap: 1 }}>
        <IconButton
          edge="start"
          color="inherit"
          onClick={() => dispatch(sidebarToggled())}
          sx={{ display: { md: 'none' } }}
          aria-label="menu"
        >
          <MenuIcon />
        </IconButton>
        <Stack direction="row" alignItems="center" spacing={1.75}>
          <BrandMark size={26} />
          <Stack direction="row" alignItems="baseline" spacing={1.1}>
            <Typography noWrap sx={{ fontSize: fs.pageTitle, fontWeight: 700, letterSpacing: '.01em' }}>
              {t('app.brand')}
            </Typography>
            <Typography
              noWrap
              sx={{ fontSize: fs.label, fontWeight: 500, color: 'probe.textFaint', display: { xs: 'none', sm: 'block' } }}
            >
              {t('app.brandSub')}
            </Typography>
          </Stack>
        </Stack>
        <Box sx={{ flexGrow: 1 }} />
        {/* 오른쪽 순서 = 테마 → 알림 → 언어 → 사용자(시안 `AppShell`). */}
        <ColorModeToggle />
        <Tooltip title={t('app.alarms')}>
          <IconButton aria-label={t('app.alarms')} onClick={openAlarms} data-testid="appbar-alarms">
            <Badge badgeContent={alarms} color="error">
              <BellIcon fontSize="small" />
            </Badge>
          </IconButton>
        </Tooltip>
        <LanguageSwitcher />
        <UserMenu />
      </Toolbar>
    </AppBar>
  );
}
