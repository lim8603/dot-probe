import { AppBar, Badge, Box, IconButton, Stack, Toolbar, Tooltip, Typography } from '@mui/material';
import { Menu as MenuIcon, NotificationsNone as BellIcon } from '../icons';
import { useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { sidebarToggled } from '../../features/ui/uiSlice';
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
  const alerts = useAppSelector((s) => s.ui.notifications.length);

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
        {/* 알림 — 목록 패널은 후속. 지금은 미확인 건수를 배지로만 노출한다
            (숨겨 두면 토스트가 사라진 뒤 알림이 있었다는 사실 자체가 남지 않는다). */}
        <Tooltip title={t('app.notifications')}>
          <IconButton aria-label={t('app.notifications')}>
            <Badge badgeContent={alerts} color="error">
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
