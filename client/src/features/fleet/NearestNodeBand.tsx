import { Box, Paper, Stack, Tooltip, Typography } from '@mui/material';
import { useTheme } from '@mui/material/styles';
import { CheckCircle as AlignedIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { Fragment } from 'react';

import { fs } from '../../theme/tokens';
import { mapSurface } from '../layout/mapChrome';
import type { NearestNode } from './nearestNode';

const DIAL = 72;
const RIM = DIAL / 2 - 4;
/** Metres a node may lie from the robot and still be drawn inside the dial; farther ones sit on its rim. */
const DIAL_REACH_M = 1;

/**
 * The dial beside the numbers: the robot always facing up, the way in it must face as a second hand,
 * and the node as a dot where it lies from the robot. It reads the same whether the map turns with
 * the robot or keeps north up.
 */
function AlignDial({ near, color }: { near: NearestNode; color: string }) {
  const theme = useTheme();
  const c = DIAL / 2;
  const reach = Math.min(1, near.distance / DIAL_REACH_M) * (RIM - 6);
  const scale = near.distance > 0 ? reach / near.distance : 0;
  // Screen y grows down: ahead is up, left is left.
  const dot = { x: c - near.left * scale, y: c - near.ahead * scale };
  const degrees = (-near.turn * 180) / Math.PI;
  return (
    <svg width={DIAL} height={DIAL} viewBox={`0 0 ${DIAL} ${DIAL}`} aria-hidden style={{ flex: 'none' }}>
      <circle cx={c} cy={c} r={RIM} fill={theme.palette.action.hover} stroke={theme.palette.divider} />
      <line x1={c} y1={c} x2={c} y2={c - RIM + 4} stroke={theme.palette.text.secondary} strokeWidth={3} strokeLinecap="round" />
      <line
        x1={c}
        y1={c}
        x2={c}
        y2={c - RIM + 4}
        stroke={color}
        strokeWidth={3}
        strokeLinecap="round"
        transform={`rotate(${degrees} ${c} ${c})`}
      />
      <circle cx={dot.x} cy={dot.y} r={5} fill={color} stroke={theme.palette.background.paper} strokeWidth={2} />
    </svg>
  );
}

/**
 * The nearest node band of the navigation mode: which node is closest, how far it lies ahead and to
 * the side, and how far the robot must turn to face the way a link drives into it. A person placing
 * the robot by hand reads it beside the robot, since nothing on the floor shows the nodes. Once the
 * robot is within the node's arrival radius and faces the way in within the fleet's tolerance, the
 * band says both in words and turns green.
 *
 * `brief` = the robot drives itself: the readings change every moment and no one lines it up by
 * them, so the band names the node alone. Without a node to name (no position, a layout with no
 * nodes) it says so with a dash: the card keeps its place, so the cards beside it do not move.
 */
export default function NearestNodeBand({ near, brief = false }: { near: NearestNode | null; brief?: boolean }) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  if (brief || near === null) {
    return (
      <Paper
        elevation={0}
        data-nearest-node={near?.id}
        data-nearest-brief={near ? '' : undefined}
        data-nearest-none={near ? undefined : ''}
        sx={{ ...mapSurface, gridArea: 'node', px: 2, py: 1.25, minWidth: 0, display: 'flex', flexDirection: 'column', justifyContent: 'center' }}
      >
        <Typography sx={{ fontSize: fs.label, fontWeight: 600, color: 'text.secondary' }}>{t('nav.nearest')}</Typography>
        <Typography
          noWrap
          sx={{ fontSize: fs.kpi, fontWeight: 700, lineHeight: 1.2, fontVariantNumeric: 'tabular-nums', color: near ? undefined : 'text.secondary' }}
        >
          {near?.label ?? '—'}
        </Typography>
      </Paper>
    );
  }
  const color = near.aligned ? theme.palette.success.main : theme.palette.primary.main;
  const metres = (value: number) => Math.abs(value).toFixed(2);
  const degrees = Math.round((Math.abs(near.turn) * 180) / Math.PI);
  const where = near.onNode
    ? [t('nav.onNode')]
    : [
        t(near.ahead >= 0 ? 'nav.ahead' : 'nav.behind', { m: metres(near.ahead) }),
        t(near.left >= 0 ? 'nav.toLeft' : 'nav.toRight', { m: metres(near.left) }),
      ];
  const heading = near.facing
    ? t('nav.headingOk')
    : t(near.turn > 0 ? 'nav.turnLeft' : 'nav.turnRight', { deg: degrees });
  const parts = [...where, heading];
  return (
    <Paper
      elevation={0}
      data-nearest-node={near.id}
      data-aligned={near.aligned ? 'yes' : 'no'}
      sx={{
        ...mapSurface,
        gridArea: 'node',
        px: 2,
        py: 1.25,
        minWidth: 0,
        display: 'flex',
        alignItems: 'center',
        gap: 2,
        ...(near.aligned ? { boxShadow: `inset 3px 0 0 ${theme.palette.success.main}, ${theme.shadows[2]}` } : null),
      }}
    >
      <AlignDial near={near} color={color} />
      <Box sx={{ minWidth: 0 }}>
        <Stack direction="row" alignItems="baseline" spacing={1} sx={{ minWidth: 0 }}>
          <Typography sx={{ fontSize: fs.label, fontWeight: 600, color: 'text.secondary', flex: 'none' }}>
            {t('nav.nearest')}
          </Typography>
          <Tooltip title={t(near.via === 'in' ? 'nav.refIn' : 'nav.refOut', { other: near.other })}>
            <Typography noWrap data-nearest-reference sx={{ fontSize: fs.help, color: 'probe.textFaint', minWidth: 0 }}>
              {near.via === 'in' ? `← ${near.other}` : `→ ${near.other}`}
            </Typography>
          </Tooltip>
        </Stack>
        <Stack direction="row" alignItems="center" spacing={1}>
          <Typography noWrap sx={{ fontSize: fs.kpi, fontWeight: 700, lineHeight: 1.2, fontVariantNumeric: 'tabular-nums' }}>
            {near.label}
          </Typography>
          {near.aligned && <AlignedIcon sx={{ color: 'success.main', fontSize: 22 }} />}
        </Stack>
        {/* Each reading stays whole; a narrow band wraps between them rather than cutting one off. */}
        <Typography
          data-nearest-detail
          sx={{ fontSize: fs.body, fontVariantNumeric: 'tabular-nums', color: near.aligned ? 'probe.successText' : undefined }}
        >
          {parts.map((part, i) => (
            <Fragment key={i}>
              {i > 0 && ' · '}
              <Box component="span" sx={{ whiteSpace: 'nowrap' }}>
                {part}
              </Box>
            </Fragment>
          ))}
        </Typography>
      </Box>
    </Paper>
  );
}
