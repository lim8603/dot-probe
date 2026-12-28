import {
  Box,
  Button,
  ButtonBase,
  Chip,
  IconButton,
  InputAdornment,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import {
  Add as AddIcon,
  CheckCircle as CompletedIcon,
  Cancel as RefusedIcon,
  DeleteOutline as DeleteIcon,
  ErrorOutline as FailedIcon,
  History as OrphanedIcon,
  HourglassEmpty as InFlightIcon,
  Pause as PauseIcon,
  PlayArrow as PlayIcon,
  Schedule as DeadlineIcon,
  Search as SearchIcon,
  Stop as StopIcon,
  WarningAmber as UnreachableIcon,
  DoDisturbOn as WithdrawIcon,
} from '../../components/icons';
import { useState, type KeyboardEvent, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import EmptyState from '../../components/EmptyState';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import RunningSolutionPicker from '../fleet/RunningSolutionPicker';
import { servedElsewhere } from '../fleet/servingGate';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { localClock } from '../fleet/fleetRewind';
import { fs } from '../../theme/tokens';
import { FOCUS_RING, activateOnKey } from '../../components/keyboard';
import { useOrderSim, useRunControl, useWithdraw, type OrderSimState, type WithdrawFailure } from './useOrderSim';
import JobSettingsDialog from './JobSettingsDialog';
import ReservationDialog from './ReservationDialog';
import { cancelPercent, type JobSettings } from './jobSettings';
import { stepsOf } from './reservationSteps';
import { useSimTarget } from './useSimTarget';
import { bodyOf, useScenario, type SimulationJob, type SimulationReservation, type UpsertReservation } from './useScenario';
import {
  RESULT_GROUPS,
  countdown,
  diversionCounts,
  inFlight,
  inflowByDestination,
  isWithdrawable,
  matchesQuery,
  nextDueWallMs,
  ordersPerHour,
  periodText,
  rejectionCounts,
  resultGroup,
  resultKey,
  resultTone,
  runItems,
  storedItems,
  tallyCells,
  logMatches,
  onRejections,
  type CancelRefusalReason,
  type DestinationRefusalReason,
  type FirstFiring,
  type OrderOutcome,
  type Publication,
  type RejectionReason,
  type ReservationItem,
  type ResultGroup,
  type ResultKey,
  type SimSnapshot,
  type LogFilter,
  type TallyCellKey,
} from './orderSimTypes';

/** The words of both kinds of refusal; no reason is in both. */
const DIVERSION_REASON: Record<
  CancelRefusalReason | DestinationRefusalReason,
  `simulation:cancelRefusal.${CancelRefusalReason}` | `simulation:destinationRefusal.${DestinationRefusalReason}`
> = {
  payload_aboard: 'simulation:cancelRefusal.payload_aboard',
  payload_may_be_aboard: 'simulation:cancelRefusal.payload_may_be_aboard',
  unknown_order: 'simulation:destinationRefusal.unknown_order',
  ended: 'simulation:destinationRefusal.ended',
  not_taken_in: 'simulation:destinationRefusal.not_taken_in',
  unavailable: 'simulation:destinationRefusal.unavailable',
  no_route: 'simulation:destinationRefusal.no_route',
  handover_started: 'simulation:destinationRefusal.handover_started',
  not_confirmed_aboard: 'simulation:destinationRefusal.not_confirmed_aboard',
  not_one_drop: 'simulation:destinationRefusal.not_one_drop',
};

/** Explicit map: i18n keys are typed, so a template literal cannot build them. */
const RECONCILE_LABEL: Record<TallyCellKey, `simulation:reconcile.${TallyCellKey}`> = {
  published: 'simulation:reconcile.published',
  accepted: 'simulation:reconcile.accepted',
  rejected: 'simulation:reconcile.rejected',
  cancelled: 'simulation:reconcile.cancelled',
  completed: 'simulation:reconcile.completed',
  failed: 'simulation:reconcile.failed',
  deadline_exceeded: 'simulation:reconcile.deadline_exceeded',
};

const RESULT_LABEL: Record<ResultKey, `result.${ResultKey}`> = {
  received: 'result.received',
  processing: 'result.processing',
  exception: 'result.exception',
  completed: 'result.completed',
  partially_completed: 'result.partially_completed',
  failed: 'result.failed',
  deadline_exceeded: 'result.deadline_exceeded',
  orphaned: 'result.orphaned',
  rejected: 'result.rejected',
  cancelled: 'result.cancelled',
  refused: 'result.refused',
  unreachable: 'result.unreachable',
};

const GROUP_LABEL: Record<ResultGroup, `recent.group.${ResultGroup}`> = {
  in_flight: 'recent.group.in_flight',
  completed: 'recent.group.completed',
  rejected: 'recent.group.rejected',
  cancelled: 'recent.group.cancelled',
  failed: 'recent.group.failed',
  deadline_exceeded: 'recent.group.deadline_exceeded',
  exception: 'recent.group.exception',
  unreachable: 'recent.group.unreachable',
  orphaned: 'recent.group.orphaned',
};

type StateFilter = 'all' | 'active' | 'paused';
const STATE_FILTERS: readonly StateFilter[] = ['all', 'active', 'paused'] as const;

/**
 * How the publication log is narrowed, shared by the tally strip and the log's own chips. Any new
 * filter starts with every rejection reason, wherever it was picked.
 */
interface LogState {
  filter: LogFilter | null;
  reason: RejectionReason | null;
  onFilter: (next: LogFilter | null) => void;
  onReason: (next: RejectionReason | null) => void;
}

const NO_LOG: LogState = { filter: null, reason: null, onFilter: () => undefined, onReason: () => undefined };

/** The running simulator a board reads run facts and the log from; absent before the start. */
interface Run {
  url: string;
  snapshot: SimSnapshot;
}

/**
 * Order simulation view, one card in the master-detail frame of the master data screens.
 *
 * The head line names the screen, the simulation picked and, while it runs, its state, elapsed
 * time and run controls. Under it a strip counts what the simulator sent against what the fleet
 * answered; a count filters the publication log by that result. The reservation list sits on the
 * left with an "All reservations" line on top, and the right side shows the line picked: its
 * properties and the publications it made. A simulation not running shows the same list and
 * properties without run facts, to edit before the start.
 */
export default function OrderSimulationView() {
  const { t } = useTranslation(['simulation']);
  const target = useSimTarget();
  const { snapshot, error, loading } = useOrderSim(target.url);
  const [filter, setFilter] = useState<LogFilter | null>(null);
  const [reason, setReason] = useState<RejectionReason | null>(null);
  const log: LogState = {
    filter,
    reason,
    onFilter: (next) => {
      setFilter(next);
      setReason(null);
    },
    onReason: setReason,
  };
  // The simulator reports a binding to another solution than the picked one: its schedules and
  // tally are not this solution's, so they are not shown as if they were.
  const elsewhere =
    target.picked && snapshot ? servedElsewhere(target.picked.id, snapshot.solution_id, target.sims) : null;

  const picker = (
    <RunningSolutionPicker
      options={target.sims}
      value={target.picked}
      onChange={(picked) => target.pick(picked?.id ?? null)}
      barLabel={t('simulation:picker.barLabel')}
      pickLabel={t('simulation:picker.pick')}
      placeholder={t('simulation:picker.none')}
      noResults={t('simulation:picker.noResults')}
      groupOf={(option) => t(option.running ? 'simulation:picker.groupRunning' : 'simulation:picker.groupIdle')}
    />
  );
  const head = (status?: ReactNode, actions?: ReactNode) => (
    <PageHead picker={picker} status={status} actions={actions} />
  );

  // A simulation that is not running has no simulator to read: its reservations are edited for
  // the next start.
  if (target.picked && !target.picked.running) {
    return (
      <Frame head={head(<Chip size="small" variant="outlined" label={t('simulation:picker.groupIdle')} />)}>
        <Body>
          <Board key={target.picked.id} solutionId={target.picked.id} run={null} log={NO_LOG} />
        </Body>
      </Frame>
    );
  }
  if (target.picked && target.urlError !== null) {
    return (
      <Frame head={head()}>
        <Centered>
          <EmptyState
            variant="panel"
            title={t('simulation:picker.consoleUnknown', { name: target.picked.name })}
            description={target.urlError}
          />
        </Centered>
      </Frame>
    );
  }
  if (loading && !snapshot) {
    return (
      <Frame head={head()}>
        <Typography color="text.secondary" sx={{ p: 2.5 }}>
          {t('simulation:loading')}
        </Typography>
      </Frame>
    );
  }
  if (!snapshot || target.url === null) {
    return (
      <Frame head={head()}>
        <Centered>
          <EmptyState
            variant="panel"
            title={t('simulation:empty.noSimulator.title')}
            description={t('simulation:empty.noSimulator.body')}
          />
        </Centered>
      </Frame>
    );
  }
  if (elsewhere) {
    return (
      <Frame head={head()}>
        <Centered>
          <Box data-testid="order-sim-bound-elsewhere">
            <EmptyState
              variant="panel"
              icon={<UnreachableIcon sx={{ color: 'warning.main' }} />}
              title={t('simulation:picker.boundElsewhere')}
              description={
                elsewhere.name !== null ? t('simulation:picker.boundElsewhereName', { name: elsewhere.name }) : undefined
              }
            />
          </Box>
        </Centered>
      </Frame>
    );
  }

  const run = { url: target.url, snapshot };
  return (
    <Frame head={head(<RunStatus snapshot={snapshot} error={error} />, <RunControls url={target.url} snapshot={snapshot} />)}>
      <Strip snapshot={snapshot} log={log} />
      <Body>
        <Board
          key={snapshot.solution_id ?? 'unbound'}
          solutionId={snapshot.solution_id}
          run={run}
          log={log}
        />
      </Body>
    </Frame>
  );
}

/**
 * The one outer card, its corners clipping what runs to its edge; loading and no-simulator states
 * sit in it too.
 */
function Frame({ head, children }: { head: ReactNode; children: ReactNode }) {
  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box', overflow: 'auto' }}>
      <Paper
        variant="outlined"
        data-testid="order-simulation-frame"
        sx={{
          minHeight: 640,
          height: '100%',
          boxSizing: 'border-box',
          borderRadius: 2.5,
          display: 'flex',
          flexDirection: 'column',
          minWidth: 0,
          overflow: 'hidden',
        }}
      >
        {head}
        {children}
      </Paper>
    </Box>
  );
}

function Body({ children }: { children: ReactNode }) {
  return <Box sx={{ flex: 1, minHeight: 0, px: 2.5, pt: 2, pb: 2.5 }}>{children}</Box>;
}

/** A panel-sized empty state centred in the card. */
function Centered({ children }: { children: ReactNode }) {
  return (
    <Box sx={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', p: 2 }}>{children}</Box>
  );
}

function PageHead({ picker, status, actions }: { picker: ReactNode; status?: ReactNode; actions?: ReactNode }) {
  const { t } = useTranslation('simulation');
  return (
    <Stack
      direction="row"
      alignItems="center"
      useFlexGap
      sx={{
        flex: 'none',
        flexWrap: 'wrap',
        columnGap: 2,
        rowGap: 1.25,
        px: 2.5,
        py: 1.5,
        borderBottom: 1,
        borderColor: 'divider',
      }}
    >
      <Typography variant="h5" component="h1" sx={{ whiteSpace: 'nowrap' }}>
        {t('title')}
      </Typography>
      <Stack direction="row" alignItems="center" sx={{ gap: 1.5, minWidth: 0 }}>
        {picker}
      </Stack>
      {status}
      {actions && (
        <Stack direction="row" alignItems="center" sx={{ gap: 1, ml: 'auto', flex: 'none' }}>
          {actions}
        </Stack>
      )}
    </Stack>
  );
}

/**
 * Run state, elapsed time and the connection to the simulator.
 *
 * Running and connected are different facts: when the numbers stop growing, a stopped simulator and
 * an unreachable one call for different next steps, so each has its own mark. A live connection is
 * a small dot; a lost or expired one a warning chip, as an expired token is fixed by reloading and
 * a dead simulator needs a look at the process. The rate is how much faster the simulation clock
 * runs than the wall clock (server), not the fleet view's rewind speed.
 */
function RunStatus({ snapshot, error }: { snapshot: SimSnapshot; error: OrderSimState['error'] }) {
  const { t } = useTranslation('simulation');
  return (
    <Stack direction="row" alignItems="center" sx={{ gap: 1.5, flexWrap: 'wrap' }}>
      <Chip
        size="small"
        variant="outlined"
        color={snapshot.running ? 'success' : 'warning'}
        icon={snapshot.running ? <PlayIcon /> : <StopIcon />}
        label={snapshot.running ? t('runBar.runningAt', { rate: snapshot.rate }) : t('runBar.stopped')}
        data-testid="order-sim-run-state"
      />
      <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }}>
        {t('runBar.elapsedAt', { time: countdown(snapshot.elapsed_ms) })}
      </Typography>
      {error ? (
        <Chip
          size="small"
          variant="outlined"
          color="warning"
          icon={<UnreachableIcon />}
          label={t(error === 'unauthorized' ? 'conn.unauthorized' : 'conn.stale')}
        />
      ) : (
        <Stack direction="row" alignItems="center" sx={{ gap: 0.75 }}>
          <Box aria-hidden sx={{ width: 7, height: 7, borderRadius: '50%', bgcolor: 'success.main' }} />
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{t('conn.live')}</Typography>
        </Stack>
      )}
    </Stack>
  );
}

/**
 * Reset and start or stop; start and stop are never shown together, as what is possible now is the
 * current state. There is no rate control: the clock is shared with the robot simulation, so a dial
 * owned by this screen would be a lie.
 */
function RunControls({ url, snapshot }: Run) {
  const { t } = useTranslation('simulation');
  const { busy, failure, send } = useRunControl(url);
  // No scenario to start. Shipped builds have no file path (ADR-070), so `none` means no solution
  // has started this simulator yet. A stopped scenario does not count: it must be resumable.
  const cannotStart = !snapshot.running && snapshot.config_source === 'none';
  return (
    <>
      {failure !== null && (
        <Typography sx={{ fontSize: fs.caption, color: 'error.main' }}>{t('runBar.controlFailed', { detail: failure })}</Typography>
      )}
      <Button variant="outlined" color="inherit" disabled={busy} onClick={() => send('reset')}>
        {t('runBar.reset')}
      </Button>
      {/*
       * A simulator nobody started cannot be started here (ADR-070): this pauses and resumes a running
       * scenario, and starting is the solution's start. The button stays, disabled with the reason, as
       * a missing button reads as "this screen has no such function".
       */}
      <Tooltip title={cannotStart ? t('runBar.notStartedBySolution') : ''}>
        <span>
          <Button
            variant={snapshot.running ? 'outlined' : 'contained'}
            color={snapshot.running ? 'inherit' : 'primary'}
            startIcon={snapshot.running ? <StopIcon /> : <PlayIcon />}
            disabled={busy || cannotStart}
            onClick={() => send(snapshot.running ? 'stop' : 'start')}
          >
            {t(snapshot.running ? 'runBar.stop' : 'runBar.start')}
          </Button>
        </span>
      </Tooltip>
    </>
  );
}

/**
 * What the simulator sent against what the fleet answered, as one line under the head.
 *
 * A count is a filter: pressing it shows those publications in the log, pressing it again shows
 * all. "Published" counts every publication and only reads. Unreachable and orphaned orders are not
 * standing counts but symptoms (a send that reached nobody, a fleet restart), so they show only
 * when present.
 */
function Strip({ snapshot, log }: { snapshot: SimSnapshot; log: LogState }) {
  const { t } = useTranslation(['simulation']);
  const { unreachable, orphaned } = snapshot.tally;
  return (
    <Stack
      direction="row"
      alignItems="center"
      component="section"
      aria-label={t('simulation:reconcile.title')}
      data-testid="order-sim-reconcile"
      sx={{
        flex: 'none',
        flexWrap: 'wrap',
        columnGap: 2.25,
        rowGap: 1,
        px: 2.5,
        py: 1,
        bgcolor: 'probe.bgSubtle',
        borderBottom: 1,
        borderColor: 'divider',
      }}
    >
      <Typography sx={{ fontSize: fs.body, fontWeight: 600, whiteSpace: 'nowrap' }}>
        {t('simulation:reconcile.title')}
      </Typography>
      <Stack direction="row" alignItems="center" sx={{ flex: 1, minWidth: 0, flexWrap: 'wrap', columnGap: 1, rowGap: 0.5 }}>
        {tallyCells(snapshot.tally).map((cell) => {
          const readOnly = cell.key === 'published';
          const on = log.filter?.by === 'tally' && log.filter.cell === cell.key;
          const content = (
            <>
              <Typography component="span" sx={{ fontSize: fs.caption, color: on ? 'primary.main' : 'text.secondary' }}>
                {t(RECONCILE_LABEL[cell.key])}
              </Typography>
              <Typography
                component="span"
                sx={{ fontSize: fs.bodyStrong, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}
              >
                {cell.value}
              </Typography>
            </>
          );
          const sx = {
            display: 'inline-flex',
            alignItems: 'baseline',
            gap: 0.625,
            px: 0.75,
            py: 0.25,
            borderRadius: 1,
            border: 1,
            borderColor: on ? 'primary.main' : 'transparent',
            bgcolor: on ? 'probe.bgSelected' : 'transparent',
            whiteSpace: 'nowrap',
          } as const;
          return readOnly ? (
            <Box key={cell.key} data-tally={cell.key} sx={sx}>
              {content}
            </Box>
          ) : (
            <ButtonBase
              key={cell.key}
              data-tally={cell.key}
              aria-pressed={on}
              onClick={() => log.onFilter(on ? null : { by: 'tally', cell: cell.key })}
              sx={{ ...sx, '&:hover': { bgcolor: 'action.hover' }, '&:focus-visible': { outline: '2px solid', outlineColor: 'primary.main' } }}
            >
              {content}
            </ButtonBase>
          );
        })}
      </Stack>
      <Stack direction="row" alignItems="center" sx={{ flex: 'none', gap: 1.5, flexWrap: 'wrap' }}>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', whiteSpace: 'nowrap' }}>
          {t('simulation:reconcile.inFlight', { count: inFlight(snapshot.tally) })}
        </Typography>
        {unreachable > 0 && (
          <Tooltip title={t('simulation:reconcile.unreachableHint')}>
            <Stack direction="row" alignItems="center" sx={{ gap: 0.5, color: 'probe.warningText' }}>
              <UnreachableIcon sx={{ fontSize: 15 }} />
              <Typography sx={{ fontSize: fs.caption, whiteSpace: 'nowrap' }}>
                {t('simulation:reconcile.unreachable', { count: unreachable })}
              </Typography>
            </Stack>
          </Tooltip>
        )}
        {orphaned > 0 && (
          <Stack direction="row" alignItems="center" sx={{ gap: 0.5, color: 'probe.warningText' }}>
            <OrphanedIcon sx={{ fontSize: 15 }} />
            <Typography sx={{ fontSize: fs.caption, whiteSpace: 'nowrap' }}>
              {t('simulation:reconcile.orphaned', { count: orphaned })}
            </Typography>
          </Stack>
        )}
      </Stack>
      <Diversions snapshot={snapshot} />
    </Stack>
  );
}

/**
 * What became of the withdrawals the fleet refused, on a line of its own while there are any. A
 * refused withdrawal is the fleet doing right by a loaded robot, so it carries no status colour; only
 * a request nobody answered does, as one that reached nobody does above.
 */
function Diversions({ snapshot }: { snapshot: SimSnapshot }) {
  const { t } = useTranslation(['simulation']);
  const counts = diversionCounts(snapshot.tally);
  if (counts.length === 0) return null;
  return (
    <Stack direction="row" data-testid="order-sim-diversions" sx={{ flexBasis: '100%', flexWrap: 'wrap', columnGap: 2.25, rowGap: 0.5 }}>
      {counts.map(({ key, value, reasons, other }) => {
        const unanswered = key === 'destination_unanswered';
        const why = [
          ...reasons.map(([reason, n]) => `${t(DIVERSION_REASON[reason])} ${n}`),
          ...(other > 0 ? [`${t('simulation:reconcile.diversion.other')} ${other}`] : []),
        ];
        return (
          <Stack
            key={key}
            direction="row"
            alignItems="center"
            data-diversion={key}
            sx={{ gap: 0.625, minWidth: 0, color: unanswered ? 'probe.warningText' : 'text.secondary' }}
          >
            {unanswered && <UnreachableIcon sx={{ fontSize: 15 }} />}
            <Typography sx={{ fontSize: fs.caption, whiteSpace: 'nowrap' }}>{t(`simulation:reconcile.diversion.${key}`)}</Typography>
            <Typography
              sx={{
                fontSize: fs.bodyStrong,
                fontWeight: 600,
                fontVariantNumeric: 'tabular-nums',
                color: unanswered ? 'inherit' : 'text.primary',
              }}
            >
              {value}
            </Typography>
            {why.length > 0 && <Typography sx={{ fontSize: fs.help }}>{why.join(' · ')}</Typography>}
          </Stack>
        );
      })}
    </Stack>
  );
}

/**
 * Reservation list and the picked line's detail.
 *
 * While running, the list draws the simulator's run rows (`/state`) and joins each to its stored row
 * by index and name for editing (ADR-043 keeps the two orders equal; a row that drifts between a
 * push and a poll loses its actions until the next poll). Editing needs a bound simulator, which only
 * a solution started in simulation mode gives, so it never shows for a live solution. Before the
 * start the stored rows are the whole truth.
 */
function Board({
  solutionId,
  run,
  log,
}: {
  solutionId: string | undefined;
  run: Run | null;
  log: LogState;
}) {
  const scenario = useScenario(solutionId);
  const bound = run ? Boolean(run.snapshot.solution_id) : true;
  const items = run ? runItems(run.snapshot.schedules, bound ? scenario.rows : null) : storedItems(scenario.rows);
  const [picked, setPicked] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [state, setState] = useState<StateFilter>('all');
  const [dialog, setDialog] = useState<{ open: boolean; row: SimulationReservation | null }>({ open: false, row: null });
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [doomed, setDoomed] = useState<SimulationReservation | null>(null);
  const [saving, setSaving] = useState(false);

  // A picked line that is gone (deleted) falls back to all.
  const selected = picked === null ? null : (items.find((i) => i.key === picked) ?? null);
  // Paused is what a person paused; a line that published up to its limit is neither active nor paused.
  const shown = items.filter(
    (i) => matchesQuery(i, query) && (state === 'all' || (state === 'active' ? i.active : i.paused)),
  );

  const save = async (body: UpsertReservation) => {
    setSaving(true);
    const ok = dialog.row ? await scenario.updateRow(dialog.row, body) : await scenario.addRow(body);
    setSaving(false);
    if (ok) setDialog({ open: false, row: null });
  };
  const saveSettings = async (settings: JobSettings) => {
    setSaving(true);
    const ok = await scenario.updateJob(settings);
    setSaving(false);
    if (ok) setSettingsOpen(false);
  };
  const remove = async () => {
    if (!doomed) return;
    setSaving(true);
    const ok = await scenario.removeRow(doomed);
    setSaving(false);
    if (ok) setDoomed(null);
  };
  const togglePaused = (row: SimulationReservation) => {
    void scenario.updateRow(row, { ...bodyOf(row), paused: !row.paused });
  };
  const actions = {
    canEdit: bound,
    onEdit: (row: SimulationReservation) => setDialog({ open: true, row }),
    onDelete: setDoomed,
    onTogglePaused: togglePaused,
  };

  return (
    <>
      <MasterDetailLayout
        list={
          <ReservationList
            items={items}
            shown={shown}
            loading={!run && scenario.loading && scenario.rows.length === 0}
            run={run}
            picked={selected?.key ?? null}
            onPick={setPicked}
            query={query}
            onQuery={setQuery}
            state={state}
            onState={setState}
            onAdd={() => setDialog({ open: true, row: null })}
            error={scenario.error && !dialog.open && !settingsOpen ? scenario.error : null}
            {...actions}
          />
        }
        detail={
          <ReservationDetail
            item={selected}
            items={items}
            run={run}
            log={log}
            job={scenario.job}
            onSettings={() => setSettingsOpen(true)}
            {...actions}
          />
        }
        placeholder={{ title: '' }}
      />
      <ReservationDialog
        open={dialog.open}
        solutionId={solutionId}
        row={dialog.row}
        takenNames={items.filter((i) => i.row?.id !== dialog.row?.id).map((i) => i.name)}
        saving={saving}
        error={dialog.open ? scenario.error : null}
        onSave={(body) => void save(body)}
        onClose={() => setDialog({ open: false, row: null })}
      />
      <JobSettingsDialog
        open={settingsOpen}
        solutionId={solutionId}
        job={scenario.job}
        firingNow={run?.snapshot.first_firing ?? null}
        saving={saving}
        error={settingsOpen ? scenario.error : null}
        onSave={(settings) => void saveSettings(settings)}
        onClose={() => setSettingsOpen(false)}
      />
      <ConfirmDeleteDialog
        open={doomed !== null}
        targetName={doomed?.name ?? ''}
        deleting={saving}
        onConfirm={() => void remove()}
        onClose={() => setDoomed(null)}
      />
    </>
  );
}

interface RowActions {
  /** Editing needs a bound simulator while running; before the start it always can. */
  canEdit: boolean;
  onEdit: (row: SimulationReservation) => void;
  onDelete: (row: SimulationReservation) => void;
  onTogglePaused: (row: SimulationReservation) => void;
}

/**
 * Props that make a list row pickable from the keyboard as well as by a click: a tab stop, Enter
 * and Space as a click, and `aria-current` on the picked one. A key pressed on a button inside the
 * row stays that button's.
 */
function pickable(onPick: () => void, current: boolean) {
  return {
    tabIndex: 0,
    'aria-current': current ? ('true' as const) : undefined,
    onClick: onPick,
    onKeyDown: (event: KeyboardEvent<HTMLElement>) => {
      if (event.target === event.currentTarget) activateOnKey(event, onPick);
    },
  };
}

/** Sim ms to the next publication as a wall-clock countdown; the rate is applied here, not hidden. */
function nextText(item: { nextDueMs: number | null }, run: Run | null): string {
  if (!run || item.nextDueMs === null || run.snapshot.rate <= 0) return '—';
  return countdown(item.nextDueMs / run.snapshot.rate);
}

function ReservationList({
  items,
  shown,
  loading,
  run,
  picked,
  onPick,
  query,
  onQuery,
  state,
  onState,
  onAdd,
  error,
  canEdit,
  onDelete,
  onTogglePaused,
}: RowActions & {
  items: ReservationItem<SimulationReservation>[];
  shown: ReservationItem<SimulationReservation>[];
  loading: boolean;
  run: Run | null;
  picked: string | null;
  onPick: (key: string | null) => void;
  query: string;
  onQuery: (query: string) => void;
  state: StateFilter;
  onState: (state: StateFilter) => void;
  onAdd: () => void;
  error: string | null;
}) {
  const { t } = useTranslation('simulation');
  const perHour = Math.round(ordersPerHour(items));
  const active = items.filter((i) => i.active).length;
  const nextMs = run ? nextDueWallMs(run.snapshot.schedules, run.snapshot.rate) : null;

  const addButton = (
    <span>
      <Button variant="contained" startIcon={<AddIcon />} disabled={!canEdit} onClick={onAdd} data-testid="reservation-add">
        {t('schedules.add')}
      </Button>
    </span>
  );

  return (
    <Stack sx={{ flex: 1, minHeight: 0 }} data-testid="reservation-list">
      <Stack direction="row" alignItems="center" sx={{ gap: 1, px: 2, py: 1.25, borderBottom: 1, borderColor: 'divider' }}>
        <Typography variant="h6" component="h2" sx={{ fontSize: fs.panelTitle }}>
          {t('schedules.title')}
        </Typography>
        <Chip size="small" label={items.length} sx={{ fontVariantNumeric: 'tabular-nums' }} />
        <Box sx={{ ml: 'auto' }}>
          {/* When unbound the tooltip gives the reason; a disabled button emits no events, so the span takes them. */}
          {canEdit ? addButton : <Tooltip title={t('schedules.addUnbound')}>{addButton}</Tooltip>}
        </Box>
      </Stack>
      <Stack direction="row" alignItems="center" sx={{ gap: 1, px: 2, py: 1.25, flexWrap: 'wrap' }}>
        <TextField
          value={query}
          onChange={(e) => onQuery(e.target.value)}
          placeholder={t('schedules.search')}
          sx={{ flex: '1 1 160px', minWidth: 0 }}
          slotProps={{
            htmlInput: { 'aria-label': t('schedules.search') },
            input: {
              startAdornment: (
                <InputAdornment position="start">
                  <SearchIcon sx={{ fontSize: 16 }} />
                </InputAdornment>
              ),
            },
          }}
        />
        <Stack direction="row" sx={{ gap: 0.5 }} role="group" aria-label={t('schedules.filter.label')}>
          {STATE_FILTERS.map((key) => (
            <Chip
              key={key}
              size="small"
              clickable
              color={state === key ? 'primary' : 'default'}
              variant={state === key ? 'filled' : 'outlined'}
              aria-pressed={state === key}
              label={t(`schedules.filter.${key}`)}
              onClick={() => onState(key)}
            />
          ))}
        </Stack>
      </Stack>
      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto' }}>
        {loading ? (
          <Typography color="text.secondary" sx={{ p: 2 }}>
            {t('loading')}
          </Typography>
        ) : items.length === 0 ? (
          <EmptyState
            variant="panel"
            title={t('schedules.empty.title')}
            description={t(canEdit ? 'schedules.empty.boundBody' : 'schedules.empty.body')}
          />
        ) : (
          <Table stickyHeader>
            <TableHead sx={{ '& th': { whiteSpace: 'nowrap' } }}>
              <TableRow>
                <TableCell>{t('schedules.col.name')}</TableCell>
                <TableCell>{t('schedules.col.period')}</TableCell>
                <TableCell align="right">{t('schedules.col.next')}</TableCell>
                <TableCell align="right" sx={{ width: 76 }}>
                  {t('schedules.col.action')}
                </TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              <TableRow
                hover
                selected={picked === null}
                {...pickable(() => onPick(null), picked === null)}
                data-reservation="__all"
                sx={{ ...FOCUS_RING, cursor: 'pointer' }}
              >
                <TableCell>
                  <Typography sx={{ fontSize: fs.body, fontWeight: 600 }}>{t('schedules.all')}</Typography>
                  <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
                    {t('schedules.allSub', { active, total: items.length, perHour })}
                  </Typography>
                </TableCell>
                <TableCell />
                <TableCell align="right" sx={{ fontSize: fs.body, fontVariantNumeric: 'tabular-nums' }}>
                  {nextMs === null ? '—' : countdown(nextMs)}
                </TableCell>
                <TableCell />
              </TableRow>
              {shown.map((item) => (
                <ReservationRow
                  key={item.key}
                  item={item}
                  run={run}
                  picked={picked === item.key}
                  onPick={() => onPick(item.key)}
                  canEdit={canEdit}
                  onDelete={onDelete}
                  onTogglePaused={onTogglePaused}
                />
              ))}
            </TableBody>
          </Table>
        )}
        {!loading && items.length > 0 && shown.length === 0 && (
          <Typography sx={{ p: 2.5, textAlign: 'center', fontSize: fs.body, color: 'text.secondary' }}>
            {t('schedules.noMatch')}
          </Typography>
        )}
      </Box>
      {error && <Typography sx={{ px: 2, pb: 1, fontSize: fs.caption, color: 'error.main' }}>{error}</Typography>}
      <Box sx={{ flex: 'none', px: 2, py: 1.25, borderTop: 1, borderColor: 'divider', bgcolor: 'probe.bgSubtle' }}>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', fontVariantNumeric: 'tabular-nums' }}>
          {run
            ? t('schedules.foot', { perHour, next: nextMs === null ? '—' : countdown(nextMs) })
            : t('schedules.footIdle', { perHour })}
        </Typography>
      </Box>
    </Stack>
  );
}

function ReservationRow({
  item,
  run,
  picked,
  onPick,
  canEdit,
  onDelete,
  onTogglePaused,
}: Pick<RowActions, 'canEdit' | 'onDelete' | 'onTogglePaused'> & {
  item: ReservationItem<SimulationReservation>;
  run: Run | null;
  picked: boolean;
  onPick: () => void;
}) {
  const { t } = useTranslation('simulation');
  const row = canEdit ? item.row : null;
  // Rows that will not publish are dimmed, so their absence from the sums reads. The dimming is the
  // secondary text colour, not opacity: faded text falls short of 4.5:1.
  return (
    <TableRow
      hover
      selected={picked}
      {...pickable(onPick, picked)}
      data-reservation={item.name}
      sx={{
        ...FOCUS_RING,
        cursor: 'pointer',
        ...(item.active ? {} : { '& .MuiTableCell-root, & .MuiTypography-root': { color: 'text.secondary' } }),
      }}
    >
      <TableCell sx={{ maxWidth: 0, width: '100%' }}>
        <Stack direction="row" alignItems="center" sx={{ gap: 0.75, minWidth: 0 }}>
          <Typography noWrap sx={{ fontSize: fs.body, fontWeight: 600 }}>
            {item.name}
          </Typography>
          {item.paused && <Chip size="small" label={t('schedules.paused')} />}
        </Stack>
        <Typography noWrap sx={{ fontSize: fs.help, color: 'text.secondary' }}>
          {item.origin} → {item.destination}
        </Typography>
      </TableCell>
      <TableCell sx={{ fontSize: fs.body, whiteSpace: 'nowrap', fontVariantNumeric: 'tabular-nums' }}>
        {periodText(item.period_secs, item.jitter_secs)}
      </TableCell>
      <TableCell align="right" sx={{ fontSize: fs.body, whiteSpace: 'nowrap', fontVariantNumeric: 'tabular-nums' }}>
        {nextText(item, run)}
      </TableCell>
      <TableCell align="right" sx={{ py: 0.5, px: 1, whiteSpace: 'nowrap' }} onClick={(e) => e.stopPropagation()}>
        {row && (
          <Stack direction="row" spacing={0.5} sx={{ justifyContent: 'flex-end' }}>
            <RowIconButton
              title={t(row.paused ? 'schedules.resume' : 'schedules.pause', { name: item.name })}
              onClick={() => onTogglePaused(row)}
            >
              {row.paused ? <PlayIcon /> : <PauseIcon />}
            </RowIconButton>
            <RowIconButton title={t('schedules.delete', { name: item.name })} color="error" onClick={() => onDelete(row)}>
              <DeleteIcon />
            </RowIconButton>
          </Stack>
        )}
      </TableCell>
    </TableRow>
  );
}

/** One property of the detail grid; a missing value reads faint rather than as an empty cell. */
function Property({ label, value, wide }: { label: string; value: string | null; wide?: boolean }) {
  const { t } = useTranslation('simulation');
  return (
    <Box sx={{ minWidth: 0, gridColumn: wide ? 'span 2' : undefined }}>
      <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{label}</Typography>
      <Typography
        sx={{
          fontSize: fs.body,
          fontWeight: value ? 600 : 400,
          color: value ? 'text.primary' : 'probe.textFaint',
          fontVariantNumeric: 'tabular-nums',
          overflowWrap: 'anywhere',
        }}
      >
        {value ?? t('detail.none')}
      </Typography>
    </Box>
  );
}

function ReservationDetail({
  item,
  items,
  run,
  log,
  job,
  onSettings,
  canEdit,
  onEdit,
  onTogglePaused,
}: RowActions & {
  item: ReservationItem<SimulationReservation> | null;
  items: ReservationItem<SimulationReservation>[];
  run: Run | null;
  log: LogState;
  /** The scenario all the reservations belong to; none before its first reservation. */
  job: SimulationJob | null;
  onSettings: () => void;
}) {
  const { t } = useTranslation('simulation');
  const steps = stepsOf(item?.row?.steps);
  const row = canEdit ? (item?.row ?? null) : null;
  const perHour = Math.round(ordersPerHour(items));
  const nextMs = run ? nextDueWallMs(run.snapshot.schedules, run.snapshot.rate) : null;
  const inflow = inflowByDestination(items)
    .slice(0, 3)
    .map(([dest, rate]) => `${dest} ${Math.round(rate)}/h`)
    .join(' · ');
  const count = (n: number) => t('detail.count', { count: n });
  // Left to the simulator, what it does is said beside it as soon as it runs.
  const firing = (set: FirstFiring | null) => {
    if (set) return t(`settings.firing.${set}`);
    const now = run?.snapshot.first_firing;
    return now ? `${t('settings.firingOwn')} · ${t(`settings.firing.${now}`)}` : t('settings.firingOwn');
  };

  const properties = item ? (
    <>
      <Property label={t('detail.route')} value={`${item.origin} → ${item.destination}`} wide />
      <Property label={t('detail.period')} value={periodText(item.period_secs, item.jitter_secs)} />
      {run && <Property label={t('detail.next')} value={item.nextDueMs === null ? null : nextText(item, run)} />}
      {run && (
        <Property
          label={t('detail.published')}
          value={item.limit === null ? String(item.published ?? 0) : `${item.published ?? 0} / ${item.limit}`}
        />
      )}
      {!run && <Property label={t('detail.limit')} value={item.limit === null ? t('detail.unlimited') : String(item.limit)} />}
      <Property label={t('detail.payload')} value={item.payload_type || null} />
      <Property
        label={t('detail.priority')}
        value={t(`dialog.priorityLevel.${Math.min(3, Math.max(0, item.priority))}` as `dialog.priorityLevel.${0 | 1 | 2 | 3}`)}
      />
      {item.row && (
        <Property
          label={t('steps.title')}
          value={
            steps.length === 0 ? t('steps.planned') : steps.map((s) => `${t(`steps.kind.${s.kind}`)} ${s.target}`).join(' → ')
          }
          wide
        />
      )}
    </>
  ) : (
    <>
      <Property label={t('detail.reservations')} value={count(items.length)} />
      <Property label={t('detail.active')} value={count(items.filter((i) => i.active).length)} />
      <Property label={t('detail.perHour')} value={count(perHour)} />
      {run && <Property label={t('detail.next')} value={nextMs === null ? null : countdown(nextMs)} />}
      <Property label={t('detail.inflow')} value={inflow || null} wide />
      {canEdit && <Property label={t('settings.cancelRate')} value={job && `${cancelPercent(job.cancel_rate)}%`} />}
      {canEdit && (
        <Property
          label={t('settings.cancelDestination')}
          value={job && (job.cancel_destination ?? t('settings.toOrigin'))}
        />
      )}
      {canEdit && <Property label={t('settings.firstFiring')} value={job && firing(job.first_firing ?? null)} />}
      {canEdit && <Property label={t('settings.seed')} value={job && String(job.seed)} />}
    </>
  );

  return (
    <Stack sx={{ flex: 1, minHeight: 0 }} data-testid="reservation-detail">
      <Stack direction="row" alignItems="center" sx={{ gap: 1, px: 2.5, py: 1.25, minHeight: 53, boxSizing: 'border-box', borderBottom: 1, borderColor: 'divider' }}>
        <Typography variant="h6" component="h2" noWrap sx={{ fontSize: fs.panelTitle, minWidth: 0 }}>
          {item ? item.name : t('schedules.all')}
        </Typography>
        {item && (
          <Chip
            size="small"
            variant="outlined"
            color={item.active ? 'success' : 'default'}
            label={t(item.active ? 'detail.stateActive' : item.paused ? 'schedules.paused' : 'detail.stateDone')}
          />
        )}
        {!item && canEdit && (
          <Tooltip title={job ? '' : t('settings.noJob')}>
            <Box component="span" sx={{ ml: 'auto', flex: 'none' }}>
              <Button variant="outlined" color="inherit" disabled={!job} onClick={onSettings}>
                {t('detail.edit')}
              </Button>
            </Box>
          </Tooltip>
        )}
        {row && (
          <Stack direction="row" sx={{ gap: 1, ml: 'auto', flex: 'none' }}>
            <Button
              variant="outlined"
              color="inherit"
              startIcon={row.paused ? <PlayIcon /> : <PauseIcon />}
              onClick={() => onTogglePaused(row)}
            >
              {t(row.paused ? 'detail.resume' : 'detail.pause')}
            </Button>
            <Button variant="outlined" color="inherit" onClick={() => onEdit(row)}>
              {t('detail.edit')}
            </Button>
          </Stack>
        )}
      </Stack>
      <Box
        data-testid="reservation-properties"
        sx={{
          flex: 'none',
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fill, minmax(140px, 1fr))',
          columnGap: 2.5,
          rowGap: 1.75,
          px: 2.5,
          py: 2,
          borderBottom: run ? 1 : 0,
          borderColor: 'divider',
          bgcolor: 'probe.bgSubtle',
        }}
      >
        {properties}
      </Box>
      {run && (
        <PublicationLog
          run={run}
          schedule={item?.name ?? null}
          sameName={item ? items.filter((i) => i.name === item.name).length : 0}
          log={log}
        />
      )}
    </Stack>
  );
}

/**
 * The publications of the picked reservation, or of all, with targeted cancel.
 *
 * The result chips count what is in the log now (the simulator keeps its latest publications) and
 * show only the results present; rejected opens a row of reason chips, as "why" is the next question.
 */
function PublicationLog({
  run,
  schedule,
  sameName,
  log,
}: {
  run: Run;
  schedule: string | null;
  /** Lines sharing the picked one's name; a publication names its reservation only by name. */
  sameName: number;
  log: LogState;
}) {
  const { t } = useTranslation('simulation');
  const { pending, failed, withdraw } = useWithdraw(run.url);
  const { filter, reason } = log;
  const scoped = schedule === null ? run.snapshot.recent : run.snapshot.recent.filter((p) => p.schedule === schedule);
  const counts = new Map<ResultGroup, number>();
  for (const p of scoped) counts.set(resultGroup(p.outcome), (counts.get(resultGroup(p.outcome)) ?? 0) + 1);
  const inGroup = filter === null ? scoped : scoped.filter((p) => logMatches(filter, p.outcome));
  const reasons = onRejections(filter) ? rejectionCounts(inGroup) : [];
  const activeReason = reasons.some(([r]) => r === reason) ? reason : null;
  const rows =
    activeReason === null
      ? inGroup
      : inGroup.filter((p) => p.outcome.kind === 'accepted' && p.outcome.reason === activeReason);
  const picked = filter?.by === 'result' ? filter.group : null;
  const groups = RESULT_GROUPS.filter((g) => (counts.get(g) ?? 0) > 0 || g === picked);

  return (
    <Stack sx={{ flex: 1, minHeight: 0 }} component="section" aria-label={t('recent.title')}>
      {sameName > 1 && (
        <Typography data-testid="same-name-note" sx={{ px: 2.5, pt: 1.25, fontSize: fs.caption, color: 'probe.warningText' }}>
          {t('recent.sameName', { count: sameName })}
        </Typography>
      )}
      <Stack direction="row" alignItems="center" sx={{ gap: 1, px: 2.5, py: 1.25, flexWrap: 'wrap' }}>
        <Typography variant="h6" component="h3" sx={{ fontSize: fs.panelTitle }}>
          {t('recent.title')}
        </Typography>
        <Chip size="small" label={rows.length} sx={{ fontVariantNumeric: 'tabular-nums' }} />
        <Stack direction="row" sx={{ gap: 0.5, ml: 'auto', flexWrap: 'wrap', justifyContent: 'flex-end' }} role="group" aria-label={t('recent.filterLabel')}>
          <FilterChip on={filter === null} label={t('recent.group.all')} count={scoped.length} onClick={() => log.onFilter(null)} />
          {groups.map((g) => (
            <FilterChip
              key={g}
              on={picked === g}
              label={t(GROUP_LABEL[g])}
              count={counts.get(g) ?? 0}
              onClick={() => log.onFilter(picked === g ? null : { by: 'result', group: g })}
              group={g}
            />
          ))}
        </Stack>
      </Stack>
      {reasons.length > 0 && (
        <Stack direction="row" sx={{ gap: 0.5, px: 2.5, pb: 1.25, flexWrap: 'wrap' }} role="group" aria-label={t('recent.reasonLabel')}>
          {reasons.map(([r, n]) => (
            <FilterChip
              key={r}
              on={activeReason === r}
              label={t(`reasons.${r}`)}
              count={n}
              onClick={() => log.onReason(activeReason === r ? null : r)}
            />
          ))}
        </Stack>
      )}
      <Box sx={{ flex: 1, minHeight: 120, overflow: 'auto', borderTop: 1, borderColor: 'divider' }}>
        {rows.length === 0 ? (
          <Typography sx={{ p: 2.5, textAlign: 'center', fontSize: fs.body, color: 'text.secondary' }}>
            {scoped.length === 0 ? t('recent.empty') : t('recent.noMatch')}
          </Typography>
        ) : (
          <Table stickyHeader data-testid="publication-log" sx={{ minWidth: schedule === null ? 520 : 440 }}>
            <TableHead sx={{ '& th': { whiteSpace: 'nowrap' } }}>
              <TableRow>
                <TableCell>{t('recent.col.time')}</TableCell>
                <TableCell>{t('recent.col.order')}</TableCell>
                {schedule === null && <TableCell>{t('recent.col.schedule')}</TableCell>}
                <TableCell>{t('recent.col.result')}</TableCell>
                <TableCell>{t('recent.col.reason')}</TableCell>
                <TableCell align="right" sx={{ width: 48 }}>
                  {t('recent.col.action')}
                </TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.map((p) => (
                <PublicationRow
                  key={p.external_id}
                  publication={p}
                  showSchedule={schedule === null}
                  pending={pending[p.external_id] === true}
                  failed={failed[p.external_id]}
                  onWithdraw={withdraw}
                />
              ))}
            </TableBody>
          </Table>
        )}
      </Box>
    </Stack>
  );
}

function FilterChip({
  on,
  label,
  count,
  onClick,
  group,
}: {
  on: boolean;
  label: string;
  count: number;
  onClick: () => void;
  group?: ResultGroup;
}) {
  return (
    <Chip
      size="small"
      clickable
      color={on ? 'primary' : 'default'}
      variant={on ? 'filled' : 'outlined'}
      aria-pressed={on}
      data-result-filter={group}
      onClick={onClick}
      label={
        <Box component="span" sx={{ display: 'inline-flex', gap: 0.625, alignItems: 'baseline' }}>
          <span>{label}</span>
          <Box component="span" sx={{ fontVariantNumeric: 'tabular-nums', fontWeight: 600 }}>
            {count}
          </Box>
        </Box>
      }
    />
  );
}

function PublicationRow({
  publication: p,
  showSchedule,
  pending,
  failed,
  onWithdraw,
}: {
  publication: Publication;
  showSchedule: boolean;
  pending: boolean;
  failed?: WithdrawFailure;
  onWithdraw: (externalId: string) => void;
}) {
  return (
    <TableRow data-publication={p.external_id}>
      <TableCell sx={{ fontSize: fs.caption, fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }}>
        {localClock(p.wall_time_ms)}
      </TableCell>
      <TableCell sx={{ fontSize: fs.caption, whiteSpace: 'nowrap', fontVariantNumeric: 'tabular-nums' }}>
        {p.external_id}
      </TableCell>
      {showSchedule && <TableCell sx={{ fontSize: fs.caption, whiteSpace: 'nowrap' }}>{p.schedule}</TableCell>}
      <TableCell>
        <Result outcome={p.outcome} />
      </TableCell>
      <TableCell sx={{ fontSize: fs.caption }}>
        <Reason outcome={p.outcome} />
      </TableCell>
      <TableCell align="right" sx={{ p: 0.25 }}>
        <WithdrawAction
          externalId={p.external_id}
          outcome={p.outcome}
          pending={pending}
          failed={failed}
          onWithdraw={onWithdraw}
        />
      </TableCell>
    </TableRow>
  );
}

/**
 * Targeted cancel button: the half a random cancel rate cannot do.
 *
 * Random cancels are background noise: they fire unpredictably and do not reproduce. Whether the
 * fleet handles an in-flight cancel correctly can only be seen by pressing that order at that
 * moment. Finished rows draw nothing: a dimmed button looks pressable, and its failure, which is
 * not the user's fault, would land on the user.
 */
function WithdrawAction({
  externalId,
  outcome,
  pending,
  failed,
  onWithdraw,
}: {
  externalId: string;
  outcome: OrderOutcome;
  pending: boolean;
  failed?: WithdrawFailure;
  onWithdraw: (externalId: string) => void;
}) {
  const { t } = useTranslation('simulation');
  if (!isWithdrawable(outcome)) return null;
  // The reason goes into the accessible name: a tooltip also opens on focus, but screen readers
  // read the name. A narrow table with no room for text must not lose the reason.
  const label = failed
    ? `${t('recent.withdraw')} — ${failed.words ?? t(`recent.withdrawError.${failed.kind}`)}`
    : t(pending ? 'recent.withdrawing' : 'recent.withdraw');
  return (
    <Tooltip title={label}>
      {/* A disabled button emits no events, so the tooltip would not open; the span receives them. */}
      <span>
        <IconButton
          color={failed ? 'error' : 'default'}
          disabled={pending}
          onClick={() => onWithdraw(externalId)}
          aria-label={label}
        >
          <WithdrawIcon sx={{ fontSize: 16 }} />
        </IconButton>
      </span>
    </Tooltip>
  );
}

/** Outcome, never by colour alone: an icon and text come with it. */
function Result({ outcome }: { outcome: OrderOutcome }) {
  const { t } = useTranslation('simulation');
  const tone = resultTone(outcome);
  const state = outcome.kind === 'accepted' ? outcome.state : null;
  // Deadline exceeded and orphaned share tones with failed and cancelled, so without an icon they
  // blur. A clock (deadline) and a history icon (lost to a restart) make them readable by shape too.
  const Icon =
    tone === 'success'
      ? CompletedIcon
      : outcome.kind === 'refused'
        ? RefusedIcon
        : outcome.kind === 'unreachable'
          ? UnreachableIcon
          : state === 'deadline_exceeded'
            ? DeadlineIcon
            : state === 'orphaned'
              ? OrphanedIcon
              : tone === 'error'
                ? FailedIcon
                : InFlightIcon;
  return (
    <Stack direction="row" alignItems="center" sx={{ gap: 0.5 }}>
      <Icon sx={{ fontSize: 15, color: `${tone}.main` }} />
      <Typography sx={{ fontSize: fs.caption, whiteSpace: 'nowrap' }}>{t(RESULT_LABEL[resultKey(outcome)])}</Typography>
    </Stack>
  );
}

/**
 * Why, as text on the row: someone coming down from "rejected N" must see the reason (a tooltip
 * does not open without a mouse). A cancel says whether it landed before or after assignment, as
 * the next step differs; one the fleet refused says why and where the payload goes instead. An order split into several missions says how many; one is the common
 * case and is not shown, so a split stands out.
 */
function Reason({ outcome }: { outcome: OrderOutcome }) {
  const { t } = useTranslation('simulation');
  if (outcome.kind !== 'accepted') return <>{outcome.message || '—'}</>;
  const parts = [
    outcome.reason ? t(`reasons.${outcome.reason}`) : outcome.cancel_kind ? t(`cancelKind.${outcome.cancel_kind}`) : null,
    outcome.cancel_refusal ? t('recent.cancelRefused', { why: t(`cancelRefusal.${outcome.cancel_refusal}`) }) : null,
    outcome.diverted_to ? t('recent.divertedTo', { place: outcome.diverted_to }) : null,
    (outcome.mission_ids?.length ?? 0) > 1 ? t('missionCount', { count: outcome.mission_ids?.length ?? 0 }) : null,
  ].filter((part): part is string => part !== null);
  return parts.length > 0 ? <>{parts.join(' · ')}</> : <Box component="span" sx={{ color: 'probe.textFaint' }}>—</Box>;
}
