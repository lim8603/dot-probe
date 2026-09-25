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
 * Top app bar: brand, mobile menu, and the alarm, language, theme and user controls.
 *
 * The brand is **mark + `Probe` + `Fleet Console`**. A single "Probe monitoring" title made the
 * app bar say "monitoring" on master data screens too, clashing with the SideNav monitoring entry;
 * the product name read like a screen name.
 */
export default function AppTopBar() {
  const { t } = useTranslation();
  const theme = useTheme();
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  // Active fleet alarm count. The socket is open only on the fleet screen, so count only while
  // connected; a snapshot after disconnect is not the truth.
  const alarms = useAppSelector((s) =>
    s.fleet.connectionStatus === 'connected' ? s.fleet.alarms.length : 0,
  );
  const opsPanelCollapsed = useAppSelector((s) => s.ui.opsPanelCollapsed);

  // The bell goes to the "Active" filter of the alarm tab in the operations panel.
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
        {/* Right-hand order: theme, alarms, language, user. */}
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
