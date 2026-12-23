import { useState, type FormEvent } from 'react';
import { Box, Button, Divider, InputAdornment, TextField, Typography } from '@mui/material';
import { alpha } from '@mui/material/styles';
import { common } from '@mui/material/colors';
import { useTranslation } from 'react-i18next';
import { Navigate, useLocation, useNavigate } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { login } from './authSlice';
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

interface LocationState {
  from?: { pathname: string };
}

/**
 * Login page: a left brand panel and a right login card; the brand panel hides on small
 * screens.
 *
 * Authentication is the Solution server's `/auth/login`, and the server decides the role.
 * The token is always kept in `localStorage`, so there is no "keep me signed in" option.
 */
export default function LoginPage() {
  const { t } = useTranslation('auth');
  // The product name comes from `common:app` alone, the same source as the AppBar. A
  // namespace-prefixed key is not in the typed key union and fails `tsc -b`, hence a second hook.
  const { t: tCommon } = useTranslation('common');
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const location = useLocation();
  const status = useAppSelector((s) => s.auth.status);
  const authError = useAppSelector((s) => s.auth.error);

  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [showPw, setShowPw] = useState(false);

  const from = (location.state as LocationState | null)?.from?.pathname ?? '/fleet';

  if (status === 'authenticated') return <Navigate to={from} replace />;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const result = await dispatch(login({ username, password }));
    if (login.fulfilled.match(result)) navigate(from, { replace: true });
  };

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

      {/* Right: login card. */}
      <Box sx={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', p: 5, bgcolor: 'background.default' }}>
        <Box component="form" onSubmit={submit} sx={{ width: '100%', maxWidth: 360 }}>
          {/* Only the auth screens use a 26px title, outside the type scale. */}
          <Typography variant="h5" sx={{ fontSize: 26, fontWeight: 600, mb: 4 }}>
            {t('title')}
          </Typography>

          <TextField
            fullWidth
            label={t('username')}
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            autoFocus
            sx={{ mb: 2.5 }}
          />

          <TextField
            fullWidth
            label={t('password')}
            type={showPw ? 'text' : 'password'}
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            slotProps={{
              input: {
                endAdornment: (
                  <InputAdornment position="end">
                    <Button color="inherit" onClick={() => setShowPw((v) => !v)} sx={{ minWidth: 0, color: 'text.secondary' }}>
                      {showPw ? t('hidePassword') : t('showPassword')}
                    </Button>
                  </InputAdornment>
                ),
              },
            }}
          />

          {status === 'error' && authError && (
            <Typography role="alert" variant="caption" color="error" sx={{ display: 'block', mt: 2, mb: 1 }}>
              {authError.kind === 'refused'
                ? authError.message
                : authError.kind === 'failed'
                  ? t('failed', { detail: authError.message })
                  : t('error')}
            </Typography>
          )}

          <Button
            type="submit"
            fullWidth
            variant="contained"
            disabled={status === 'authenticating' || !username.trim() || !password}
            sx={{ mt: 3, py: 1.25, fontWeight: 600 }}
          >
            {t('submit')}
          </Button>

          <Divider sx={{ my: 3, color: 'probe.textFaint', fontSize: fs.caption }}>{t('or')}</Divider>

          {/*
           * Not wired yet on purpose: SSO will become a solution-wide option later. Do not remove
           * it as a dead button.
           */}
          <Button
            fullWidth
            variant="outlined"
            color="inherit"
            sx={{ py: 1.1 }}
            startIcon={<Box sx={{ width: 16, height: 16, borderRadius: 1, border: '2px solid', borderColor: 'secondary.main' }} />}
          >
            {t('sso')}
          </Button>

          {/*
           * Plain text, not a link, until a self-registration path exists: a link with no
           * destination tells the user nothing.
           */}
          <Typography variant="body2" color="text.secondary" sx={{ textAlign: 'center', mt: 3.5 }}>
            {t('noAccount')} {t('requestAdmin')}
          </Typography>
        </Box>
      </Box>
    </Box>
  );
}
