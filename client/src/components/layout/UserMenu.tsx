import { useState } from 'react';
import { Button, Divider, Menu, MenuItem, Typography } from '@mui/material';
import { AccountCircle } from '@mui/icons-material';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { loggedOut } from '../../features/auth/authSlice';

/** AppBar 사용자 메뉴 — 이름/역할 표시 + 로그아웃. */
export default function UserMenu() {
  const { t } = useTranslation('auth');
  const user = useAppSelector((s) => s.auth.user);
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);

  if (!user) return null;

  const logout = () => {
    setAnchor(null);
    dispatch(loggedOut());
    navigate('/login', { replace: true });
  };

  return (
    <>
      <Button color="inherit" startIcon={<AccountCircle />} onClick={(e) => setAnchor(e.currentTarget)}>
        {user.name}
      </Button>
      <Menu anchorEl={anchor} open={Boolean(anchor)} onClose={() => setAnchor(null)}>
        <MenuItem disabled>
          <Typography variant="caption">{t(`roles.${user.role}`)}</Typography>
        </MenuItem>
        <Divider />
        <MenuItem onClick={logout}>{t('logout')}</MenuItem>
      </Menu>
    </>
  );
}
