import { useState } from 'react';
import {
  Alert,
  Box,
  Button,
  MenuItem,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Link as RouterLink } from 'react-router-dom';
import { useTranslation } from 'react-i18next';

import type { components } from '../../api/types';
import { CheckCircle, RadioButtonUnchecked, WarningAmber } from '../../components/icons';
import { CardRow } from '../../components/master/CardRow';
import HintLabel from '../../components/master/HintLabel';
import { COMBO_CHEVRON_LEFT_SX, RIGHT_INPUT } from '../../components/master/fieldStyles';
import { unitAdornment } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import StopFleetDialog from '../master/StopFleetDialog';
import { SOFTWARE_PATH, type SoftwareLink } from '../master/softwareScope';
import type { PairSide } from './fleetPairs';
import {
  HA_DBS,
  HA_MODES,
  SIDES,
  backupMayBeStarted,
  ignoredBy,
  leaseOf,
  noneAfterOutage,
  otherSide,
  outOfReach,
  roleOf,
  rolloutOf,
  runsAsSaved,
  startedInPlace,
  type FleetAnswer,
  type PairFacts,
  type PairSettings,
  type RolloutStep,
  type RunningPairSettings,
} from './pairSettings';

type FleetPair = components['schemas']['FleetPair'];

/** The settings as typed: the lease length stays text until the save judges it. */
export interface SettingsDraft {
  /** Empty until chosen, on a pair whose settings were never saved: "off" there is a choice as well. */
  ha: PairSettings['ha'] | '';
  ha_db: PairSettings['ha_db'];
  lease: string;
}

const ROWS = ['ha', 'ha_db', 'lease'] as const;
type Row = (typeof ROWS)[number];

const LABEL_WIDTH = 168;

const hostOf = (pair: FleetPair, side: PairSide) => (side === 'main' ? pair.main_host : pair.backup_host);
const installOf = (pair: FleetPair, side: PairSide) => (side === 'main' ? pair.main_install_id : pair.backup_install_id);

/**
 * A pair's failover settings: what is saved beside what each fleet runs on, and, while the two differ,
 * the order that brings the saved ones to both hosts.
 *
 * Saving applies nothing: the settings go with the next install of each fleet. So the two are never
 * shown as one value, a fleet that does not answer reads as unknown, and "applied" is said only when
 * both fleets say so themselves.
 */
export default function PairSettingsSection({
  pair,
  facts,
  draft,
  leaseRefused,
  onDraft,
  canOperate,
  onActed,
}: {
  pair: FleetPair;
  facts: PairFacts;
  /** The settings being edited; `undefined` reads. */
  draft: SettingsDraft | undefined;
  /** The last save found the typed lease length outside what is taken. */
  leaseRefused: boolean;
  onDraft: (draft: SettingsDraft) => void;
  canOperate: boolean;
  /** A step was done here: read the facts again. */
  onActed: () => void;
}) {
  const { t } = useTranslation('solution');
  const hasInstalls = !!pair.main_install_id && !!pair.backup_install_id;
  return (
    <Stack spacing={1} data-pair-settings>
      <Typography sx={{ fontSize: fs.body, fontWeight: 600, color: 'text.secondary' }}>{t('fleetPairs.settings.title')}</Typography>
      {!hasInstalls ? (
        <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>{t('server.fleet_pair.no_installs')}</Typography>
      ) : draft ? (
        <SettingsEditor pair={pair} draft={draft} leaseRefused={leaseRefused} onDraft={onDraft} />
      ) : (
        <>
          <SettingsTable pair={pair} facts={facts} />
          <Standing pair={pair} facts={facts} canOperate={canOperate} onActed={onActed} />
        </>
      )}
    </Stack>
  );
}

function SettingsEditor({
  pair,
  draft,
  leaseRefused,
  onDraft,
}: {
  pair: FleetPair;
  draft: SettingsDraft;
  leaseRefused: boolean;
  onDraft: (draft: SettingsDraft) => void;
}) {
  const { t } = useTranslation('solution');
  const range = { min: pair.min_lease_ttl_secs, max: pair.max_lease_ttl_secs };
  const bad = leaseRefused && leaseOf(draft.lease, pair) === null;
  const label = (row: Row) => (
    <HintLabel label={t(`fleetPairs.settings.${row}.label`)} hint={t(`fleetPairs.settings.${row}.hint`)} />
  );
  return (
    <Stack>
      <CardRow labelWidth={LABEL_WIDTH} label={label('ha')}>
        <TextField
          select
          fullWidth
          value={draft.ha}
          onChange={(e) => onDraft({ ...draft, ha: e.target.value as PairSettings['ha'] })}
          sx={COMBO_CHEVRON_LEFT_SX}
          slotProps={{ select: { SelectDisplayProps: { 'aria-label': t('fleetPairs.settings.ha.label') } } }}
        >
          {HA_MODES.map((mode) => (
            <MenuItem key={mode} value={mode}>
              {t(`fleetPairs.settings.ha.${mode}`)}
            </MenuItem>
          ))}
        </TextField>
      </CardRow>
      {/* A single fleet uses neither of the others. */}
      {draft.ha !== 'off' && draft.ha !== '' && (
        <>
          <CardRow labelWidth={LABEL_WIDTH} label={label('ha_db')}>
            <TextField
              select
              fullWidth
              value={draft.ha_db}
              onChange={(e) => onDraft({ ...draft, ha_db: e.target.value as PairSettings['ha_db'] })}
              sx={COMBO_CHEVRON_LEFT_SX}
              slotProps={{ select: { SelectDisplayProps: { 'aria-label': t('fleetPairs.settings.ha_db.label') } } }}
            >
              {HA_DBS.map((db) => (
                <MenuItem key={db} value={db}>
                  {t(`fleetPairs.settings.ha_db.${db}`)}
                </MenuItem>
              ))}
            </TextField>
          </CardRow>
          <CardRow labelWidth={LABEL_WIDTH} label={label('lease')}>
            <TextField
              fullWidth
              value={draft.lease}
              error={bad}
              onChange={(e) => onDraft({ ...draft, lease: e.target.value })}
              slotProps={{
                htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'numeric', 'aria-label': t('fleetPairs.settings.lease.label') },
                input: { endAdornment: unitAdornment(t('fleetPairs.settings.seconds')) },
              }}
            />
          </CardRow>
          {bad && (
            <Typography role="alert" sx={{ textAlign: 'right', fontSize: fs.help, color: 'probe.errorText' }}>
              {t('server.fleet_pair.settings_refused', range)}
            </Typography>
          )}
        </>
      )}
      {/* On one shared database a host taken away leaves nothing behind, and either fleet may be started. */}
      {draft.ha === 'off' && draft.ha_db === 'replicated' && (
        <Stack data-pair-off-notes spacing={0.5} sx={{ mt: 0.75, color: 'text.secondary' }}>
          {!backupMayBeStarted(pair) && (
            <Typography data-pair-off-never-on sx={{ fontSize: fs.help, color: 'probe.warningText' }}>
              {t('fleetPairs.settings.offNeverOn')}
            </Typography>
          )}
          <Typography sx={{ fontSize: fs.help }}>{t('fleetPairs.settings.offUpgrade')}</Typography>
          <Typography sx={{ fontSize: fs.help }}>{t('fleetPairs.settings.offForGood')}</Typography>
        </Stack>
      )}
      <Typography data-pair-settings-later sx={{ mt: 0.75, fontSize: fs.help, color: 'text.secondary' }}>
        {t('fleetPairs.settings.later')}
      </Typography>
    </Stack>
  );
}

/** The saved settings and what each fleet runs on, side by side. */
function SettingsTable({ pair, facts }: { pair: FleetPair; facts: PairFacts }) {
  const { t } = useTranslation('solution');
  const word = (row: Row, of: PairSettings | RunningPairSettings): string => {
    if (row === 'ha') return t(`fleetPairs.settings.ha.${of.ha}`);
    if (of.ha === 'off') return '—';
    if (row === 'ha_db') return of.ha_db ? t(`fleetPairs.settings.ha_db.${of.ha_db}`) : '—';
    return of.lease_ttl_secs == null ? '—' : t('fleetPairs.settings.secs', { secs: of.lease_ttl_secs });
  };
  const running = (row: Row, fleet: FleetAnswer) => {
    if (fleet.state === 'loading') return <Faint>{t('fleetPairs.settings.reading')}</Faint>;
    if (fleet.state === 'unknown') return <Faint>{t('fleetPairs.settings.unknown')}</Faint>;
    const on = fleet.status.pair_settings;
    const value = word(row, on);
    // With either of the two off, that is the difference; the rows below would only say it again.
    const single = on.ha === 'off' || pair.settings?.ha === 'off';
    const differs = !!pair.settings && value !== word(row, pair.settings) && (row === 'ha' || !single);
    if (!differs) return value;
    return (
      <Stack component="span" direction="row" spacing={0.5} alignItems="center" justifyContent="flex-end" data-pair-differs>
        <WarningAmber sx={{ fontSize: 14, color: 'warning.main' }} titleAccess={t('fleetPairs.settings.differs')} />
        <span>{value}</span>
      </Stack>
    );
  };
  return (
    <Table size="small" aria-label={t('fleetPairs.settings.title')} sx={{ tableLayout: 'fixed' }}>
      <TableHead>
        <TableRow>
          <TableCell sx={{ width: 156 }} />
          <TableCell align="right">{t('fleetPairs.settings.saved')}</TableCell>
          {SIDES.map((side) => (
            <TableCell key={side} align="right">
              {t(`fleetPairs.settings.runs.${side}`)}
            </TableCell>
          ))}
        </TableRow>
      </TableHead>
      <TableBody>
        {ROWS.map((row) => (
          <TableRow key={row} data-pair-setting={row}>
            <TableCell sx={{ color: 'text.secondary' }}>
              <HintLabel label={t(`fleetPairs.settings.${row}.label`)} hint={t(`fleetPairs.settings.${row}.hint`)} />
            </TableCell>
            <TableCell align="right" data-pair-setting-saved sx={{ fontWeight: 600 }}>
              {pair.settings ? word(row, pair.settings) : <Faint>{t('fleetPairs.settings.never')}</Faint>}
            </TableCell>
            {SIDES.map((side) => (
              <TableCell key={side} align="right" data-pair-setting-runs={side}>
                {running(row, facts[side].fleet)}
              </TableCell>
            ))}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

function Faint({ children }: { children: string }) {
  return (
    <Box component="span" sx={{ color: 'probe.textFaint' }}>
      {children}
    </Box>
  );
}

/** What the comparison comes to: applied, on its way with the order to follow, or cannot be told. */
function Standing({
  pair,
  facts,
  canOperate,
  onActed,
}: {
  pair: FleetPair;
  facts: PairFacts;
  canOperate: boolean;
  onActed: () => void;
}) {
  const { t } = useTranslation('solution');
  const [stopping, setStopping] = useState<PairSide | null>(null);
  if (SIDES.every((side) => roleOf(facts[side]) === 'active')) {
    return (
      <Alert severity="error" data-pair-both-active>
        {t('fleetPairs.settings.bothActive')}
      </Alert>
    );
  }
  if (!pair.settings) {
    return <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('fleetPairs.settings.neverLine')}</Typography>;
  }
  const inPlace = startedInPlace(pair, facts);
  if (inPlace) {
    // No way to the install from here: it is refused until failover is saved as on.
    return (
      <>
        <NoneAfterOutage pair={pair} facts={facts} canOperate={canOperate} />
        <Alert severity="warning" data-pair-started-in-place>
          {t(inPlace.joinable ? 'fleetPairs.settings.startedInPlace' : 'fleetPairs.settings.startedInPlaceOff', {
            host: hostOf(pair, inPlace.side),
            other: hostOf(pair, otherSide(inPlace.side)),
          })}
        </Alert>
      </>
    );
  }
  const rollout = rolloutOf(pair, facts);
  if (!rollout) {
    const ignored = ignoredBy(pair, facts);
    if (ignored.length > 0) {
      return (
        <Alert severity="warning" data-pair-ignored>
          {t('fleetPairs.settings.ignored', { hosts: ignored.map((side) => hostOf(pair, side)).join(', ') })}
        </Alert>
      );
    }
    return (
      <>
        <NoneAfterOutage pair={pair} facts={facts} canOperate={canOperate} />
        <Applied pair={pair} facts={facts} />
      </>
    );
  }
  const started = rollout.steps.some((step) => step.done);
  return (
    <Stack spacing={1.25} data-pair-rollout={rollout.kind} sx={{ p: 1.5, border: 1, borderColor: 'warning.main', borderRadius: 1.5 }}>
      <Stack direction="row" spacing={0.75} alignItems="center">
        <WarningAmber sx={{ fontSize: 16, color: 'warning.main' }} />
        <Typography sx={{ fontSize: fs.body, fontWeight: 700 }}>{t('fleetPairs.rollout.title')}</Typography>
      </Stack>
      {/* On one shared database a pair on two lease lengths still fails over; on one each it does not. */}
      {(rollout.kind !== 'inTurn' || pair.settings.ha_db === 'replicated') && (
        <Typography data-pair-rollout-risk sx={{ fontSize: fs.body }}>
          {rollout.kind === 'goOnAlone'
            ? t('fleetPairs.rollout.riskAlone', { other: hostOf(pair, otherSide(rollout.steps[0].sides[0])) })
            : t(
                rollout.kind === 'turnOff'
                  ? 'fleetPairs.rollout.riskOff'
                  : started
                    ? 'fleetPairs.rollout.riskOn'
                    : 'fleetPairs.rollout.risk',
              )}
        </Typography>
      )}
      {rollout.steps.some((step) => step.sides.length === 0) && (
        <Typography data-pair-active-untold sx={{ fontSize: fs.body }}>
          {t('fleetPairs.rollout.activeUntold')}
        </Typography>
      )}
      <Stack component="ol" spacing={0.75} sx={{ m: 0, p: 0, listStyle: 'none' }}>
        {rollout.steps.map((step, index) => (
          <StepLine
            key={`${step.kind}-${step.sides.join('-')}`}
            pair={pair}
            facts={facts}
            step={step}
            n={index + 1}
            canOperate={canOperate}
            onStop={setStopping}
          />
        ))}
      </Stack>
      {stopping && (
        <StopFleetDialog
          host={hostOf(pair, stopping)}
          installId={installOf(pair, stopping) ?? ''}
          onStopped={onActed}
          onClose={() => setStopping(null)}
        />
      )}
    </Stack>
  );
}

/** Says that no fleet of the pair would come up after an outage, where {@link noneAfterOutage} finds one. */
function NoneAfterOutage({ pair, facts, canOperate }: { pair: FleetPair; facts: PairFacts; canOperate: boolean }) {
  const { t } = useTranslation('solution');
  const unstarted = noneAfterOutage(pair, facts);
  if (!unstarted) return null;
  return (
    <Alert
      severity="warning"
      data-pair-none-after-outage
      action={canOperate ? <InstallLink installId={installOf(pair, unstarted)} label={t('fleetPairs.settings.autostartGo')} /> : undefined}
    >
      {t('fleetPairs.settings.noneAfterOutage', { host: hostOf(pair, unstarted), other: hostOf(pair, otherSide(unstarted)) })}
    </Alert>
  );
}

/** With no step left: whether the fleets run on the saved settings, or cannot be told to. */
function Applied({ pair, facts }: { pair: FleetPair; facts: PairFacts }) {
  const { t } = useTranslation('solution');
  if (runsAsSaved(pair, facts)) {
    return (
      <Stack direction="row" spacing={0.75} alignItems="center" data-pair-applied>
        <CheckCircle sx={{ fontSize: 16, color: 'success.main' }} />
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
          {t(pair.settings?.ha === 'off' ? 'fleetPairs.settings.appliedOff' : 'fleetPairs.settings.applied')}
        </Typography>
      </Stack>
    );
  }
  if (SIDES.some((side) => facts[side].fleet.state === 'loading')) return null;
  return (
    <Typography data-pair-untold sx={{ fontSize: fs.help, color: 'text.secondary' }}>
      {t('fleetPairs.settings.untold')}
    </Typography>
  );
}

/** Opens an install on the software screen, where it is installed, force-stopped and set not to start on boot. */
function InstallLink({ installId, label }: { installId: string | null | undefined; label: string }) {
  const link: SoftwareLink = { tab: 'instances', selectId: installId ?? undefined };
  return (
    <Button size="small" variant="outlined" color="inherit" component={RouterLink} to={SOFTWARE_PATH} state={link} sx={{ flex: 'none' }}>
      {label}
    </Button>
  );
}

/** One step: what to do on which host, whether it is done, and the way to do it. */
function StepLine({
  pair,
  facts,
  step,
  n,
  canOperate,
  onStop,
}: {
  pair: FleetPair;
  facts: PairFacts;
  step: RolloutStep;
  n: number;
  canOperate: boolean;
  onStop: (side: PairSide) => void;
}) {
  const { t } = useTranslation('solution');
  const hosts = step.sides.map((side) => hostOf(pair, side)).join(', ');
  const words =
    step.kind === 'stopLeft' || step.kind === 'startLeft'
      ? t(`fleetPairs.rollout.${step.kind}`, { hosts, other: hostOf(pair, otherSide(step.sides[0])) })
      : hosts
        ? t(`fleetPairs.rollout.${step.kind}`, { hosts })
        : t(`fleetPairs.rollout.${step.kind}Untold`);
  const stops = step.kind === 'stop' || step.kind === 'stopStandby' || step.kind === 'stopLeft';
  // A host that does not answer carries out neither a stop nor an install.
  const silent = step.done || step.kind === 'leaveStopped' ? [] : step.sides.filter((side) => outOfReach(facts[side]));
  return (
    <Stack component="li" direction="row" spacing={1} alignItems="center" data-pair-step={step.kind} data-done={step.done} sx={{ minHeight: 30 }}>
      {step.done ? (
        <CheckCircle sx={{ fontSize: 16, color: 'success.main', flex: 'none' }} titleAccess={t('fleetPairs.rollout.done')} />
      ) : (
        <RadioButtonUnchecked sx={{ fontSize: 16, color: 'probe.textFaint', flex: 'none' }} />
      )}
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography sx={{ fontSize: fs.body, color: step.done ? 'text.secondary' : 'text.primary' }}>{`${n}. ${words}`}</Typography>
        {silent.map((side) => (
          <Typography key={side} data-pair-step-unreached={side} sx={{ fontSize: fs.help, color: 'probe.warningText' }}>
            {t(facts[side].install === 'Unresponsive' ? 'fleetPairs.rollout.unresponsive' : 'fleetPairs.rollout.unreached', {
              host: hostOf(pair, side),
            })}
          </Typography>
        ))}
      </Box>
      {!step.done &&
        canOperate &&
        step.sides.map((side) => {
          if (stops && facts[side].install === 'Unresponsive') {
            return <InstallLink key={side} installId={installOf(pair, side)} label={t('fleetPairs.rollout.installGo')} />;
          }
          if (stops) {
            return roleOf(facts[side]) === 'stopped' || outOfReach(facts[side]) ? null : (
              <Button key={side} size="small" variant="outlined" color="inherit" onClick={() => onStop(side)} sx={{ flex: 'none' }}>
                {t('fleetPairs.rollout.stopGo', { host: hostOf(pair, side) })}
              </Button>
            );
          }
          if (step.kind === 'leaveStopped') return null;
          return <InstallLink key={side} installId={installOf(pair, side)} label={t('fleetPairs.rollout.installGo')} />;
        })}
    </Stack>
  );
}
