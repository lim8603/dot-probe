import {
  Box,
  Divider,
  Drawer,
  IconButton,
  List,
  ListItemButton,
  ListItemIcon,
  ListItemText,
  ListSubheader,
  Stack,
  Toolbar,
  Tooltip,
  useMediaQuery,
  useTheme,
} from '@mui/material';
import {
  ArrowBack as BackIcon,
  ArrowForward as ForwardIcon,
  Settings as SettingsIcon,
  ViewSidebar as SidebarToggleIcon,
} from '../icons';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink, useLocation } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { navCollapseToggled, sidebarSet } from '../../features/ui/uiSlice';
import { hasPermission } from '../../features/auth/rbac';
import { NAV_SECTIONS } from './navConfig';
import { useViewHistory } from './useViewHistory';

export const DRAWER_WIDTH = 220;
/** 접힌 폭 — 아이콘(24) + 좌우 여백. 시안 64px. */
export const DRAWER_WIDTH_COLLAPSED = 64;

/**
 * 사이드 네비게이션 — 4섹션 고정 트리 (ui_spec §2.1/§2.2, ia_map §3).
 * 섹션 헤더 = 비클릭 라벨, 항목은 역할별로 접근 가능한 것만 표시.
 * 데스크톱(md+): 상시 Drawer(접기 가능). 모바일(<md): sidebarOpen 임시 Drawer.
 */
export default function SideNav() {
  const { t } = useTranslation();
  const location = useLocation();
  const dispatch = useAppDispatch();
  const role = useAppSelector((s) => s.auth.user?.role);
  const open = useAppSelector((s) => s.ui.sidebarOpen);
  const navCollapsed = useAppSelector((s) => s.ui.navCollapsed);
  const theme = useTheme();
  const isDesktop = useMediaQuery(theme.breakpoints.up('md'));
  const history = useViewHistory();

  /** 현재 경로와 가장 길게 일치하는 항목만 선택 표시 (`/solutions` vs `/solutions/compare`). */
  const selectedPath = [...NAV_SECTIONS.flatMap((s) => s.items).map((i) => i.path), '/settings']
    .filter((p) => location.pathname === p || location.pathname.startsWith(`${p}/`))
    .sort((a, b) => b.length - a.length)[0];

  /**
   * 임시 Drawer(모바일)는 접기가 뜻이 없다 — 폭을 줄이는 게 아니라 통째로 닫는다.
   * 그래서 접힘 여부를 렌더 인자로 받아 데스크톱에서만 켠다.
   */
  const renderContent = (collapsed: boolean) => (
    <>
      <Toolbar variant="dense" />
      {/* 내비 하단 바 — 접기 토글 + 뒤로/앞으로 (시안 `navFooter`) */}
      <Stack
        direction="row"
        alignItems="center"
        spacing={0.5}
        sx={{
          height: 48,
          px: collapsed ? 0 : 1.25,
          justifyContent: collapsed ? 'center' : 'flex-start',
          borderBottom: '1px solid',
          borderColor: 'divider',
          flex: 'none',
        }}
      >
        <Tooltip title={collapsed ? t('nav.expand') : t('nav.collapse')}>
          <IconButton
            size="small"
            onClick={() => dispatch(navCollapseToggled())}
            aria-label={collapsed ? t('nav.expand') : t('nav.collapse')}
            aria-expanded={!collapsed}
          >
            <SidebarToggleIcon fontSize="small" />
          </IconButton>
        </Tooltip>
        {/* 접히면 화살표는 숨긴다 — 64px 에 셋을 밀어 넣으면 셋 다 못 누른다. */}
        {!collapsed && (
          <>
            <Tooltip title={t('nav.back')}>
              <span>
                <IconButton
                  size="small"
                  disabled={!history.canGoBack}
                  onClick={history.goBack}
                  aria-label={t('nav.back')}
                >
                  <BackIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
            <Tooltip title={t('nav.forward')}>
              <span>
                <IconButton
                  size="small"
                  disabled={!history.canGoForward}
                  onClick={history.goForward}
                  aria-label={t('nav.forward')}
                >
                  <ForwardIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
          </>
        )}
      </Stack>

      <Box sx={{ flex: 1, overflowY: 'auto', overflowX: 'hidden' }}>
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
                // 접힘 상태에선 섹션 라벨이 잘려 의미 없는 글자 조각이 된다.
                collapsed ? undefined : (
                  // 4섹션 19항목은 낮은 해상도에서 넘친다. 헤더는 sticky 로 남고
                  // 항목만 흐르게 한다 — 통째로 스크롤되면 마지막 섹션이 시야
                  // 밖으로 밀리고 지금 어디를 보는지도 사라진다(시안 §3).
                  <ListSubheader component="div" sx={{ lineHeight: '32px' }}>
                    {t(`nav.section.${section.key}`)}
                  </ListSubheader>
                )
              }
              sx={collapsed ? { pt: 1 } : undefined}
            >
              {items.map(({ key, path, Icon }) => (
                <NavRow
                  key={path}
                  to={path}
                  label={t(`nav.${key}`)}
                  section={t(`nav.section.${section.key}`)}
                  Icon={Icon}
                  selected={path === selectedPath}
                  collapsed={collapsed}
                  onNavigate={() => dispatch(sidebarSet(false))}
                />
              ))}
            </List>
          );
        })}
        {/* 설정 — IA 3섹션 밖의 공통 항목(개인 설정)이라 트리 하단에 분리 배치. */}
        <Divider />
        <List dense>
          <NavRow
            to="/settings"
            label={t('nav.settings')}
            Icon={SettingsIcon}
            selected={selectedPath === '/settings'}
            collapsed={collapsed}
            onNavigate={() => dispatch(sidebarSet(false))}
          />
        </List>
      </Box>
    </>
  );

  const desktopWidth = navCollapsed ? DRAWER_WIDTH_COLLAPSED : DRAWER_WIDTH;

  return (
    <Box component="nav" sx={{ width: { md: desktopWidth }, flexShrink: { md: 0 } }}>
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
          '& .MuiDrawer-paper': {
            width: DRAWER_WIDTH,
            boxSizing: 'border-box',
            display: 'flex',
            flexDirection: 'column',
          },
        }}
      >
        {renderContent(false)}
      </Drawer>
      {/* 데스크톱 — 상시 Drawer. `data-nav` 는 테스트 훅이다: 모바일 Drawer 가
          `keepMounted` 로 DOM 에 남아 있어 문서 전역으로 세면 그쪽이 잡힌다. */}
      <Drawer
        variant="permanent"
        open
        data-nav="desktop"
        sx={{
          display: { xs: 'none', md: 'block' },
          '& .MuiDrawer-paper': {
            width: desktopWidth,
            boxSizing: 'border-box',
            overflowX: 'hidden',
            display: 'flex',
            flexDirection: 'column',
            transition: theme.transitions.create('width', {
              duration: theme.transitions.duration.shortest,
            }),
          },
        }}
      >
        {renderContent(navCollapsed)}
      </Drawer>
    </Box>
  );
}

/**
 * 내비 항목 한 줄. 접히면 라벨을 지우고 **툴팁으로 옮긴다** — 아이콘만 남기고
 * 이름을 아예 없애면 자주 안 쓰는 항목을 아이콘만으로 식별해야 한다.
 *
 * 접힘 툴팁은 **섹션 이름을 함께** 얹는다(시안): 접히면 `ListSubheader` 가
 * 사라져 항목이 어느 섹션 것인지 알 방법이 툴팁뿐이다. 라벨이 혼자 서도록
 * 지은 것(#137)과 별개 문제 — 그쪽은 "무엇인지", 이쪽은 "어디 것인지"다.
 */
function NavRow({
  to,
  label,
  section,
  Icon,
  selected,
  collapsed,
  onNavigate,
}: {
  to: string;
  label: string;
  /** 접힘 툴팁 머리에 얹을 섹션 이름. 섹션 밖 항목(설정)은 생략. */
  section?: string;
  Icon: React.ElementType;
  selected: boolean;
  collapsed: boolean;
  onNavigate: () => void;
}) {
  const row = (
    <ListItemButton
      component={RouterLink}
      to={to}
      selected={selected}
      onClick={onNavigate}
      // 툴팁 제목이 문자열이 아니면 MUI 가 `aria-label` 을 대신 붙여 주지 않는다
      // — 접힌 줄은 보이는 글자가 없으므로 이름을 직접 준다.
      aria-label={collapsed ? label : undefined}
      sx={collapsed ? { justifyContent: 'center', px: 1 } : undefined}
    >
      <ListItemIcon sx={{ minWidth: collapsed ? 0 : 40 }}>
        {/* 시안 18px — MUI `small` 은 20px 이라 약간 크다 (대응표 §8). */}
        <Icon sx={{ fontSize: 18 }} />
      </ListItemIcon>
      {!collapsed && <ListItemText primary={label} />}
    </ListItemButton>
  );
  return collapsed ? (
    <Tooltip
      title={
        <>
          {section && (
            <Box
              sx={{
                fontSize: 10,
                fontWeight: 700,
                letterSpacing: '.05em',
                lineHeight: 1.4,
                opacity: 0.74,
              }}
            >
              {section}
            </Box>
          )}
          <Box sx={{ fontSize: 12.5, fontWeight: 600, lineHeight: 1.4 }}>{label}</Box>
        </>
      }
      placement="right"
      arrow
    >
      {row}
    </Tooltip>
  ) : (
    row
  );
}
