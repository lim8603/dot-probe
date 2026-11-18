import { Box, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';
import { speedFraction, speedText } from './robotStatus';

const W = 96;
const R = 40;
const STROKE = 8;
// The arc's ends sit on the baseline, half a stroke in from the bottom edge.
const ARC = `M ${W / 2 - R} ${R + STROKE / 2} A ${R} ${R} 0 0 1 ${W / 2 + R} ${R + STROKE / 2}`;

/**
 * Half-dial of the robot's current speed, read like a car's: the number under the arc, the arc filled
 * up to the speed limit the robot reports driving by. See ADR-099.
 */
export default function SpeedGauge({ velocity, limit }: { velocity: number | null; limit: number | null }) {
  const { t } = useTranslation('fleet');
  const fraction = speedFraction(velocity, limit);
  const tip = limit === null ? t('popup.speedLimitUnknown') : t('popup.speedLimit', { limit: limit.toFixed(2) });
  return (
    <Tooltip title={tip}>
      <Box
        data-popup-speed={speedText(velocity)}
        data-popup-speed-limit={limit === null ? 'unknown' : limit.toFixed(2)}
        role="img"
        aria-label={`${t('popup.speed')} ${speedText(velocity)} m/s`}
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
