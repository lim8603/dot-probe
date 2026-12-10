import { ToggleButton, ToggleButtonGroup } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { RUN_MODES, type RunMode, type SwInstanceRow } from './runMode';
import PickField from '../../components/master/PickField';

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
    <PickField
      name={t(`solutions.simulator.${which}`)}
      label={t(`solutions.simulator.${which}`)}
      // The label marks it required; no red field is pushed at someone who has not chosen yet.
      // What actually blocks is start, and then the server names the missing field.
      required={required}
      // A value outside the candidates (another organization, a deleted install) shows empty but
      // the saved value is left alone.
      value={!value || items.some((r) => r.id === value) ? value : ''}
      onChange={(id) => onChange?.(id)}
      // The closed field shows the name only, so the host does not push it out of a narrow field;
      // the open list shows the host, and a host typed in finds its install.
      options={items.map((row) => ({ id: row.id, label: nameOf(row), hint: row.host_name }))}
      noOptionsText={loading ? t('solutions.simulator.loading') : t('solutions.simulator.none')}
      disabled={disabled || loading}
      // The label already says required; the helper text does not repeat it.
      helperText={loading ? t('solutions.simulator.loading') : undefined}
      testId={`solution-sim-${which}`}
      // A zero basis lets the two fields share a row.
      sx={{ flex: '1 1 0', minWidth: 160 }}
    />
  );
}
