import { useState, type FormEvent } from 'react';
import {
  Box,
  Button,
  MenuItem,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Navigate, useLocation, useNavigate } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { login } from './authSlice';
import type { Role } from './authTypes';

const ROLES: Role[] = ['developer', 'administrator', 'manager', 'operator'];

interface LocationState {
  from?: { pathname: string };
}

/**
 * 로그인 페이지 (ui_spec §7.1). 현재는 개발용 스텁(역할 선택) — 백엔드 연결 시 실제 인증으로 교체.
 */
export default function LoginPage() {
  const { t } = useTranslation('auth');
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const location = useLocation();
  const status = useAppSelector((s) => s.auth.status);
  const authError = useAppSelector((s) => s.auth.error);

  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [role, setRole] = useState<Role>('developer');

  const from = (location.state as LocationState | null)?.from?.pathname ?? '/fleet';

  // 이미 인증된 상태면 원래 목적지로.
  if (status === 'authenticated') return <Navigate to={from} replace />;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const result = await dispatch(login({ username, password, role }));
    if (login.fulfilled.match(result)) navigate(from, { replace: true });
  };

  return (
    <Box sx={{ height: '100vh', display: 'flex', alignItems: 'center', justifyContent: 'center', p: 2 }}>
      <Paper variant="outlined" component="form" onSubmit={submit} sx={{ p: 4, width: 360, maxWidth: '100%' }}>
        <Stack spacing={2}>
          <Typography variant="h5">{t('title')}</Typography>
          <Typography variant="caption" color="text.secondary">
            {t('devNote')}
          </Typography>
          <TextField
            label={t('username')}
            size="small"
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            autoFocus
          />
          <TextField
            label={t('password')}
            type="password"
            size="small"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
          <TextField
            label={t('role')}
            select
            size="small"
            value={role}
            onChange={(e) => setRole(e.target.value as Role)}
          >
            {ROLES.map((r) => (
              <MenuItem key={r} value={r}>
                {t(`roles.${r}`)}
              </MenuItem>
            ))}
          </TextField>
          {status === 'error' && (
            <Typography variant="caption" color="error">
              {authError ?? t('error')}
            </Typography>
          )}
          <Button type="submit" variant="contained" disabled={status === 'authenticating'}>
            {t('submit')}
          </Button>
        </Stack>
      </Paper>
    </Box>
  );
}
