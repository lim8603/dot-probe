import { AppBar, Badge, Box, IconButton, Stack, Toolbar, Tooltip, Typography } from '@mui/material';
import { Menu as MenuIcon, NotificationsNone as BellIcon } from '../icons';
import { useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';
import { useLocation, useNavigate } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { feedFilterChanged, severityOfGrade, statusFilterToggled } from '../../features/fleet/fleetSlice';
import { crashLoopCount, useCrashLoops } from '../../features/fleet/crashLoops';
import { useAllLiveAlarmTotal } from '../../features/fleet/liveAlarms';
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
  // Active fleet alarm count. On the fleet screen the visible floor's socket carries it (a snapshot
  // after disconnect is not the truth). Elsewhere no socket is open, so every live floor's fleet is
  // asked instead; without that the bell read zero while a floor stood on an alarm. A fleet serving
  // another solution carries that solution's alarms, which the fleet screen covers. The user may
  // leave warnings out of the count; the tooltip then says so, so the number never reads as all.
  // Installs in a crash loop count on top, warnings left out or not: the program that died may be the
  // fleet itself, whose alarms then say nothing. An unanswered Solution server is named in the tooltip.
  const onFleet = useLocation().pathname.startsWith('/fleet');
  const excludeWarnings = useAppSelector((s) => s.ui.bellExcludesWarnings);
  const socketAlarms = useAppSelector((s) =>
    s.fleet.connectionStatus === 'connected' && !s.fleet.servedElsewhere
      ? excludeWarnings
        ? s.fleet.alarms.filter((a) => severityOfGrade(a.grade) !== 'warning').length
        : s.fleet.alarms.length
      : 0,
  );
  const polledAlarms = useAllLiveAlarmTotal(!onFleet, excludeWarnings);
  const crashLoops = useCrashLoops();
  const bellBase = t(excludeWarnings ? 'app.alarmsNoWarnings' : 'app.alarms');
  const bellLabel = crashLoops.status === 'unknown' ? `${bellBase} · ${t('app.softwareUnknown')}` : bellBase;
  const alarms = (onFleet ? socketAlarms : (polledAlarms ?? 0)) + crashLoopCount(crashLoops);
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
          aria-label={t('nav.expand')}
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
        <Tooltip title={bellLabel}>
          <IconButton aria-label={bellLabel} onClick={openAlarms} data-testid="appbar-alarms">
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
