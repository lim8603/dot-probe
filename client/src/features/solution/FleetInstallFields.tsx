import {
  FormControlLabel,
  Radio,
  Stack,
  Switch,
  Tooltip,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';

import {
  toggledRedundancy,
  type FleetChoice,
  type FleetProblem,
  type FleetProblems,
  type FleetSlot,
  type FleetUsage,
} from './fleetChoice';
import { simulatorLabel, type SwInstanceRow } from './runMode';
import PickField from '../../components/master/PickField';

/**
 * The fleet a solution runs on: one install, or with redundancy two and which is the main.
 * Empty without redundancy is the fleet at the server's configured address, which a live solution
 * cannot leave it at (`mainRequired`, ADR-082). A broken rule shows as a line under the field
 * it concerns. See ADR-082.
 */
export default function FleetInstallFields({
  value,
  onChange,
  installs,
  usage,
  problems,
  loading,
  disabled = false,
  mainRequired = false,
}: {
  value: FleetChoice;
  onChange: (next: FleetChoice) => void;
  installs: SwInstanceRow[];
  usage: FleetUsage;
  problems: FleetProblems;
  loading: boolean;
  disabled?: boolean;
  mainRequired?: boolean;
}) {
  const { t } = useTranslation('solution');
  const label = (id: string) => {
    const row = installs.find((r) => r.id === id);
    return row ? simulatorLabel(row) : id.slice(0, 8);
  };
  const tail = (id: string) => {
    const owner = usage.liveBy.get(id);
    const member = usage.pairOf.get(id);
    if (owner) {
      return member
        ? t(`solutions.fleet.tail.${member.isMain ? 'livePairMain' : 'livePairBackup'}`, { solution: owner.solution })
        : t('solutions.fleet.tail.live', { solution: owner.solution });
    }
    if (member?.mine) return t('solutions.fleet.tail.mine');
    if (member) {
      return t(`solutions.fleet.tail.${member.isMain ? 'pairMain' : 'pairBackup'}`, {
        solution: member.solution || member.pair,
      });
    }
    return usage.aloneBy.get(id) ?? '';
  };
  const problemText = (problem: FleetProblem | undefined) => {
    if (!problem) return undefined;
    const { code, params } = problem;
    const key = code === 'fleet_in_pair_alone' && !params.solution ? `${code}_held` : code;
    return t(`solutions.fleet.refusal.${key}`, {
      ...params,
      role:
        params.role === 'main'
          ? t('solutions.fleet.role.main')
          : params.role === 'backup'
            ? t('solutions.fleet.role.backup')
            : '',
      install: params.install ? label(params.install) : '',
      defaultValue: code,
    });
  };

  const slots: FleetSlot[] = value.redundant ? ['first', 'second'] : ['first'];
  // Redundancy needs both combos chosen, and a live solution its main: neither offers "none".
  const mustChoose = value.redundant || mainRequired;
  // Another live solution's installs are its background's live fleet: the server refuses them
  // to everyone else, so they show greyed with their owner rather than as a choice that fails.
  const anyLiveReserved = installs.some((row) => usage.liveBy.has(row.id));
  return (
    <Stack spacing={0.75} data-testid="solution-fleet">
      <Stack direction="row" alignItems="center" justifyContent="space-between">
        {/* Kept on one line: Korean breaks between any two syllables, so a flex row could squeeze it to one. */}
        <Typography variant="caption" color="probe.textFaint" sx={{ fontWeight: 600, flex: 'none', whiteSpace: 'nowrap' }}>
          {t('solutions.fleet.title')}
        </Typography>
        {/*
         * Not a FormControlLabel: the theme spreads a dialog's switch rows across the full width, and
         * this switch sits at the end of the title row instead. The input carries its own name.
         */}
        <Stack direction="row" alignItems="center" spacing={0.5} sx={{ flex: 'none' }}>
          <Typography variant="caption" aria-hidden color={disabled ? 'text.disabled' : undefined}>
            {t('solutions.fleet.redundancy')}
          </Typography>
          <Switch
            size="small"
            disabled={disabled}
            checked={value.redundant}
            onChange={() => onChange(toggledRedundancy(value))}
            slotProps={{ input: { 'aria-label': t('solutions.fleet.redundancy') } }}
            data-testid="solution-fleet-redundant"
          />
        </Stack>
      </Stack>
      {slots.map((slot, index) => {
        const error = problemText(problems[slot] ?? (value.main === slot ? problems.main : undefined));
        return (
          <Stack key={slot} direction="row" spacing={1} alignItems="flex-start">
            {/*
             * Empty is the server's configured address until a pair needs both fields chosen; an
             * install another solution runs live is listed but cannot be picked.
             */}
            <PickField
              value={value[slot]}
              onChange={(id) => onChange({ ...value, [slot]: id })}
              options={installs.map((row) => ({
                id: row.id,
                label: simulatorLabel(row),
                hint: tail(row.id),
                disabled: usage.liveBy.has(row.id),
              }))}
              name={value.redundant ? t('solutions.fleet.slot', { n: index + 1 }) : t('solutions.fleet.title')}
              label={value.redundant ? t('solutions.fleet.slot', { n: index + 1 }) : t('solutions.fleet.title')}
              placeholder={mustChoose ? t('solutions.fleet.choose') : undefined}
              noneLabel={mustChoose ? undefined : t('solutions.fleet.default')}
              disabled={disabled || loading}
              error={!!error}
              helperText={error ?? (loading ? t('solutions.fleet.loading') : undefined)}
              testId={`solution-fleet-${slot}`}
              sx={{ flex: '1 1 0', minWidth: 0 }}
            />
            {value.redundant && (
              <Tooltip title={t('solutions.fleet.mainHint')}>
                <FormControlLabel
                  sx={{ flex: 'none', mt: 1, mr: 0 }}
                  disabled={disabled}
                  label={<Typography variant="caption">{t('solutions.fleet.main')}</Typography>}
                  control={
                    <Radio
                      size="small"
                      checked={value.main === slot}
                      onChange={() => onChange({ ...value, main: slot })}
                      slotProps={{ input: { 'aria-label': t('solutions.fleet.mainOf', { n: index + 1 }) } }}
                      data-testid={`solution-fleet-main-${slot}`}
                    />
                  }
                />
              </Tooltip>
            )}
          </Stack>
        );
      })}
      {anyLiveReserved && (
        <Typography variant="caption" color="probe.textFaint" data-testid="solution-fleet-live-help">
          {t('solutions.fleet.liveReservedHelp')}
        </Typography>
      )}
    </Stack>
  );
}
