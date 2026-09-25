import { MenuItem, Stack, TextField, ToggleButton, ToggleButtonGroup, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { RUN_MODES, type RunMode, type SwInstanceRow } from './runMode';

/**
 * Run mode display: simulation or live (ADR-070). Read-only: going live happens only
 * through the promotion gate (`promote` sets both `lifecycle` and `environment_profile`).
 * Flipping a draft's profile to live by hand would reach a dead end where neither start nor
 * promote works: start is refused with "pass the gate first", and promote sets the profile
 * itself anyway.
 *
 * The axis is not hidden: both options are shown with the current one marked, and the
 * screen says where the way to change it is.
 */
export function RunModeSegment({
  value,
  size = 'small',
}: {
  value: RunMode;
  size?: 'small' | 'medium';
}) {
  const { t } = useTranslation('solution');
  return (
    <ToggleButtonGroup
      exclusive
      size={size}
      value={value}
      disabled
      data-testid="solution-run-mode"
    >
      {RUN_MODES.map((mode) => (
        <ToggleButton key={mode} value={mode} sx={{ px: 1.5 }}>
          {t(`solutions.runMode.${mode}`)}
        </ToggleButton>
      ))}
    </ToggleButtonGroup>
  );
}

/**
 * One simulator field, required in simulation mode: a solution with an empty one cannot
 * start (server 422), and the field says so up front. There is no "none" item: empty is
 * not a choice but a state that gets refused.
 */
export function SimulatorSelect({
  which,
  value,
  onChange,
  items,
  loading,
  disabled = false,
  required = true,
}: {
  which: 'order' | 'robot';
  value: string;
  onChange?: (next: string) => void;
  items: SwInstanceRow[];
  loading: boolean;
  disabled?: boolean;
  required?: boolean;
}) {
  const { t } = useTranslation('solution');
  const nameOf = (row: SwInstanceRow) =>
    [row.package_name, row.release_version].filter(Boolean).join(' ') || row.host_name;
  return (
    <TextField
      select
      label={t(`solutions.simulator.${which}`)}
      // The label marks it required; no red field is pushed at someone who has not chosen yet.
      // What actually blocks is start, and then the server names the missing field.
      required={required}
      // A value outside the candidates (another organization, a deleted install) shows empty but
      // the saved value is left alone.
      value={!value || items.some((r) => r.id === value) ? value : ''}
      disabled={disabled || loading}
      // The label already says required; the helper text does not repeat it.
      helperText={loading ? t('solutions.simulator.loading') : undefined}
      onChange={(event) => onChange?.(event.target.value)}
      slotProps={{
        htmlInput: { 'data-testid': `solution-sim-${which}` },
        // The closed field shows the name only, so the host does not push it out of a narrow field;
        // the open list shows the host.
        select: {
          renderValue: (selected) => {
            const row = items.find((r) => r.id === selected);
            return row ? nameOf(row) : '';
          },
        },
      }}
      // The theme default `fullWidth` sets the basis to 100%; a zero basis lets the two fields share a row.
      sx={{ flex: '1 1 0', minWidth: 160 }}
    >
      {items.length === 0 && (
        <MenuItem value="" disabled>
          {loading ? t('solutions.simulator.loading') : t('solutions.simulator.none')}
        </MenuItem>
      )}
      {items.map((row) => (
        <MenuItem key={row.id} value={row.id}>
          {/* Name first; the host shrinks when space runs short. */}
          <Stack direction="row" alignItems="baseline" spacing={1} sx={{ width: '100%', minWidth: 0 }}>
            <Typography variant="body2" noWrap sx={{ flex: '0 1 auto', minWidth: 0 }}>
              {nameOf(row)}
            </Typography>
            <Typography variant="caption" color="probe.textFaint" noWrap sx={{ flex: '1 1 0', minWidth: 0, textAlign: 'right' }}>
              {row.host_name}
            </Typography>
          </Stack>
        </MenuItem>
      ))}
    </TextField>
  );
}
