import { useEffect, useMemo, useState } from 'react';
import { Box, Button, Chip, Stack, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { apiClient } from '../../api/client';
import { formatDateTime } from '../../lib/dateFormat';
import { type components } from '../../api/types';
import FleetInstallFields from './FleetInstallFields';
import {
  choiceOf,
  fleetBody,
  fleetOriginOf,
  fleetProblems,
  fleetUsage,
  hasProblems,
  installLabel,
  problemsFromRefusal,
  type FleetChoice,
  type FleetChoiceData,
  type FleetOrigin,
  type FleetProblems,
} from './fleetChoice';
import { fs } from '../../theme/tokens';

type Solution = components['schemas']['Solution'];
type AuditEntry = components['schemas']['AuditEntry'];

/**
 * A live solution's fleet origin from its promotion record; `null` for a solution that is not
 * live, or until the history arrives. Reloads when the solution's `version` moves.
 *
 * The origin is kept with the solution and version it was read for and shown only for those: the
 * card stays mounted when another solution is picked, and a history that fails to load must not
 * leave the previous solution's line on this one. A failed load leaves the line out; the history
 * tab reports it.
 */
function useFleetOrigin(solution: Solution): FleetOrigin | null {
  const [read, setRead] = useState<{ key: string; origin: FleetOrigin | null } | null>(null);
  const live = solution.lifecycle === 'live';
  const key = `${solution.id}@${solution.version}`;
  useEffect(() => {
    if (!live) return;
    let cancelled = false;
    void apiClient
      .get<AuditEntry[]>(`/solutions/${solution.id}/history`)
      .then((entries) => {
        if (!cancelled) setRead({ key, origin: fleetOriginOf(entries) });
      })
      .catch(() => {
        if (!cancelled) setRead({ key, origin: null });
      });
    return () => {
      cancelled = true;
    };
  }, [live, key, solution.id]);
  return live && read?.key === key ? read.origin : null;
}

/**
 * The fleet a solution runs on, in the composition tab: the mode, the installs with their hosts,
 * and with redundancy which one is active now (after a failover the backup, not the main). A live
 * solution whose install runs another release than the one it pinned says so in a line under the
 * rows (a warning in words, not only in colour).
 * "Change fleet" opens the same fields as creation; the server takes it only while the solution
 * is stopped, so the button is locked with the reason otherwise. See ADR-082.
 */
export default function FleetCard({
  solution,
  data,
  lockedReason,
  onSave,
}: {
  solution: Solution;
  data: FleetChoiceData;
  /** Why the fleet cannot be changed now; `null` when it can. Hidden without the permission. */
  lockedReason: string | null | undefined;
  /** Saves the two fields; resolves with the error of a refused save. */
  onSave?: (body: ReturnType<typeof fleetBody>) => Promise<unknown>;
}) {
  const { t } = useTranslation('solution');
  const [open, setOpen] = useState(false);
  const main = solution.fleet_sw_instance_id ?? '';
  const backup = solution.fleet_backup_sw_instance_id ?? '';
  const active = solution.fleet_active_sw_instance_id ?? '';
  const mode = !main ? 'default' : backup ? 'redundant' : 'single';
  const host = (id: string) => data.installs.find((r) => r.id === id)?.host_name ?? '';
  const origin = useFleetOrigin(solution);
  const nameOf = (id: string) => data.solutions.find((s) => s.id === id)?.name ?? id.slice(0, 8);
  const rows = [
    { place: 'main' as const, id: main },
    ...(backup ? [{ place: 'backup' as const, id: backup }] : []),
  ].filter((row) => row.id);

  return (
    <Stack sx={{ mt: 3 }} data-testid="solution-fleet-card">
      <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1 }}>
        <Typography variant="subtitle2">{t('solutions.fleet.title')}</Typography>
        <Chip
          label={t(`solutions.fleet.mode.${mode}`)}
          color={mode === 'redundant' ? 'primary' : 'default'}
          variant="outlined"
          sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }}
          data-testid="solution-fleet-mode"
        />
        <Box sx={{ flex: 1 }} />
        {onSave && lockedReason !== undefined && (
          <Tooltip title={lockedReason ?? ''}>
            <span style={{ display: 'inline-flex' }}>
              <Button
                variant="outlined"
                color="inherit"
                size="small"
                disabled={lockedReason !== null}
                onClick={() => setOpen(true)}
                data-testid="solution-fleet-change"
              >
                {t('solutions.fleet.change')}
              </Button>
            </span>
          </Tooltip>
        )}
      </Stack>
      {rows.length > 0 && (
        <>
          <Stack
            direction="row"
            spacing={1.5}
            sx={{ px: 1, py: 0.75, bgcolor: 'probe.bgSubtle', borderBottom: 1, borderColor: 'divider' }}
          >
            <Typography variant="caption" color="text.secondary" sx={{ width: 110, flexShrink: 0 }}>
              {t('solutions.fleet.columns.place')}
            </Typography>
            <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
              {t('solutions.fleet.columns.install')}
            </Typography>
            <Typography variant="caption" color="text.secondary" sx={{ width: 160, flexShrink: 0 }}>
              {t('solutions.fleet.columns.host')}
            </Typography>
          </Stack>
          {rows.map((row) => (
            <Stack
              key={row.place}
              direction="row"
              spacing={1.5}
              alignItems="center"
              sx={{ px: 1, py: 1, borderBottom: 1, borderColor: 'divider' }}
            >
              <Stack direction="row" spacing={0.75} alignItems="center" sx={{ width: 110, flexShrink: 0 }}>
                <Typography variant="body2" sx={{ fontWeight: 600, color: 'text.secondary' }}>
                  {t(`solutions.fleet.place.${row.place}`)}
                </Typography>
              </Stack>
              <Stack direction="row" spacing={1} alignItems="center" sx={{ flex: 1, minWidth: 0 }}>
                <Typography variant="body2" noWrap>
                  {installLabel(row.id, data)}
                </Typography>
                {mode === 'redundant' && active === row.id && (
                  <Chip
                    label={t('solutions.fleet.active')}
                    color="success"
                    variant="outlined"
                    sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }}
                    data-testid="solution-fleet-active"
                  />
                )}
              </Stack>
              <Typography variant="body2" noWrap sx={{ width: 160, flexShrink: 0 }}>
                {host(row.id)}
              </Typography>
            </Stack>
          ))}
          {mode === 'redundant' && !active && (
            <Typography variant="caption" color="probe.textFaint" sx={{ px: 1, pt: 0.75 }}>
              {t('solutions.fleet.noActive')}
            </Typography>
          )}
          {(solution.fleet_sw_drift ?? []).map((drift) => (
            <Typography
              key={`${drift.host}/${drift.package}`}
              variant="caption"
              color="probe.warningText"
              sx={{ px: 1, pt: 0.75, display: 'block' }}
              data-testid="solution-fleet-drift"
            >
              {t('solutions.fleet.swDrift', { ...drift })}
            </Typography>
          ))}
        </>
      )}
      {origin && (
        <Typography
          variant="caption"
          color="probe.textFaint"
          sx={{ px: 1, pt: 0.75, display: 'block' }}
          data-testid="solution-fleet-origin"
        >
          {t(`solutions.fleet.origin.${origin.kind}`, {
            solution: origin.kind === 'inherited' ? nameOf(origin.from) : '',
            time: formatDateTime(origin.at),
          })}
        </Typography>
      )}
      {open && onSave && (
        <FleetChangeDialog solution={solution} data={data} onClose={() => setOpen(false)} onSave={onSave} />
      )}
    </Stack>
  );
}

/** "Change fleet": the creation fields, prefilled with the solution's choice. */
function FleetChangeDialog({
  solution,
  data,
  onClose,
  onSave,
}: {
  solution: Solution;
  data: FleetChoiceData;
  onClose: () => void;
  onSave: (body: ReturnType<typeof fleetBody>) => Promise<unknown>;
}) {
  const { t } = useTranslation('solution');
  const [choice, setChoice] = useState<FleetChoice>(() => choiceOf(solution));
  const [refusal, setRefusal] = useState<FleetProblems | null>(null);
  const [saving, setSaving] = useState(false);
  const usage = useMemo(() => fleetUsage(data.pairs, data.solutions, solution.id), [data, solution.id]);
  const mainRequired = solution.lifecycle === 'live';
  const problems = refusal ?? fleetProblems(choice, usage, data.installs, mainRequired);
  const blocked = hasProblems(problems)
    ? problems.missing
      ? t('solutions.fleet.missing')
      : t('solutions.fleet.blockedSave')
    : undefined;

  return (
    <FormDialogFrame
      open
      narrow
      title={t('solutions.fleet.change')}
      subtitle={solution.name}
      onClose={onClose}
      busy={saving}
      submitDisabled={!!blocked}
      footerCaption={blocked}
      onSubmit={(event) => {
        event.preventDefault();
        if (blocked) return;
        setSaving(true);
        void onSave(fleetBody(choice))
          .then((failed) => {
            if (!failed) {
              onClose();
              return;
            }
            setRefusal(problemsFromRefusal(choice, failed));
          })
          .finally(() => setSaving(false));
      }}
    >
      <FleetInstallFields
        value={choice}
        onChange={(next) => {
          setChoice(next);
          setRefusal(null);
        }}
        installs={data.installs}
        usage={usage}
        problems={problems}
        loading={data.loading}
        disabled={saving}
        mainRequired={mainRequired}
      />
    </FormDialogFrame>
  );
}
