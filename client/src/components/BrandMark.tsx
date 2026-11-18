import { Box } from '@mui/material';
import { common } from '@mui/material/colors';

/**
 * Probe brand mark: a rounded square with a white ring dot.
 *
 * The app bar logo and the empty-state illustration use **the same mark**. Any stray icon on an
 * empty screen would lose the signal that this is the product's own screen.
 */
export default function BrandMark({ size = 30 }: { size?: number }) {
  const dot = Math.round(size * 0.4);
  const ring = Math.max(2, Math.round(size * 0.1));
  return (
    <Box
      aria-hidden
      sx={{
        width: size,
        height: size,
        borderRadius: `${Math.round(size * 0.23)}px`,
        bgcolor: 'primary.main',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        flexShrink: 0,
      }}
    >
      <Box
        sx={{
          width: dot,
          height: dot,
          borderRadius: '50%',
          border: `${ring}px solid ${common.white}`,
          boxSizing: 'border-box',
        }}
      />
    </Box>
  );
}
