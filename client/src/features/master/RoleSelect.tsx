import { Box, ListSubheader, MenuItem, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';
import { SERVER_ROLES, SERVER_ROLES_ASCENDING, type ServerRole } from './serverRoles';

/**
 * Role as a select, the same wherever an account is given one. Roles above the viewer's
 * own are listed but cannot be picked, each marked "locked" in words rather than by colour. Why
 * they are locked is said at the foot of the open list, the moment a role is being chosen, not
 * under the field all the time: a locked role cannot be picked, so the form never refuses one.
 */
export default function RoleSelect({
  value,
  onChange,
  withinReach,
  selfRoleLabel,
}: {
  value: string;
  onChange: (role: ServerRole) => void;
  withinReach: (role: string) => boolean;
  selfRoleLabel: string;
}) {
  const { t } = useTranslation('solution');
  const anyLocked = SERVER_ROLES.some((role) => !withinReach(role));
  return (
    <TextField
      select
      fullWidth
      required
      label={t('users.form.role')}
      value={value}
      onChange={(event) => onChange(event.target.value as ServerRole)}
    >
      {SERVER_ROLES_ASCENDING.map((role) => {
        const locked = !withinReach(role);
        return (
          <MenuItem key={role} value={role} disabled={locked}>
            {t(`users.roles.${role}`)}
            {locked && (
              <Box component="span" sx={{ ml: 0.75, fontSize: fs.badge, fontWeight: 700 }}>
                {t('users.form.roleLocked')}
              </Box>
            )}
          </MenuItem>
        );
      })}
      {anyLocked && (
        <ListSubheader data-role-lock-note sx={{ lineHeight: 1.5, py: 1, fontSize: fs.help, whiteSpace: 'normal', maxWidth: 320 }}>
          {t('users.form.roleLockNote', { role: selfRoleLabel })}
        </ListSubheader>
      )}
    </TextField>
  );
}
