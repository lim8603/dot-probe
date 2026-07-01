import { AppBar, Box, IconButton, Toolbar, Typography } from '@mui/material';
import { Menu as MenuIcon } from '@mui/icons-material';
import { useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../../app/hooks';
import { sidebarToggled } from '../../features/ui/uiSlice';
import LanguageSwitcher from '../LanguageSwitcher';
import ColorModeToggle from '../../features/ui/ColorModeToggle';
import UserMenu from './UserMenu';

/** 상단 앱바 (ui_spec §2.2) — 로고/제목, 모바일 메뉴, 언어·테마·사용자 컨트롤. */
export default function AppTopBar() {
  const { t } = useTranslation();
  const theme = useTheme();
  const dispatch = useAppDispatch();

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
        <Typography variant="h6" noWrap>
          {t('app.title')}
        </Typography>
        <Box sx={{ flexGrow: 1 }} />
        <LanguageSwitcher />
        <ColorModeToggle />
        <UserMenu />
      </Toolbar>
    </AppBar>
  );
}
