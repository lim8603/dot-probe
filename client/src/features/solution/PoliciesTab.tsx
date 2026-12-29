import { useMemo, useState, type ReactNode } from 'react';
import { Box, MenuItem, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import type { components } from '../../api/generated';
import AdvancedToggle from '../../components/CrudTable/AdvancedToggle';
import { CardRow, CardValue } from '../../components/master/CardRow';
import HintLabel from '../../components/master/HintLabel';
import NumberField from '../../components/master/NumberField';
import PickField from '../../components/master/PickField';
import { COMBO_CHEVRON_LEFT_SX, PICK_CHEVRON_LEFT_SX } from '../../components/master/fieldStyles';
import { formatDateTime } from '../../lib/dateFormat';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import {
  POLICY_GROUPS,
  policyOptionShown,
  policyToSave,
  policyValuesOf,
  unknownPolicyKeys,
  type PolicyKey,
  type PolicyOption,
  type PolicyProblem,
  type PolicyValues,
} from './policyForm';
import { putAwayPortProblem, putAwayPorts } from './putAwayPort';
import { fromMilli, routeCostRows, type RouteCostBody, type RouteCostRow } from './routeCost';
import type { AppliedPolicy } from './useAppliedPolicy';

type Solution = components['schemas']['Solution'];

const LABEL_WIDTH = 220;
/** One width for every input, so the rows end on one line whatever the option. */
const INPUT_WIDTH = 260;

/**
 * The policy tab: the solution's site options as a form, one row per option in four groups.
 *
 * A draft being edited changes them here; otherwise the same rows read. A running solution's
 * fleet is asked what it acts on, and a row whose value there differs says so under it. The JSON
 * the solution stores (or, while editing, the one Save will send) folds at the end, where keys no
 * option reads can still be seen.
 */
export default function PoliciesTab({
  solution,
  values,
  problems,
  refused,
  onChange,
  applied,
}: {
  solution: Solution;
  /** The draft's values while editing; `null` reads the stored document. */
  values: PolicyValues | null;
  problems: Partial<Record<PolicyKey, PolicyProblem>>;
  /** A save refusal about the policy that names no option, in the server's words. */
  refused: string | null;
  onChange: (key: PolicyKey, value: string | number) => void;
  applied: AppliedPolicy;
}) {
  const { t } = useTranslation('solution');
  // Option words are looked up by the option's dotted key; policyForm.test.ts checks every one exists.
  const tOption = t as unknown as (key: string) => string;
  const [rawOpen, setRawOpen] = useState(false);
  const stored = solution.policy_json ?? {};
  const editing = values !== null;
  const shown = values ?? policyValuesOf(stored);
  const inEffect = applied.state === 'ok' ? policyValuesOf(applied.body.policy) : null;
  const unknown = unknownPolicyKeys(stored);
  const optionKey = (key: PolicyKey) => `detail.policies.options.${key}`;
  const layout = useOverlayDocument(solution.id);
  const ports = useMemo(
    () => putAwayPorts(layout.doc, (way) => t(`port.directionOption.${way}`)),
    [layout.doc, t],
  );
  const portName = (id: string) => layout.doc.ports.find((p) => p.id === id)?.label || id;

  const format = (option: PolicyOption, value: string | number) => {
    switch (option.input.kind) {
      case 'choice':
        return tOption(`${optionKey(option.key)}.values.${String(value)}`);
      case 'soc':
        return `${Math.round(Number(value) * 1000) / 10} ${t('detail.policies.unit.percent')}`;
      case 'seconds':
      case 'nodes':
        return `${value} ${t(`detail.policies.unit.${option.input.kind}`)}`;
      case 'port':
        return value === '' ? t('detail.policies.noPort') : portName(String(value));
    }
  };

  const input = (option: PolicyOption) => {
    const label = tOption(`${optionKey(option.key)}.label`);
    const value = shown[option.key];
    const error = Boolean(problems[option.key]);
    if (option.input.kind === 'choice') {
      return (
        <TextField
          select
          size="small"
          value={value}
          error={error}
          onChange={(e) => onChange(option.key, e.target.value)}
          sx={{ width: INPUT_WIDTH, ...COMBO_CHEVRON_LEFT_SX }}
          slotProps={{ htmlInput: { 'aria-label': label, 'data-policy-field': option.key } }}
        >
          {option.input.options.map((word) => (
            <MenuItem key={word} value={word}>
              {tOption(`${optionKey(option.key)}.values.${word}`)}
            </MenuItem>
          ))}
        </TextField>
      );
    }
    if (option.input.kind === 'port') {
      return (
        <PickField
          value={String(value)}
          onChange={(id) => onChange(option.key, id)}
          options={ports}
          name={label}
          noneLabel={t('detail.policies.noPort')}
          noOptionsText={layout.loadError ?? undefined}
          unlistedLabel={portName}
          error={error}
          testId={`policy-${option.key}`}
          sx={{ width: INPUT_WIDTH, ...PICK_CHEVRON_LEFT_SX }}
        />
      );
    }
    const soc = option.input.kind === 'soc';
    const unit = option.input.kind === 'soc' ? 'percent' : option.input.kind;
    return (
      <Box sx={{ width: INPUT_WIDTH }}>
        <NumberField
          value={soc ? Number(value) * 100 : Number(value)}
          // An emptied field goes back to the default rather than to nothing.
          onCommit={(next) => onChange(option.key, next === null ? option.def : soc ? next / 100 : next)}
          unit={t(`detail.policies.unit.${unit}`)}
          readOnly={false}
          ariaLabel={label}
          testId={`policy-${option.key}`}
          min={0}
        />
      </Box>
    );
  };

  // Crash-loop quarantine is decided at boot from the policy of the handover before, so this run's
  // decision may differ from the policy the fleet holds now; it is told, with what made it, under its
  // option when it differs from the value shown.
  const boot = applied.state === 'ok' ? applied.body.boot_quarantine : null;
  const bootValue = boot ? (boot.on ? 'on' : 'off') : null;

  // The lines under a row appear only when there is something to say now: the value cannot be
  // saved, the fleet acts on another one, or this boot decided another one.
  const row = (option: PolicyOption) => {
    const problem = problems[option.key];
    const effect = inEffect?.[option.key];
    const differs = effect !== undefined && effect !== shown[option.key];
    // Nothing is said of a port while the layout is not read: every port would be missing from it.
    const portProblem =
      option.input.kind === 'port' && !layout.loading && layout.loadError === null
        ? putAwayPortProblem(layout.doc, shown)
        : null;
    const bootDiffers = option.key === 'restart.quarantine' && boot && bootValue !== shown[option.key];
    return (
      <Box key={option.key} data-policy-row={option.key}>
        <CardRow
          labelWidth={LABEL_WIDTH}
          label={
            <HintLabel
              label={tOption(`${optionKey(option.key)}.label`)}
              hint={
                <>
                  {tOption(`${optionKey(option.key)}.hint`)}
                  <br />
                  {t('detail.policies.default', { value: format(option, option.def) })}
                </>
              }
            />
          }
        >
          {editing ? input(option) : <CardValue dim={false}>{format(option, shown[option.key])}</CardValue>}
        </CardRow>
        {(problem || differs) && (
          <Typography
            data-policy-note={problem ? 'invalid' : 'applied'}
            sx={{ textAlign: 'right', fontSize: fs.help, color: problem ? 'probe.errorText' : 'probe.warningText', fontVariantNumeric: 'tabular-nums' }}
          >
            {problem
              ? t(`detail.policies.invalid.${problem}`)
              : t('detail.policies.applied', { value: format(option, effect as string | number) })}
          </Typography>
        )}
        {portProblem && (
          <Typography data-policy-note="port" sx={{ textAlign: 'right', fontSize: fs.help, color: 'probe.warningText' }}>
            {t(`detail.policies.port.${portProblem}`)}
          </Typography>
        )}
        {bootDiffers && boot && bootValue && (
          <Typography
            data-policy-note="boot"
            sx={{ textAlign: 'right', fontSize: fs.help, color: 'probe.warningText' }}
          >
            {t('detail.policies.boot', {
              value: format(option, bootValue),
              from: t(`detail.policies.bootFrom.${boot.from}`, { defaultValue: boot.from }),
            })}
          </Typography>
        )}
      </Box>
    );
  };

  // Lines of the moment above the form: where the fleet's values stand, and keys nothing reads.
  const notes: { key: string; text: string; tone: 'text.secondary' | 'probe.warningText' | 'probe.errorText' }[] = [];
  if (refused) notes.push({ key: 'refused', text: t('detail.policies.refused', { reason: refused }), tone: 'probe.errorText' });
  if (applied.state === 'ok') {
    const at = applied.body.applied_at_ms;
    if (at != null) notes.push({ key: 'applied', text: t('detail.policies.appliedAt', { time: formatDateTime(at) }), tone: 'text.secondary' });
    if (applied.body.ignored.length > 0) {
      notes.push({ key: 'ignored', text: t('detail.policies.ignored', { keys: applied.body.ignored.join(', ') }), tone: 'probe.warningText' });
    }
  } else if (applied.state === 'other') {
    notes.push({ key: 'other', text: t('detail.policies.appliedOther'), tone: 'text.secondary' });
  } else if (applied.state === 'noSession') {
    notes.push({ key: 'noSession', text: t('detail.policies.appliedNoSession'), tone: 'probe.warningText' });
  } else if (applied.state === 'failed') {
    notes.push({ key: 'failed', text: t('detail.policies.appliedFailed', { reason: applied.reason }), tone: 'probe.warningText' });
  }
  if (unknown.length > 0) {
    notes.push({
      key: 'unknown',
      text: t(editing ? 'detail.policies.unknownEditing' : 'detail.policies.unknownStored', { keys: unknown.join(', ') }),
      tone: 'probe.warningText',
    });
  }

  const raw = editing ? policyToSave(stored, shown) : stored;

  return (
    <Stack spacing={2.5} sx={{ maxWidth: LABEL_WIDTH + INPUT_WIDTH + 240 }} data-testid="policy-form">
      {notes.length > 0 && (
        <Stack spacing={0.5}>
          {notes.map((n) => (
            <Typography key={n.key} variant="body2" data-policy-status={n.key} sx={{ color: n.tone }}>
              {n.text}
            </Typography>
          ))}
        </Stack>
      )}
      {POLICY_GROUPS.map(({ group, options }) => (
        <Stack key={group} spacing={0.5} data-policy-group={group}>
          <Typography variant="subtitle2">{t(`detail.policies.groups.${group}`)}</Typography>
          {options.filter((o) => policyOptionShown(o, shown, problems[o.key])).map(row)}
        </Stack>
      ))}
      {applied.state === 'ok' && <RouteCostGroup cost={applied.body.route_cost} />}
      <Box>
        <AdvancedToggle open={rawOpen} label={t('detail.policies.raw')} onToggle={() => setRawOpen((o) => !o)} />
        {rawOpen && (
          <Box
            component="pre"
            data-testid="policy-raw"
            sx={{ m: 0, mt: 1, p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1, fontFamily: MONO_FONT, fontSize: fs.body, overflow: 'auto' }}
          >
            {JSON.stringify(raw, null, 2)}
          </Box>
        )}
      </Box>
    </Stack>
  );
}

/**
 * How the running fleet costs routes, read-only. No policy sets it: the fleet's deployment does, so
 * a solution cannot change it, but it decides which way robots drive as much as the options above.
 * The congestion weights fold, as only a route costed by time reads them. See ADR-109.
 */
function RouteCostGroup({ cost }: { cost: RouteCostBody }) {
  const { t } = useTranslation('solution');
  const [busyOpen, setBusyOpen] = useState(false);
  const rows = routeCostRows(cost);
  const base = 'detail.policies.routeCost';
  const seconds = t('detail.policies.unit.seconds');

  const line = (r: RouteCostRow, label: string, hint: ReactNode, value: string) => (
    <Box key={r.key} data-route-cost-row={r.key}>
      <CardRow labelWidth={LABEL_WIDTH} label={<HintLabel label={label} hint={hint} />}>
        <CardValue dim={false}>{value}</CardValue>
      </CardRow>
    </Box>
  );
  const main: ReactNode[] = [];
  const busy: ReactNode[] = [];
  for (const r of rows) {
    if (r.key === 'by') {
      main.push(line(r, t(`${base}.by.label`), t(`${base}.by.hint`), t(`${base}.by.values.${r.by}`)));
    } else if ('drive' in r) {
      const hint = (
        <>
          {t(`${base}.${r.key}.hint`)}
          <br />
          {t(`${base}.driveHint`)}
        </>
      );
      const value = t(`${base}.drive`, {
        cruise: fromMilli(r.drive.cruise_mm_s),
        turn: fromMilli(r.drive.turn_ms_per_rad),
        stop: fromMilli(r.drive.stop_ms),
      });
      main.push(line(r, t(`${base}.${r.key}.label`), hint, value));
    } else {
      busy.push(line(r, t(`${base}.busy.${r.key}.label`), t(`${base}.busy.${r.key}.hint`), `${fromMilli(r.ms)} ${seconds}`));
    }
  }

  return (
    <Stack spacing={0.5} data-policy-group="routeCost">
      <Typography variant="subtitle2">{t(`${base}.title`)}</Typography>
      <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t(`${base}.note`)}</Typography>
      {main}
      {busy.length > 0 && (
        <Box>
          <AdvancedToggle open={busyOpen} label={t(`${base}.busy.title`)} onToggle={() => setBusyOpen((o) => !o)} />
          {busyOpen && busy}
        </Box>
      )}
    </Stack>
  );
}
