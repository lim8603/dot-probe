import { useCallback, useEffect, useMemo, useRef } from 'react';
import {
  Box,
  ButtonBase,
  Collapse,
  Drawer,
  IconButton,
  List,
  ListItem,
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
  ExpandMore as ExpandIcon,
  ViewSidebar as SidebarToggleIcon,
} from '../icons';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink, useLocation } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import {
  navCollapseToggled,
  navSectionsClosedSet,
  sidebarSet,
} from '../../features/ui/uiSlice';
import { NAV_SECTIONS, navItemsFor, navSectionsFoldedFor } from './navConfig';
import { useViewHistory } from './useViewHistory';
import { STATUS_BAR_HEIGHT } from './StatusBar';
import { fs } from '../../theme/tokens';

export const DRAWER_WIDTH = 240;
/** Collapsed width: the icon (24) plus side padding. */
export const DRAWER_WIDTH_COLLAPSED = 64;

/**
 * Side navigation: a fixed tree of five sections. A section header folds its section; only the
 * items the role can access are shown. Desktop (md+): a permanent, collapsible Drawer. Mobile
 * (<md): a temporary Drawer driven by `sidebarOpen`.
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

  /**
   * Only the item with the longest match on the current path is selected, when one item's path
   * starts with another's (`/solutions` vs `/solutions/compare`, hidden or not).
   */
  const selectedPath = NAV_SECTIONS.flatMap((s) => s.items)
    .map((i) => i.path)
    .filter((p) => location.pathname === p || location.pathname.startsWith(`${p}/`))
    .sort((a, b) => b.length - a.length)[0];

  // Opening a page opens its section, so the selected row is never folded away out of sight. Only on
  // a new page: folding the section of the page in view afterwards is the user's choice.
  // Kept by role: people of several share one PC, and what one folds says nothing about another.
  const chosen = useAppSelector((s) => (role ? s.ui.navSectionsClosed[role] : undefined));
  const closedSections = useMemo<string[]>(() => chosen ?? navSectionsFoldedFor(role), [chosen, role]);
  const setClosed = useCallback(
    (closed: string[]) => {
      if (role) dispatch(navSectionsClosedSet({ role, closed }));
    },
    [role, dispatch],
  );
  const currentSection = NAV_SECTIONS.find((s) => s.items.some((i) => i.path === selectedPath))?.key;
  const openedForPath = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (openedForPath.current === selectedPath) return;
    openedForPath.current = selectedPath;
    if (currentSection && closedSections.includes(currentSection)) {
      setClosed(closedSections.filter((key) => key !== currentSection));
    }
  }, [selectedPath, currentSection, closedSections, setClosed]);

  /**
   * Collapsing means nothing for the temporary (mobile) Drawer: it closes entirely rather than
   * narrowing. So the collapsed flag is a render argument, turned on only on desktop.
   */
  const renderContent = (collapsed: boolean) => (
    <>
      <Toolbar variant="dense" />
      {/* Nav footer bar: collapse toggle plus back/forward. */}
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
            onClick={() => dispatch(navCollapseToggled())}
            aria-label={collapsed ? t('nav.expand') : t('nav.collapse')}
            aria-expanded={!collapsed}
          >
            <SidebarToggleIcon fontSize="small" />
          </IconButton>
        </Tooltip>
        {/* Collapsed, the arrows hide: three buttons squeezed into 64px leaves none of them clickable. */}
        {!collapsed && (
          <>
            <Tooltip title={t('nav.back')}>
              <span>
                <IconButton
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
          const items = navItemsFor(section, role);
          if (items.length === 0) return null;
          // Each link in its own item: a list holds only items, so a reader can count the section.
          const rows = items.map(({ key, path, Icon }) => (
            <ListItem key={path} disablePadding>
              <NavRow
                to={path}
                label={t(`nav.${key}`)}
                section={t(`nav.section.${section.key}`)}
                Icon={Icon}
                selected={path === selectedPath}
                collapsed={collapsed}
                onNavigate={() => dispatch(sidebarSet(false))}
              />
            </ListItem>
          ));
          // Collapsed to icons there are no headers, so every row shows whatever is folded.
          if (collapsed) {
            return (
              <List key={section.key} dense sx={{ pt: 1 }}>
                {rows}
              </List>
            );
          }
          const open = !closedSections.includes(section.key);
          const listId = `nav-section-${section.key}`;
          return (
            <Box key={section.key} data-nav-section={section.key} sx={{ pb: 0.5 }}>
              {/*
               * Five sections and seventeen items do not fit a 720 px screen, so a header folds
               * its section and the choice is kept. Headers stay sticky and only the items scroll:
               * scrolling the whole list would push the last section out of view. The header sits
               * beside the list, not in it, as a list holds only its items.
               */}
              <ListSubheader component="div" disableGutters sx={{ lineHeight: 'normal', bgcolor: 'background.paper' }}>
                <ButtonBase
                  onClick={() => setClosed(open ? [...closedSections, section.key] : closedSections.filter((key) => key !== section.key))}
                  aria-expanded={open}
                  aria-controls={listId}
                  sx={{
                    width: '100%',
                    height: 28,
                    px: 2,
                    justifyContent: 'space-between',
                    fontSize: fs.tableHead,
                    fontWeight: 700,
                    letterSpacing: '.04em',
                    color: 'probe.textFaint',
                    '&:hover': { color: 'text.secondary' },
                    '&.Mui-focusVisible': { bgcolor: 'action.focus' },
                  }}
                >
                  {t(`nav.section.${section.key}`)}
                  <ExpandIcon
                    sx={{
                      fontSize: 16,
                      transform: open ? 'none' : 'rotate(-90deg)',
                      transition: (theme) => theme.transitions.create('transform', { duration: theme.transitions.duration.shortest }),
                    }}
                  />
                </ButtonBase>
              </ListSubheader>
              <Collapse in={open} timeout="auto" unmountOnExit id={listId}>
                <List dense disablePadding>
                  {rows}
                </List>
              </Collapse>
            </Box>
          );
        })}
      </Box>
    </>
  );

  const desktopWidth = navCollapsed ? DRAWER_WIDTH_COLLAPSED : DRAWER_WIDTH;

  return (
    <Box component="nav" sx={{ width: { md: desktopWidth }, flexShrink: { md: 0 } }}>
      {/*
       * Mobile: temporary Drawer. On desktop the Modal itself is closed; hiding it with CSS alone
       * leaves an open (invisible) Modal that sets aria-hidden on #root and hides the whole
       * accessibility tree.
       */}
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
      {/*
       * Desktop: permanent Drawer. `data-nav` is a test hook: the mobile Drawer stays in the DOM through
       * `keepMounted`, so a document-wide count would find that one.
       */}
      <Drawer
        variant="permanent"
        open
        data-nav="desktop"
        sx={{
          display: { xs: 'none', md: 'block' },
          '& .MuiDrawer-paper': {
            width: desktopWidth,
            // The status bar spans the full shell width; the drawer stops above it.
            height: `calc(100% - ${STATUS_BAR_HEIGHT}px)`,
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
 * One nav row. Collapsed, the label moves **into a tooltip**; dropping the name entirely would
 * leave rarely used items identifiable by icon alone.
 *
 * The collapsed tooltip **also carries the section name**: collapsing removes the
 * `ListSubheader`, so the tooltip is the only way to tell which section an item belongs to. That
 * is separate from labels that stand on their own: those say "what", this says "where".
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
  /** Section name shown at the head of the collapsed tooltip. */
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
      // MUI adds no `aria-label` when the tooltip title is not a string, and a collapsed row has no
      // visible text, so the name is given directly.
      aria-label={collapsed ? label : undefined}
      // Expanded rows are 32 px so the whole tree nearly fits a 900 px screen before any folding.
      sx={collapsed ? { justifyContent: 'center', px: 1 } : { minHeight: 32, py: 0 }}
    >
      <ListItemIcon sx={{ minWidth: collapsed ? 0 : 40 }}>
        {/* 18px; MUI `small` is 20px, slightly too big. */}
        <Icon sx={{ fontSize: 18 }} />
      </ListItemIcon>
      {!collapsed && <ListItemText primary={label} sx={{ my: 0 }} />}
    </ListItemButton>
  );
  return collapsed ? (
    <Tooltip
      title={
        <>
          {section && (
            <Box
              sx={{
                fontSize: fs.micro,
                fontWeight: 700,
                letterSpacing: '.05em',
                lineHeight: 1.4,
                opacity: 0.74,
              }}
            >
              {section}
            </Box>
          )}
          <Box sx={{ fontSize: fs.label, fontWeight: 600, lineHeight: 1.4 }}>{label}</Box>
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
