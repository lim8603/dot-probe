import { useState, type FormEvent } from 'react';
import { Box, Button, Link, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink, Navigate } from 'react-router-dom';
import { apiClient } from '../../api/client';
import { problemText } from '../../api/problemText';
import { ApiError, type ProblemDetail, type components } from '../../api/types';
import { useAppSelector } from '../../app/hooks';
import AuthScreen from './AuthScreen';
import PasswordField from './PasswordField';
import {
  CONTACT_MAX_CHARS,
  charCount,
  passwordProblem,
  passwordWords,
  usernameProblem,
  usernameWords,
} from './accountRules';
import { loginErrorOf, type LoginError } from './authSlice';

type SignUp = components['schemas']['SignUp'];
type SignedUp = components['schemas']['SignedUp'];

/** The server's refusals that are about the username, said under its field. */
const USERNAME_CODES: readonly unknown[] = [
  'user.username_taken',
  'user.username_reserved',
  'user.username_invalid',
];

/**
 * Asks for an account, open without signing in.
 *
 * The account cannot sign in until an administrator activates it and gives it a role and an
 * organization, so neither is asked for here. The contact is what tells the administrator who asks.
 */
export default function SignUpPage() {
  const { t } = useTranslation('auth');
  const { t: ts } = useTranslation('solution');
  const signedIn = useAppSelector((s) => s.auth.status === 'authenticated');

  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [contact, setContact] = useState('');
  /** Set by the first press, from when on the fields say what is wrong as it is typed. */
  const [tried, setTried] = useState(false);
  const [busy, setBusy] = useState(false);
  /** The username the server refused, with why: said until another one is typed. */
  const [refused, setRefused] = useState<{ username: string; message: string; problem?: ProblemDetail } | null>(null);
  const [failure, setFailure] = useState<LoginError | null>(null);
  const [asked, setAsked] = useState<string | null>(null);

  if (signedIn) return <Navigate to="/fleet" replace />;

  const name = username.trim();
  const nameProblem = usernameProblem(name);
  const secretProblem = passwordProblem(password);
  const mismatch = confirm !== password;
  const contactTooLong = charCount(contact.trim()) > CONTACT_MAX_CHARS;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setTried(true);
    setFailure(null);
    if (busy || nameProblem || secretProblem || mismatch || contactTooLong) return;
    setBusy(true);
    try {
      const body: SignUp = { username: name, password, contact: contact.trim() || null };
      setAsked((await apiClient.post<SignedUp>('/auth/signup', body)).username);
    } catch (error) {
      if (error instanceof ApiError && USERNAME_CODES.includes(error.problem?.reason_code)) {
        setRefused({ username: name, message: error.message, problem: error.problem });
      } else {
        setFailure(loginErrorOf(error));
      }
    } finally {
      setBusy(false);
    }
  };

  if (asked !== null) {
    return (
      <AuthScreen>
        <Box role="status">
          <Typography variant="h5" sx={{ fontSize: 26, fontWeight: 600, mb: 2 }}>
            {t('signup.done')}
          </Typography>
          <Typography variant="body1" color="text.secondary" sx={{ overflowWrap: 'anywhere' }}>
            {t('signup.doneBody', { username: asked })}
          </Typography>
        </Box>
        <Button component={RouterLink} to="/login" fullWidth variant="contained" sx={{ mt: 4, py: 1.25, fontWeight: 600 }}>
          {t('signup.toLogin')}
        </Button>
      </AuthScreen>
    );
  }

  const usernameError =
    tried && nameProblem
      ? usernameWords(ts, nameProblem)
      : refused?.username === name
        ? (problemText(ts, refused.problem) ?? refused.message)
        : undefined;

  return (
    <AuthScreen>
      <Box component="form" onSubmit={submit} noValidate>
        <Typography variant="h5" sx={{ fontSize: 26, fontWeight: 600, mb: 4 }}>
          {t('signup.title')}
        </Typography>

        <Stack spacing={2.5}>
          <TextField
            fullWidth
            label={t('username')}
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            autoFocus
            error={!!usernameError}
            helperText={usernameError}
            slotProps={{ input: { autoComplete: 'off' } }}
          />
          <PasswordField
            label={t('password')}
            value={password}
            onChange={setPassword}
            autoComplete="new-password"
            error={tried && secretProblem ? passwordWords(ts, secretProblem) : undefined}
          />
          <PasswordField
            label={t('signup.passwordConfirm')}
            value={confirm}
            onChange={setConfirm}
            autoComplete="new-password"
            error={tried && mismatch ? ts('users.password.mismatch') : undefined}
          />
          <TextField
            fullWidth
            label={t('signup.contact')}
            value={contact}
            onChange={(e) => setContact(e.target.value)}
            error={contactTooLong}
            helperText={
              contactTooLong
                ? ts('users.validation.contactMax', { max: CONTACT_MAX_CHARS })
                : t('signup.contactHelp')
            }
          />
        </Stack>

        {failure && (
          <Typography role="alert" variant="caption" color="error" sx={{ display: 'block', mt: 2, mb: 1 }}>
            {failure.kind === 'refused'
              ? (problemText(ts, failure.problem) ?? failure.message)
              : failure.kind === 'failed'
                ? t('signup.failed', { detail: failure.message })
                : t('error')}
          </Typography>
        )}

        <Button type="submit" fullWidth variant="contained" disabled={busy} sx={{ mt: 3, py: 1.25, fontWeight: 600 }}>
          {t('signup.submit')}
        </Button>

        <Typography variant="body2" color="text.secondary" sx={{ textAlign: 'center', mt: 3.5 }}>
          {t('signup.haveAccount')}{' '}
          <Link component={RouterLink} to="/login" sx={{ fontWeight: 600 }}>
            {t('title')}
          </Link>
        </Typography>
      </Box>
    </AuthScreen>
  );
}
