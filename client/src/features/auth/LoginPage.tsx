import { useState, type FormEvent } from 'react';
import { Box, Button, Divider, Link, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink, Navigate, useLocation, useNavigate } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { problemText } from '../../api/problemText';
import AuthScreen from './AuthScreen';
import PasswordField from './PasswordField';
import { login, loginErrorCleared } from './authSlice';
import { fs } from '../../theme/tokens';

interface LocationState {
  from?: { pathname: string };
}

/**
 * Login page.
 *
 * Authentication is the Solution server's `/auth/login`, and the server decides the role.
 * The token is always kept in `localStorage`, so there is no "keep me signed in" option.
 */
export default function LoginPage() {
  const { t } = useTranslation('auth');
  const { t: ts } = useTranslation('solution');
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const location = useLocation();
  const status = useAppSelector((s) => s.auth.status);
  const authError = useAppSelector((s) => s.auth.error);

  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');

  const from = (location.state as LocationState | null)?.from?.pathname ?? '/fleet';

  if (status === 'authenticated') return <Navigate to={from} replace />;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const result = await dispatch(login({ username, password }));
    if (login.fulfilled.match(result)) navigate(from, { replace: true });
  };

  return (
    <AuthScreen>
      <Box component="form" onSubmit={submit}>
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

        <PasswordField label={t('password')} value={password} onChange={setPassword} />

        {status === 'error' && authError && (
          <Typography role="alert" variant="caption" color="error" sx={{ display: 'block', mt: 2, mb: 1 }}>
            {authError.kind === 'refused'
              ? (problemText(ts, authError.problem) ?? authError.message)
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

        <Typography variant="body2" color="text.secondary" sx={{ textAlign: 'center', mt: 3.5 }}>
          {t('noAccount')}{' '}
          {/* What the last sign-in was refused for is not said again on the way back. */}
          <Link component={RouterLink} to="/signup" onClick={() => dispatch(loginErrorCleared())} sx={{ fontWeight: 600 }}>
            {t('signup.title')}
          </Link>
        </Typography>
      </Box>
    </AuthScreen>
  );
}
