import { useEffect, useState, type ReactNode } from 'react';
import { Box, Typography } from '@mui/material';
import { alpha } from '@mui/material/styles';
import { common } from '@mui/material/colors';
import { useTranslation } from 'react-i18next';
import LanguageSwitcher from '../../components/LanguageSwitcher';
import { languageTurned, signedOutLanguage } from '../../i18n';
import { color, fs } from '../../theme/tokens';

/**
 * Subtle pulse dots on the left brand panel. The panel is dark in both themes, so the dots take
 * the dark theme's state colours.
 */
const PULSE_DOTS = [
  { top: '20%', left: '62%', color: color.success.dark, duration: '2.6s', delay: '0s' },
  { top: '58%', left: '40%', color: color.warning.dark, duration: '3.4s', delay: '0.8s' },
  { top: '74%', left: '74%', color: color['primary-light'].dark, duration: '3s', delay: '1.6s' },
];

/**
 * Frame of the screens open before signing in: a brand panel on the left, hidden on small screens,
 * and the screen's own form on the right, with the language switcher in the corner the app bar has it
 * in. One frame, so moving between them changes the form alone.
 *
 * It opens in the language of a console nobody is signed in to and stays empty until that is on: a
 * person who signs out leaves theirs on, and the browser's may still have to be fetched. One that
 * does not answer in time does not keep the form away: it shows in the language that is on.
 */
export default function AuthScreen({ children }: { children: ReactNode }) {
  const { t, i18n } = useTranslation('auth');
  const [ready, setReady] = useState(() => i18n.language === signedOutLanguage());
  useEffect(() => {
    if (!ready) void languageTurned(signedOutLanguage()).then(() => setReady(true));
  }, [ready]);
  // The product name comes from `common:app` alone, the same source as the AppBar. A
  // namespace-prefixed key is not in the typed key union and fails `tsc -b`, hence a second hook.
  const { t: tCommon } = useTranslation('common');
  if (!ready) return <Box sx={{ minHeight: '100vh', bgcolor: 'background.default' }} />;
  return (
    <Box sx={{ display: 'flex', minHeight: '100vh' }}>
      {/* Left: brand panel, hidden on small screens. */}
      <Box
        sx={{
          position: 'relative',
          flex: 1.1,
          overflow: 'hidden',
          display: { xs: 'none', md: 'flex' },
          flexDirection: 'column',
          p: 6,
          color: common.white,
          background: `linear-gradient(150deg,${color['primary-dark'].light} 0%,${color['brand-deep'].light} 55%,${color['brand-night'].light} 100%)`,
          '@keyframes drift': { from: { backgroundPosition: '0 0' }, to: { backgroundPosition: '40px 40px' } },
          '@keyframes ping': {
            '0%': { transform: 'scale(1)', opacity: 0.55 },
            '70%, 100%': { transform: 'scale(2.6)', opacity: 0 },
          },
        }}
      >
        <Box
          sx={{
            position: 'absolute',
            inset: 0,
            backgroundImage: `radial-gradient(${alpha(common.white, 0.1)} 1px, transparent 1.4px)`,
            backgroundSize: '40px 40px',
            animation: 'drift 14s linear infinite',
            pointerEvents: 'none',
          }}
        />
        {PULSE_DOTS.map((dot) => (
          <Box key={`${dot.top}-${dot.left}`} sx={{ position: 'absolute', top: dot.top, left: dot.left, width: 10, height: 10 }}>
            <Box sx={{ position: 'absolute', inset: 0, borderRadius: '50%', bgcolor: dot.color, animation: `ping ${dot.duration} ease-out infinite ${dot.delay}` }} />
            <Box sx={{ position: 'absolute', inset: 0, borderRadius: '50%', bgcolor: dot.color }} />
          </Box>
        ))}

        {/* Logo. */}
        <Box sx={{ position: 'relative', display: 'flex', alignItems: 'center', gap: 1.5 }}>
          <Box sx={{ width: 34, height: 34, borderRadius: 2, bgcolor: common.white, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
            <Box sx={{ width: 14, height: 14, borderRadius: '50%', border: `3px solid ${color.primary.light}` }} />
          </Box>
          <Typography sx={{ fontSize: fs.pageTitle, fontWeight: 600, letterSpacing: '.02em' }}>Probe</Typography>
        </Box>

        {/* Brand copy at the bottom. */}
        <Box sx={{ position: 'relative', mt: 'auto' }}>
          <Typography sx={{ fontSize: 38, fontWeight: 600, lineHeight: 1.2, mb: 1.5, letterSpacing: '-.01em' }}>
            {tCommon('app.brandSub')}
          </Typography>
          <Typography sx={{ fontSize: fs.panelTitle, lineHeight: 1.6, color: alpha(common.white, 0.72), maxWidth: 380 }}>
            {t('brandTagline')}
          </Typography>
        </Box>
        <Typography sx={{ position: 'relative', mt: 5, fontSize: fs.caption, color: alpha(common.white, 0.5) }}>
          {t('copyright')}
        </Typography>
      </Box>

      {/* Right: the form. */}
      <Box
        sx={{
          position: 'relative',
          flex: 1,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          p: 5,
          bgcolor: 'background.default',
        }}
      >
        {/* Within the padding, so that it never covers a form taller than the window. */}
        <Box sx={{ position: 'absolute', top: 4, right: 16 }}>
          <LanguageSwitcher />
        </Box>
        <Box sx={{ width: '100%', maxWidth: 360 }}>{children}</Box>
      </Box>
    </Box>
  );
}
