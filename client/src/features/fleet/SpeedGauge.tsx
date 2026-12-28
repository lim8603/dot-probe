import { Box, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';
import { gaugeScale, speedFraction, speedText } from './robotStatus';

const W = 96;
const R = 40;
const STROKE = 8;
const CX = W / 2;
const CY = R + STROKE / 2;
// The arc's ends sit on the baseline, half a stroke in from the bottom edge.
const ARC = `M ${CX - R} ${CY} A ${R} ${R} 0 0 1 ${CX + R} ${CY}`;

/** The tick across the stroke at `at` (0 – 1) along the arc, from the left end over the top. */
function markLine(at: number): { x1: number; y1: number; x2: number; y2: number } {
  const angle = Math.PI * (1 - at);
  const inner = R - STROKE / 2 - 2;
  const outer = R + STROKE / 2;
  return {
    x1: CX + inner * Math.cos(angle),
    y1: CY - inner * Math.sin(angle),
    x2: CX + outer * Math.cos(angle),
    y2: CY - outer * Math.sin(angle),
  };
}

/**
 * Half-dial of the robot's current speed, read like a car's: the number under the arc, the arc ending
 * at what the robot's hardware can do, and a tick on the arc at the limit it drives by now. A robot
 * that announced no ceiling ends the arc at that limit, with no tick. See ADR-099.
 */
export default function SpeedGauge({
  velocity,
  limit,
  ceiling,
}: {
  velocity: number | null;
  /** The speed limit the robot reports driving by now, m/s. */
  limit: number | null;
  /** The robot's announced hardware top speed, m/s. */
  ceiling: number | null;
}) {
  const { t } = useTranslation('fleet');
  const { end, mark } = gaugeScale(limit, ceiling);
  const fraction = speedFraction(velocity, end);
  const knownLimit = limit !== null && limit > 0 ? limit : null;
  const knownCeiling = ceiling !== null && ceiling > 0 ? ceiling : null;
  const tip =
    knownCeiling === null
      ? knownLimit === null
        ? t('popup.speedLimitUnknown')
        : t('popup.speedLimit', { limit: knownLimit.toFixed(2) })
      : knownLimit === null
        ? t('popup.speedCeilingOnly', { ceiling: knownCeiling.toFixed(2) })
        : t(mark === null ? 'popup.speedLimitAtCeiling' : 'popup.speedLimitAndCeiling', {
            limit: knownLimit.toFixed(2),
            ceiling: knownCeiling.toFixed(2),
          });
  const tick = mark === null ? null : markLine(mark);
  return (
    <Tooltip title={tip}>
      <Box
        data-popup-speed={speedText(velocity)}
        data-popup-speed-limit={knownLimit === null ? 'unknown' : knownLimit.toFixed(2)}
        data-popup-speed-ceiling={knownCeiling === null ? 'unknown' : knownCeiling.toFixed(2)}
        data-popup-speed-mark={mark === null ? 'none' : mark.toFixed(2)}
        role="img"
        aria-label={`${t('popup.speed')} ${speedText(velocity)} m/s · ${tip}`}
        sx={{ position: 'relative', width: W, height: R + STROKE + 10, flex: 'none' }}
      >
        <svg width={W} height={R + STROKE} viewBox={`0 0 ${W} ${R + STROKE}`} style={{ display: 'block' }} aria-hidden>
          <Box
            component="path"
            d={ARC}
            fill="none"
            strokeWidth={STROKE}
            strokeLinecap="round"
            sx={{ stroke: (theme) => theme.palette.action.disabledBackground }}
          />
          {fraction !== null && fraction > 0 && (
            <Box
              component="path"
              d={ARC}
              fill="none"
              strokeWidth={STROKE}
              strokeLinecap="round"
              pathLength={1}
              strokeDasharray={`${fraction} 1`}
              sx={{ stroke: (theme) => theme.palette.primary.main }}
            />
          )}
          {tick && (
            <Box
              component="line"
              {...tick}
              strokeWidth={2}
              strokeLinecap="round"
              data-speed-mark
              sx={{ stroke: (theme) => theme.palette.text.primary }}
            />
          )}
        </svg>
        <Typography
          component="div"
          sx={{
            position: 'absolute',
            left: 0,
            right: 0,
            bottom: 0,
            textAlign: 'center',
            lineHeight: 1.1,
            fontSize: fs.kpi,
            fontWeight: 700,
            fontVariantNumeric: 'tabular-nums',
          }}
        >
          {speedText(velocity)}
          <Box component="span" sx={{ fontSize: fs.help, fontWeight: 600, color: 'text.secondary', ml: 0.375 }}>
            m/s
          </Box>
        </Typography>
      </Box>
    </Tooltip>
  );
}
