import {
  Box,
  Divider,
  Drawer,
  List,
  ListItemButton,
  ListItemIcon,
  ListItemText,
  ListSubheader,
  Toolbar,
  useMediaQuery,
  useTheme,
} from '@mui/material';
import { Settings as SettingsIcon } from '@mui/icons-material';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink, useLocation } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { sidebarSet } from '../../features/ui/uiSlice';
import { hasPermission } from '../../features/auth/rbac';
import { NAV_SECTIONS } from './navConfig';

export const DRAWER_WIDTH = 220;

/**
 * 사이드 네비게이션 — 3섹션 고정 트리 (ui_spec §2.1/§2.2, ia_map §3).
 * 섹션 헤더 = 비클릭 라벨, 항목은 역할별로 접근 가능한 것만 표시.
 * 데스크톱(md+): 상시 Drawer. 모바일(<md): sidebarOpen 으로 토글되는 임시 Drawer.
 */
export default function SideNav() {
  const { t } = useTranslation();
  const location = useLocation();
  const dispatch = useAppDispatch();
  const role = useAppSelector((s) => s.auth.user?.role);
  const open = useAppSelector((s) => s.ui.sidebarOpen);
  const theme = useTheme();
  const isDesktop = useMediaQuery(theme.breakpoints.up('md'));

  /** 현재 경로와 가장 길게 일치하는 항목만 선택 표시 (`/solutions` vs `/solutions/compare`). */
  const selectedPath = [...NAV_SECTIONS.flatMap((s) => s.items).map((i) => i.path), '/settings']
    .filter((p) => location.pathname === p || location.pathname.startsWith(`${p}/`))
    .sort((a, b) => b.length - a.length)[0];

  const content = (
    <>
      <Toolbar variant="dense" />
      {NAV_SECTIONS.map((section) => {
        const items = section.items.filter(
          (item) => !item.permission || hasPermission(role, item.permission),
        );
        if (items.length === 0) return null;
        return (
          <List
            key={section.key}
            dense
            subheader={
              <ListSubheader component="div" disableSticky sx={{ lineHeight: '32px' }}>
                {t(`nav.section.${section.key}`)}
              </ListSubheader>
            }
          >
            {items.map(({ key, path, Icon }) => (
              <ListItemButton
                key={path}
                component={RouterLink}
                to={path}
                selected={path === selectedPath}
                onClick={() => dispatch(sidebarSet(false))}
              >
                <ListItemIcon sx={{ minWidth: 40 }}>
                  <Icon fontSize="small" />
                </ListItemIcon>
                <ListItemText primary={t(`nav.${key}`)} />
              </ListItemButton>
            ))}
          </List>
        );
      })}
      {/* 설정 — IA 3섹션 밖의 공통 항목(개인 설정)이라 트리 하단에 분리 배치. */}
      <Divider />
      <List dense>
        <ListItemButton
          component={RouterLink}
          to="/settings"
          selected={selectedPath === '/settings'}
          onClick={() => dispatch(sidebarSet(false))}
        >
          <ListItemIcon sx={{ minWidth: 40 }}>
            <SettingsIcon fontSize="small" />
          </ListItemIcon>
          <ListItemText primary={t('nav.settings')} />
        </ListItemButton>
      </List>
    </>
  );

  return (
    <Box component="nav" sx={{ width: { md: DRAWER_WIDTH }, flexShrink: { md: 0 } }}>
      {/* 모바일 — 임시 Drawer. 데스크톱에선 Modal 자체를 닫는다: CSS 로만 숨기면
          열린(안 보이는) Modal 이 #root 에 aria-hidden 을 걸어 접근성 트리
          전체가 가려진다 (TASK-058B E2E 에서 발견된 버그의 근본 차단). */}
      <Drawer
        variant="temporary"
        open={open && !isDesktop}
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
