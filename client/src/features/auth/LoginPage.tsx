import { useState, type FormEvent } from 'react';
import {
  Box,
  Button,
  Checkbox,
  Divider,
  FormControlLabel,
  InputAdornment,
  Link,
  MenuItem,
  TextField,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Navigate, useLocation, useNavigate } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { login } from './authSlice';
import type { Role } from './authTypes';

const ROLES: Role[] = ['developer', 'administrator', 'manager', 'operator'];

/** 좌측 브랜드 패널의 은은한 펄스 점 (Claude Design 시안 반영). */
const PULSE_DOTS = [
  { top: '20%', left: '62%', color: '#66BB6A', duration: '2.6s', delay: '0s' },
  { top: '58%', left: '40%', color: '#FFB74D', duration: '3.4s', delay: '0.8s' },
  { top: '74%', left: '74%', color: '#42A5F5', duration: '3s', delay: '1.6s' },
];

interface LocationState {
  from?: { pathname: string };
}

/**
 * 로그인 페이지 (ui_spec §7.1).
 *
 * 레이아웃/비주얼은 Claude Design 시안(Login.dc.html, DesignSync 핸드오프)을 반영한
 * 스플릿 구성 — 좌측 관제 브랜드 패널 + 우측 로그인 카드. 테마 토큰(primary #1565C0,
 * Pretendard) 그대로. 인증은 현재 개발용 스텁(역할 선택) — 백엔드 연결 시 실제 인증으로 교체.
 * SSO/비밀번호 찾기 등은 UI 자리표시자.
 */
export default function LoginPage() {
  const { t } = useTranslation('auth');
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const location = useLocation();
  const status = useAppSelector((s) => s.auth.status);
  const authError = useAppSelector((s) => s.auth.error);

  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [showPw, setShowPw] = useState(false);
  const [remember, setRemember] = useState(true);
  const [role, setRole] = useState<Role>('developer');

  const from = (location.state as LocationState | null)?.from?.pathname ?? '/fleet';

  if (status === 'authenticated') return <Navigate to={from} replace />;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const result = await dispatch(login({ username: email, password, role }));
    if (login.fulfilled.match(result)) navigate(from, { replace: true });
  };

  return (
    <Box sx={{ display: 'flex', minHeight: '100vh' }}>
      {/* 좌측 — 관제 브랜드 패널 (작은 화면에서는 숨김) */}
      <Box
        sx={{
          position: 'relative',
          flex: 1.1,
          overflow: 'hidden',
          display: { xs: 'none', md: 'flex' },
          flexDirection: 'column',
          p: 6,
          color: '#fff',
          background: 'linear-gradient(150deg,#0D47A1 0%,#123772 55%,#101827 100%)',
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
            backgroundImage: 'radial-gradient(rgba(255,255,255,.10) 1px, transparent 1.4px)',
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

        {/* 로고 */}
        <Box sx={{ position: 'relative', display: 'flex', alignItems: 'center', gap: 1.5 }}>
          <Box sx={{ width: 34, height: 34, borderRadius: 2, bgcolor: '#fff', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
            <Box sx={{ width: 14, height: 14, borderRadius: '50%', border: '3px solid #1565C0' }} />
          </Box>
          <Typography sx={{ fontSize: 16, fontWeight: 600, letterSpacing: '.02em' }}>Probe</Typography>
        </Box>

        {/* 하단 브랜드 카피 */}
        <Box sx={{ position: 'relative', mt: 'auto' }}>
          <Box
            sx={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 0.9,
              px: 1.4,
              py: 0.6,
              borderRadius: 999,
              bgcolor: 'rgba(255,255,255,.12)',
              fontSize: 12,
              fontWeight: 500,
              mb: 2.5,
            }}
          >
            <Box sx={{ width: 7, height: 7, borderRadius: '50%', bgcolor: '#66BB6A' }} />
            {t('systemStatus', { n: 12 })}
          </Box>
          <Typography sx={{ fontSize: 38, fontWeight: 600, lineHeight: 1.2, mb: 1.5, letterSpacing: '-.01em' }}>
            {t('brandName')}
          </Typography>
          <Typography sx={{ fontSize: 15, lineHeight: 1.6, color: 'rgba(255,255,255,.72)', maxWidth: 380 }}>
            {t('brandTagline')}
          </Typography>
        </Box>
        <Typography sx={{ position: 'relative', mt: 5, fontSize: 12, color: 'rgba(255,255,255,.5)' }}>
          {t('copyright')}
        </Typography>
      </Box>

      {/* 우측 — 로그인 카드 */}
      <Box sx={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', p: 5, bgcolor: 'background.default' }}>
        <Box component="form" onSubmit={submit} sx={{ width: '100%', maxWidth: 360 }}>
          <Typography variant="h5" sx={{ fontWeight: 600, mb: 0.75 }}>
            {t('title')}
          </Typography>
          <Typography variant="body2" color="text.secondary" sx={{ mb: 4 }}>
            {t('subtitle')}
          </Typography>

          <TextField
            fullWidth
            size="small"
            label={t('emailOrId')}
            placeholder={t('emailPlaceholder')}
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            autoFocus
            sx={{ mb: 2.5 }}
          />

          <TextField
            fullWidth
            size="small"
            label={t('password')}
            type={showPw ? 'text' : 'password'}
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            slotProps={{
              input: {
                endAdornment: (
                  <InputAdornment position="end">
                    <Button size="small" onClick={() => setShowPw((v) => !v)} sx={{ minWidth: 0 }}>
                      {showPw ? t('hidePassword') : t('showPassword')}
                    </Button>
                  </InputAdornment>
                ),
              },
            }}
          />
          <Box sx={{ textAlign: 'right', mt: 0.5 }}>
            <Link href="#" underline="none" variant="caption">
              {t('forgotPassword')}
            </Link>
          </Box>

          <FormControlLabel
            sx={{ my: 1.5 }}
            control={<Checkbox checked={remember} onChange={(e) => setRemember(e.target.checked)} size="small" />}
            label={<Typography variant="body2">{t('keepSignedIn')}</Typography>}
          />

          {/* 개발용 역할 선택 (백엔드 연결 시 제거) */}
          <TextField
            fullWidth
            select
            size="small"
            label={t('role')}
            value={role}
            onChange={(e) => setRole(e.target.value as Role)}
            sx={{ mb: 0.75 }}
          >
            {ROLES.map((r) => (
              <MenuItem key={r} value={r}>
                {t(`roles.${r}`)}
              </MenuItem>
            ))}
          </TextField>
          <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: 2 }}>
            {t('devNote')}
          </Typography>

          {status === 'error' && (
            <Typography variant="caption" color="error" sx={{ display: 'block', mb: 1 }}>
              {authError ?? t('error')}
            </Typography>
          )}

          <Button type="submit" fullWidth variant="contained" disabled={status === 'authenticating'} sx={{ py: 1.25, fontWeight: 600 }}>
            {t('submit')}
          </Button>

          <Divider sx={{ my: 3, color: 'text.disabled', fontSize: 12 }}>{t('or')}</Divider>

          <Button
            fullWidth
            variant="outlined"
            sx={{ py: 1.1 }}
            startIcon={<Box sx={{ width: 16, height: 16, borderRadius: 1, border: '2px solid', borderColor: 'secondary.main' }} />}
          >
            {t('sso')}
          </Button>

          <Typography variant="body2" color="text.secondary" sx={{ textAlign: 'center', mt: 3.5 }}>
            {t('noAccount')}{' '}
            <Link href="#" underline="none" sx={{ fontWeight: 600 }}>
              {t('requestAdmin')}
            </Link>
          </Typography>
        </Box>
      </Box>
    </Box>
  );
}
