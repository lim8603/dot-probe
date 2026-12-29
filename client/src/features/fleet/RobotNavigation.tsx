import { Box, Button, IconButton, Paper, Stack, ToggleButton, ToggleButtonGroup, Tooltip, Typography } from '@mui/material';
import { alpha } from '@mui/material/styles';
import { Add as ZoomInIcon, Close as CloseIcon, Remove as ZoomOutIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { Fragment, useEffect, useRef } from 'react';

import { fs } from '../../theme/tokens';
import { MAP_INSET, mapNotice, mapSurface } from '../layout/mapChrome';
import type { AlarmLive, Robot } from './fleetTypes';
import type { RobotPayload } from './payloadMemory';
import type { LiveDriveLimits } from './driveLimitsLive';
import { DASHBOARD_CONTAINER, RobotDashboard, RobotStateChips } from './RobotDashboard';
import NearestNodeBand from './NearestNodeBand';
import { modeIsTrustworthy } from './robotStatus';
import { shownOrigin } from './fleetPlaces';
import type { NearestNode } from './nearestNode';

/** A place name that may break after its hyphens and underscores first, where its parts join. */
function breakable(text: string) {
  return text.split(/(?<=[-_])/).map((part, i) => (
    <Fragment key={i}>
      {i > 0 && <wbr />}
      {part}
    </Fragment>
  ));
}

/**
 * What the robot is doing now, between where it stands and how it is: where a person sent its payload
 * instead, else where its route ends, or that it works where it stands, or that it has no work. A
 * drive reads from where it began to where it goes; the start sits on the small line above, as the
 * destination is what a person beside the robot reads first. The task's id is not shown: no one
 * reads it.
 */
function TaskCard({
  robot,
  origin,
  destination,
  redirectPlace,
  putAway,
}: {
  robot: Robot;
  origin: string | null;
  destination: string | null;
  redirectPlace: string | null;
  putAway: boolean;
}) {
  const { t } = useTranslation('fleet');
  const redirected = redirectPlace !== null;
  const moving = redirected || (robot.route.length > 0 && destination !== null);
  const from = shownOrigin(origin, moving);
  const main = redirected
    ? redirectPlace
    : moving
      ? destination
      : robot.currentTask
        ? t('nav.task.inPlace')
        : t('nav.task.none');
  return (
    <Paper
      elevation={0}
      data-navigation-task={redirected ? 'redirect' : moving ? 'moving' : robot.currentTask ? 'in-place' : 'none'}
      // The destination is the largest word along the bottom; a long name wraps whole rather than
      // losing its end, which is what tells two places apart.
      sx={{ ...mapSurface, gridArea: 'task', px: 2, py: 1.25, minWidth: 0, display: 'flex', flexDirection: 'column', justifyContent: 'center' }}
    >
      <Typography sx={{ fontSize: fs.label, fontWeight: 600, color: 'text.secondary', overflowWrap: 'anywhere' }}>
        {from !== null && (
          <Box component="span" data-navigation-origin>
            {t('nav.task.from', { place: from })}{' '}
          </Box>
        )}
        {redirected ? t(putAway ? 'nav.task.putAwayTo' : 'nav.task.redirectTo') : moving ? t('nav.task.to') : t('nav.task.title')}
      </Typography>
      <Typography
        data-navigation-destination
        sx={{
          fontSize: moving ? fs.kpi : fs.body,
          fontWeight: moving ? 700 : 600,
          lineHeight: 1.2,
          overflowWrap: 'anywhere',
          color: moving || robot.currentTask ? 'text.primary' : 'text.secondary',
        }}
      >
        {main ? breakable(main) : main}
      </Typography>
    </Paper>
  );
}

/** Height of every control here: the screen is held beside the robot and worked with a finger. */
const TOUCH = 48;

/**
 * Px the cards take at the bottom of the map in one row, so the canvas keeps the robot above them;
 * the navigation reports the measured height once drawn, as a narrow map wraps them onto two rows.
 */
export const NAVIGATION_BOTTOM_PX = 96;

/**
 * The bottom cards' widths, px. They hold whatever the robot does, so switching it between manual
 * and automatic, or an alarm coming and going, moves nothing; only the destination takes what is
 * left, up to the row's cap.
 */
const NODE_PX = 340;
const TASK_MIN_PX = 220;
const DASHBOARD_PX = 560;
const ROW_GAP_PX = 12;
/** A row's least height: the band's dial and its readings wrapped onto two lines fit in it. */
const ROW_MIN_PX = 104;
const ROW_MAX_PX = 1400;
const STRIP_CONTAINER = 'navigation-strip';
const ONE_ROW_PX = NODE_PX + TASK_MIN_PX + DASHBOARD_PX + 2 * ROW_GAP_PX;
const TWO_ROWS_PX = NODE_PX + TASK_MIN_PX + ROW_GAP_PX;

/**
 * The chrome of the navigation mode, over a map that keeps the followed robot in place: a way out
 * and the robot's name at the top left, the map's orientation at the top right, zoom on the right
 * edge, and at the bottom the nearest node band beside the robot's dashboard. It replaces the map toolbar and the robot's popup
 * while it is on, so the screen a person holds beside the robot shows only what bringing it onto a
 * node needs.
 */
export default function RobotNavigation({
  robot,
  poseKnown,
  alarm = null,
  robotName,
  payload = null,
  loadDriveLimits,
  headingUp,
  onHeadingUp,
  onEnd,
  onZoomIn,
  onZoomOut,
  bottomClearance,
  near = null,
  origin = null,
  destination = null,
  redirectPlace = null,
  putAway = false,
  onBottomHeight,
  paused = false,
  onResume,
}: {
  robot: Robot;
  /** A drag moved the map off the robot; the follow waits for {@link onResume}. */
  paused?: boolean;
  onResume?: () => void;
  /** Px the bottom cards take now, measured; the map keeps the followed robot above them. */
  onBottomHeight?: (px: number) => void;
  /** Name of the node the robot's route starts at; `null` when it has none or ends where it began. */
  origin?: string | null;
  /** Name of the node the robot's route ends at; `null` when it has no route. */
  destination?: string | null;
  /** Name of the place the robot's held payload was sent to, while it carries that out. */
  redirectPlace?: string | null;
  /** The site's setting sent it there, to be put away, and no person did. */
  putAway?: boolean;
  /** The node nearest the robot and how to bring the robot onto it; `null` when the layout has none. */
  near?: NearestNode | null;
  /** Whether the robot has a position; without one the map stays where it last was, and says so. */
  poseKnown: boolean;
  alarm?: AlarmLive | null;
  /** Names a robot the alarm's sentence speaks of by id. */
  robotName: (robotId: string) => string | null;
  payload?: RobotPayload | null;
  loadDriveLimits?: (signal: AbortSignal) => Promise<LiveDriveLimits>;
  headingUp: boolean;
  onHeadingUp: (headingUp: boolean) => void;
  onEnd: () => void;
  onZoomIn?: () => void;
  onZoomOut?: () => void;
  /** Px the view's own bottom chrome (the rewind bar) covers; the dashboard sits above it. */
  bottomClearance: number;
}) {
  const { t } = useTranslation('fleet');
  // Only a mode the robot reports for sure folds the band: an unknown one may be a person placing it.
  const drivesItself = modeIsTrustworthy(robot.runState) && robot.mode === 'Automatic';
  const bottomRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    const row = bottomRef.current;
    if (!row || !onBottomHeight || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(() => onBottomHeight(Math.ceil(row.getBoundingClientRect().height)));
    observer.observe(row);
    return () => observer.disconnect();
  }, [onBottomHeight]);
  return (
    <Box data-navigation sx={{ position: 'absolute', inset: 0, pointerEvents: 'none', '& > *': { pointerEvents: 'auto' } }}>
      <Stack
        direction="row"
        alignItems="center"
        spacing={1.5}
        sx={{ position: 'absolute', top: MAP_INSET, left: MAP_INSET, right: MAP_INSET, pointerEvents: 'none', '& > *': { pointerEvents: 'auto' } }}
      >
        <Button
          variant="outlined"
          color="inherit"
          startIcon={<CloseIcon />}
          onClick={onEnd}
          data-navigation-end
          sx={{ ...mapSurface, minHeight: TOUCH, px: 2, fontSize: fs.body, fontWeight: 600 }}
        >
          {t('nav.end')}
        </Button>
        <Paper
          elevation={0}
          sx={{ ...mapSurface, minHeight: TOUCH, px: 2, display: 'flex', alignItems: 'center', gap: 1.25, minWidth: 0 }}
        >
          <Typography noWrap sx={{ fontSize: fs.panelTitle, fontWeight: 700 }}>
            {robot.serialNumber ?? robot.robotId.slice(0, 8)}
          </Typography>
          <RobotStateChips robot={robot} namesAutomatic />
        </Paper>
        {/* The map was moved to look elsewhere: one tap brings it back onto the robot, as in a map app. */}
        {paused && onResume && (
          <Button
            variant="contained"
            onClick={onResume}
            data-navigation-resume
            sx={{ minHeight: TOUCH, px: 2.5, fontSize: fs.body, fontWeight: 700, flex: 'none' }}
          >
            {t('nav.resume')}
          </Button>
        )}
        <Box sx={{ flex: 1, pointerEvents: 'none' }} />
        <ToggleButtonGroup
          exclusive
          value={headingUp ? 'heading' : 'north'}
          onChange={(_, value: 'heading' | 'north' | null) => value !== null && onHeadingUp(value === 'heading')}
          aria-label={t('nav.orientation')}
          sx={{
            ...mapSurface,
            p: '3px',
            gap: '3px',
            '& .MuiToggleButton-root': {
              minHeight: TOUCH - 6,
              px: 2,
              border: 0,
              borderRadius: '6px !important',
              fontSize: fs.body,
              fontWeight: 600,
              color: 'text.secondary',
            },
            '& .MuiToggleButton-root.Mui-selected': {
              color: 'primary.contrastText',
              bgcolor: 'primary.main',
              '&:hover': { bgcolor: (theme) => alpha(theme.palette.primary.main, 0.85) },
            },
          }}
        >
          <ToggleButton value="heading" data-navigation-heading>
            {t('nav.headingUp')}
          </ToggleButton>
          <ToggleButton value="north" data-navigation-north>
            {t('nav.northUp')}
          </ToggleButton>
        </ToggleButtonGroup>
      </Stack>

      <Paper
        elevation={0}
        sx={{
          ...mapSurface,
          position: 'absolute',
          top: MAP_INSET + TOUCH + 12,
          right: MAP_INSET,
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
        }}
      >
        {/* The span keeps the tooltip working while the button is disabled. */}
        <Tooltip title={t('map.zoomIn')} placement="left">
          <span>
            <IconButton onClick={onZoomIn} disabled={!onZoomIn} aria-label={t('map.zoomIn')} sx={{ width: 52, height: 52, borderRadius: 0 }}>
              <ZoomInIcon />
            </IconButton>
          </span>
        </Tooltip>
        <Box sx={{ height: '1px', bgcolor: 'divider' }} />
        <Tooltip title={t('map.zoomOut')} placement="left">
          <span>
            <IconButton onClick={onZoomOut} disabled={!onZoomOut} aria-label={t('map.zoomOut')} sx={{ width: 52, height: 52, borderRadius: 0 }}>
              <ZoomOutIcon />
            </IconButton>
          </span>
        </Tooltip>
      </Paper>

      <Stack
        spacing={1}
        alignItems="center"
        sx={{ position: 'absolute', left: MAP_INSET, right: MAP_INSET, bottom: MAP_INSET + bottomClearance, pointerEvents: 'none', '& > *': { pointerEvents: 'auto' } }}
      >
        {/* Said where the eyes are: a still map must not read as a robot standing still. */}
        {!poseKnown && (
          <Paper
            elevation={0}
            data-navigation-lost
            sx={{ ...mapNotice((theme) => theme.palette.warning.main), px: 2, py: 1 }}
          >
            <Typography sx={{ fontSize: fs.body, fontWeight: 600 }}>{t('nav.lost')}</Typography>
          </Paper>
        )}
        {/*
         * One row where the map is wide enough; a narrower map puts the dashboard under the node and
         * the destination, and a narrow one stacks all three, rather than pushing the band's dial off
         * the edge, which is what a person lines the robot by. The row is a container so it follows
         * the map's width, not the screen's.
         */}
        <Box ref={bottomRef} data-navigation-bottom sx={{ width: '100%', maxWidth: ROW_MAX_PX, containerType: 'inline-size', containerName: STRIP_CONTAINER }}>
          <Box
            sx={{
              display: 'grid',
              gap: `${ROW_GAP_PX}px`,
              gridAutoRows: `minmax(${ROW_MIN_PX}px, auto)`,
              gridTemplateColumns: 'minmax(0, 1fr)',
              gridTemplateAreas: '"node" "task" "dash"',
              [`@container ${STRIP_CONTAINER} (min-width: ${TWO_ROWS_PX}px)`]: {
                gridTemplateColumns: `${NODE_PX}px minmax(0, 1fr)`,
                gridTemplateAreas: '"node task" "dash dash"',
              },
              [`@container ${STRIP_CONTAINER} (min-width: ${ONE_ROW_PX}px)`]: {
                gridTemplateColumns: `${NODE_PX}px minmax(${TASK_MIN_PX}px, 1fr) ${DASHBOARD_PX}px`,
                gridTemplateAreas: '"node task dash"',
              },
            }}
          >
            <NearestNodeBand near={poseKnown ? near : null} brief={drivesItself} />
            <TaskCard robot={robot} origin={origin} destination={destination} redirectPlace={redirectPlace} putAway={putAway} />
            {/* A container: the dashboard shows more once it has the room. */}
            <Paper
              elevation={0}
              data-navigation-dashboard
              sx={{
                ...mapSurface,
                gridArea: 'dash',
                px: 2,
                py: 1.25,
                minWidth: 0,
                display: 'flex',
                alignItems: 'center',
                containerType: 'inline-size',
                containerName: DASHBOARD_CONTAINER,
              }}
            >
              <RobotDashboard robot={robot} alarm={alarm} robotName={robotName} payload={payload} loadDriveLimits={loadDriveLimits} />
            </Paper>
          </Box>
        </Box>
      </Stack>
    </Box>
  );
}
