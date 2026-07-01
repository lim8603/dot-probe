import {
  Box,
  Drawer,
  List,
  ListItemButton,
  ListItemIcon,
  ListItemText,
  Toolbar,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink, useLocation } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { sidebarSet } from '../../features/ui/uiSlice';
import { hasPermission } from '../../features/auth/rbac';
import { NAV_ITEMS } from './navConfig';

export const DRAWER_WIDTH = 220;

/**
 * 사이드 네비게이션 (ui_spec §2.2). 역할별로 접근 가능한 항목만 표시.
 * 데스크톱(md+): 상시 Drawer. 모바일(<md): sidebarOpen 으로 토글되는 임시 Drawer.
 */
export default function SideNav() {
  const { t } = useTranslation();
  const location = useLocation();
  const dispatch = useAppDispatch();
  const role = useAppSelector((s) => s.auth.user?.role);
  const open = useAppSelector((s) => s.ui.sidebarOpen);

  const items = NAV_ITEMS.filter((item) => !item.permission || hasPermission(role, item.permission));

  const content = (
    <>
      <Toolbar variant="dense" />
      <List>
        {items.map(({ key, path, Icon }) => (
          <ListItemButton
            key={path}
            component={RouterLink}
            to={path}
            selected={location.pathname.startsWith(path)}
            onClick={() => dispatch(sidebarSet(false))}
          >
            <ListItemIcon sx={{ minWidth: 40 }}>
              <Icon fontSize="small" />
            </ListItemIcon>
            <ListItemText primary={t(`nav.${key}`)} />
          </ListItemButton>
        ))}
      </List>
    </>
  );

  return (
    <Box component="nav" sx={{ width: { md: DRAWER_WIDTH }, flexShrink: { md: 0 } }}>
      {/* 모바일 — 임시 Drawer */}
      <Drawer
        variant="temporary"
        open={open}
        onClose={() => dispatch(sidebarSet(false))}
        ModalProps={{ keepMounted: true }}
        sx={{
          display: { xs: 'block', md: 'none' },
          '& .MuiDrawer-paper': { width: DRAWER_WIDTH, boxSizing: 'border-box' },
        }}
      >
        {content}
      </Drawer>
      {/* 데스크톱 — 상시 Drawer */}
      <Drawer
        variant="permanent"
        open
        sx={{
          display: { xs: 'none', md: 'block' },
          '& .MuiDrawer-paper': { width: DRAWER_WIDTH, boxSizing: 'border-box' },
        }}
      >
        {content}
      </Drawer>
    </Box>
  );
}
