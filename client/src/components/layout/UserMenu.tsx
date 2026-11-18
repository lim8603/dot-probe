import { useState } from 'react';
import { Button, Checkbox, Divider, ListItemIcon, Menu, MenuItem, Typography } from '@mui/material';
import { AccountCircle } from '../icons';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { logout as logoutSession } from '../../features/auth/authSlice';
import { bellWarningsToggled } from '../../features/ui/uiSlice';

/** App bar user menu: name and role, this browser's display choices, and logout. */
export default function UserMenu() {
  const { t } = useTranslation('auth');
  const { t: tc } = useTranslation();
  const user = useAppSelector((s) => s.auth.user);
  const bellExcludesWarnings = useAppSelector((s) => s.ui.bellExcludesWarnings);
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);

  if (!user) return null;

  const logout = () => {
    setAnchor(null);
    void dispatch(logoutSession());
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
        <MenuItem
          role="menuitemcheckbox"
          aria-checked={bellExcludesWarnings}
          onClick={() => dispatch(bellWarningsToggled())}
          data-testid="bell-excludes-warnings"
        >
          <ListItemIcon>
            <Checkbox checked={bellExcludesWarnings} size="small" sx={{ p: 0 }} tabIndex={-1} disableRipple />
          </ListItemIcon>
          {tc('app.bellExcludesWarnings')}
        </MenuItem>
        <Divider />
        <MenuItem onClick={logout}>{t('logout')}</MenuItem>
      </Menu>
    </>
  );
}
