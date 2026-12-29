import { Box, ToggleButton } from '@mui/material';
import { useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';
import { ROBOT_SIDES, facesTyped, toggledFace } from './robotFaces';

const W = 60;
const H = 68;
/** Half the drawn body. */
const HALF = { x: 18, y: 24 };

/** Where the body's edge lies at `deg`: the robot heads up the screen, and its left is the screen's. */
function edgeAt(deg: number) {
  const rad = (deg * Math.PI) / 180;
  const [x, y] = [-Math.sin(rad), -Math.cos(rad)];
  const reach = Math.min(HALF.x / Math.abs(x), HALF.y / Math.abs(y));
  return { x: W / 2 + x * reach, y: H / 2 + y * reach };
}

/**
 * The robot seen from above between its four sides, each a button that puts the side in `value` or
 * takes it out. Every angle typed gets a dot on the body, one between two sides as well, so an angle
 * given the wrong way round is seen before it is saved.
 */
export default function RobotFaceDial({
  label,
  value,
  onChange,
}: {
  /** Whose sides these are, for a screen reader. */
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  const { t } = useTranslation('solution');
  const { palette } = useTheme();
  const angles = facesTyped(value).filter((deg) => Math.abs(deg) <= 180);
  return (
    <Box
      role="group"
      aria-label={label}
      sx={{
        mt: 1,
        display: 'grid',
        width: 'fit-content',
        gridTemplateAreas: '". front ." "left body right" ". back ."',
        gridTemplateColumns: `1fr ${W}px 1fr`,
        gap: 0.5,
        alignItems: 'center',
      }}
    >
      {ROBOT_SIDES.map(({ side, deg }) => (
        <ToggleButton
          key={side}
          value={side}
          size="small"
          color="primary"
          selected={angles.includes(deg)}
          onChange={() => onChange(toggledFace(value, deg))}
          sx={{ gridArea: side, px: 1, py: 0.25, fontSize: fs.help, whiteSpace: 'nowrap' }}
        >
          {t(`robotSettings.face.${side}`)}
        </ToggleButton>
      ))}
      <svg width={W} height={H} viewBox={`0 0 ${W} ${H}`} aria-hidden style={{ gridArea: 'body' }}>
        <rect
          x={W / 2 - HALF.x}
          y={H / 2 - HALF.y}
          width={HALF.x * 2}
          height={HALF.y * 2}
          rx={4}
          fill={palette.action.hover}
          stroke={palette.text.secondary}
        />
        <path d={`M${W / 2} ${H / 2 - 12} l7 11 h-14 z`} fill={palette.text.secondary} />
        {angles.map((deg) => {
          const at = edgeAt(deg);
          return (
            <circle key={deg} cx={at.x} cy={at.y} r={5} fill={palette.primary.main} stroke={palette.background.paper} strokeWidth={2} />
          );
        })}
      </svg>
    </Box>
  );
}
