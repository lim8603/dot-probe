import {
  Box,
  Button,
  Chip,
  Divider,
  IconButton,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
} from '@mui/material';
import {
  Add as AddIcon,
  CheckCircle as CompletedIcon,
  Cancel as RefusedIcon,
  DeleteOutline as DeleteIcon,
  EditOutlined as EditIcon,
  ErrorOutline as FailedIcon,
  History as OrphanedIcon,
  HourglassEmpty as InFlightIcon,
  Schedule as DeadlineIcon,
  WarningAmber as UnreachableIcon,
  DoDisturbOn as WithdrawIcon,
} from '../../components/icons';
import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import EmptyState from '../../components/EmptyState';
import RunningSolutionPicker from '../fleet/RunningSolutionPicker';
import { servedElsewhere } from '../fleet/servingGate';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { localClock } from '../fleet/fleetRewind';
import { fs } from '../../theme/tokens';
import {
  useOrderSim,
  useRunControl,
  useWithdraw,
  type OrderSimState,
  type WithdrawError,
} from './useOrderSim';
import ReservationDialog from './ReservationDialog';
import { useSimTarget } from './useSimTarget';
import {
  useScenario,
  type SimulationReservation,
  type UpsertReservation,
} from './useScenario';
import {
  countdown,
  editableRowAt,
  inFlight,
  inflowByDestination,
  isWithdrawable,
  nextDueWallMs,
  ordersPerHour,
  rejectionBars,
  resultKey,
  resultTone,
  tallyCells,
  type OrderOutcome,
  type ResultKey,
  type ScheduleView,
  type SimSnapshot,
  type Tally,
  type TallyCellKey,
} from './orderSimTypes';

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

/**
 * The single outer frame: one outlined card (radius 10, padding 16/20/20) wraps the run bar,
 * tally, schedules and recent publications, the same geometry as the master-data and
 * solution pages. Loading and no-simulator states sit in the same frame. Inside, sections
 * are a title plus divider with no nested borders.
 */
function Frame({ bar, children }: { bar: ReactNode; children: ReactNode }) {
  return (
    <Box sx={{ height: '100%', display: 'flex', flexDirection: 'column' }}>
      {bar}
      <Box sx={{ px: 3.5, py: 2, flex: 1, minHeight: 0, boxSizing: 'border-box', overflow: 'auto' }}>
        <Paper
          variant="outlined"
          data-testid="order-simulation-frame"
          sx={{
            minHeight: 640,
            borderRadius: 2.5,
            px: 2.5,
            pt: 2,
            pb: 2.5,
            display: 'flex',
            flexDirection: 'column',
            gap: 2,
            minWidth: 0,
          }}
        >
          {children}
        </Paper>
      </Box>
    </Box>
  );
}

/** A panel-sized empty state centred in the card. */
function Centered({ children }: { children: ReactNode }) {
  return (
    <Box sx={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', p: 2 }}>
      {children}
    </Box>
  );
}

/**
 * Order simulation view: the simulation picked above, then its simulator's run bar with start,
 * stop and reset, the tally, the schedule list with reservation editing, and recent publications
 * with targeted cancel. A simulation not running shows only its reservations, to edit before the
 * start.
 */
export default function OrderSimulationView() {
  const { t } = useTranslation(['simulation']);
  const target = useSimTarget();
  const { snapshot, error, loading } = useOrderSim(target.url);
  // The simulator reports a binding to another solution than the picked one: its schedules and
  // tally are not this solution's, so they are not shown as if they were.
  const elsewhere =
    target.picked && snapshot ? servedElsewhere(target.picked.id, snapshot.solution_id, target.sims) : null;

  // Live bar: a full-width white strip with a bottom rule, as on the fleet screen.
  const bar = (
    <Stack
      direction="row"
      spacing={2}
      alignItems="center"
      useFlexGap
      sx={{ px: 3.5, py: 1.25, bgcolor: 'background.paper', borderBottom: 1, borderColor: 'divider', flex: 'none' }}
    >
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
    </Stack>
  );

  // A simulation that is not running has no simulator to read: its reservations are edited for
  // the next start.
  if (target.picked && !target.picked.running) {
    return (
      <Frame bar={bar}>
        <IdleReservations solutionId={target.picked.id} />
      </Frame>
    );
  }
  if (target.picked && target.urlError !== null) {
    return (
      <Frame bar={bar}>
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
      <Frame bar={bar}>
        <Typography color="text.secondary" sx={{ p: 2 }}>
          {t('simulation:loading')}
        </Typography>
      </Frame>
    );
  }
  if (!snapshot || target.url === null) {
    return (
      <Frame bar={bar}>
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
      <Frame bar={bar}>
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

  return (
    <Frame bar={bar}>
      <RunBar url={target.url} snapshot={snapshot} error={error} />
      <Reconciliation snapshot={snapshot} />
      <Stack direction={{ xs: 'column', xl: 'row' }} sx={{ gap: 2.5, minWidth: 0 }}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Schedules snapshot={snapshot} />
        </Box>
        {/* Stacked when narrow, side by side when wide; one rule between the sections. */}
        <Box
          sx={{
            flex: 1,
            minWidth: 0,
            // Only the width is responsive: a responsive border shorthand lets the media rule reset the
            // colour to currentColor.
            borderStyle: 'solid',
            borderColor: 'divider',
            borderWidth: { xs: '1px 0 0 0', xl: '0 0 0 1px' },
            pt: { xs: 2, xl: 0 },
            pl: { xs: 0, xl: 2.5 },
          }}
        >
          <RecentPublications url={target.url} snapshot={snapshot} />
        </Box>
      </Stack>
    </Frame>
  );
}

/**
 * Run bar: elapsed time, simulation rate and connection; the simulator is the picked solution's.
 *
 * The simulation rate is not the fleet view's speed: the fleet view's speeds are rewind
 * playback (client only), while this rate is how much faster the simulation clock runs than
 * the wall clock (server). Hence its own label, and no reason for the value sets to match.
 */
function RunBar({
  url,
  snapshot,
  error,
}: {
  url: string;
  snapshot: SimSnapshot;
  error: OrderSimState['error'];
}) {
  const { t } = useTranslation('simulation');
  const { busy, failed, send } = useRunControl(url);
  // No scenario to start. Shipped builds have no file path (ADR-070), so `none` means no
  // solution has started this simulator yet. A stopped scenario does not count: it must be
  // resumable.
  const cannotStart = !snapshot.running && snapshot.config_source === 'none';
  const nextMs = nextDueWallMs(snapshot.schedules, snapshot.rate);
  // An expired token and a dead simulator are different problems: one is fixed by reloading,
  // the other needs a look at the process. One message for both sends people to the wrong place.
  const connLabel =
    error === 'unauthorized' ? 'conn.unauthorized' : error ? 'conn.stale' : 'conn.live';
  return (
    <Box sx={{ pb: 2, borderBottom: 1, borderColor: 'divider' }}>
      <Stack direction="row" alignItems="center" sx={{ gap: 2, flexWrap: 'wrap' }}>
        <Chip
          color={error ? 'warning' : 'success'}
          variant={error ? 'outlined' : 'filled'}
          icon={error ? <UnreachableIcon /> : undefined}
          label={t(connLabel)}
        />
        {/*
         * A separate chip from the connection: when the numbers stop growing, a dead simulator and a
         * stopped one call for different next steps, and one chip would blur them.
         */}
        <Chip
          color={snapshot.running ? 'success' : 'warning'}
          variant="outlined"
          label={t(snapshot.running ? 'runBar.running' : 'runBar.stopped')}
        />
        <Field label={t('runBar.elapsed')} value={countdown(snapshot.elapsed_ms)} />
        <Field label={t('runBar.speed')} value={`${snapshot.rate}×`} />
        <Field
          label={t('runBar.nextDue')}
          value={nextMs === null ? '—' : countdown(nextMs)}
        />
        {/*
         * Start and stop are never shown together: what is possible now is the current state. There
         * is no rate control here: the clock is shared with the robot simulation, so drawing it as
         * a dial owned by this screen would be a lie.
         */}
        <Stack direction="row" sx={{ gap: 0.5, ml: 'auto' }}>
          {/*
           * A simulator nobody started cannot be started here (ADR-070): this bar pauses and resumes a
           * running scenario, and starting is the solution's start. The button stays visible, disabled
           * with the reason, because a missing button reads as "this screen has no such function".
           */}
          <Tooltip title={cannotStart ? t('runBar.notStartedBySolution') : ''}>
            <span>
              <Button
                // Start is the primary action (filled), stop the secondary one (grey outline).
                variant={snapshot.running ? 'outlined' : 'contained'}
                color={snapshot.running ? 'inherit' : 'primary'}
                disabled={busy || cannotStart}
                onClick={() => send(snapshot.running ? 'stop' : 'start')}
              >
                {t(snapshot.running ? 'runBar.stop' : 'runBar.start')}
              </Button>
            </span>
          </Tooltip>
          <Button variant="outlined" color="inherit" disabled={busy} onClick={() => send('reset')}>
            {t('runBar.reset')}
          </Button>
        </Stack>
        {failed && (
          <Typography sx={{ fontSize: fs.caption, color: 'error.main' }}>
            {t('runBar.controlFailed')}
          </Typography>
        )}
      </Stack>
    </Box>
  );
}

function Field({ label, value }: { label: string; value: string }) {
  return (
    <Stack sx={{ minWidth: 0 }}>
      <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{label}</Typography>
      <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>
        {value}
      </Typography>
    </Stack>
  );
}

/** Tally: what the simulator sent versus what the fleet knows. */
function Reconciliation({ snapshot }: { snapshot: SimSnapshot }) {
  const { t } = useTranslation(['simulation']);
  const cells = tallyCells(snapshot.tally);
  const unreachable = snapshot.tally.unreachable;
  const orphaned = snapshot.tally.orphaned;
  return (
    <Box component="section" sx={{ pb: 2, borderBottom: 1, borderColor: 'divider' }}>
      <Stack direction="row" alignItems="baseline" sx={{ gap: 1, mb: 1.5 }}>
        <Typography sx={{ fontWeight: 700 }}>{t('simulation:reconcile.title')}</Typography>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
          {t('simulation:reconcile.hint')}
        </Typography>
      </Stack>
      {/* Seven cells as a borderless figures row; no panel nested inside the frame. */}
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fill, minmax(112px, 1fr))',
          columnGap: 2,
          rowGap: 1.5,
        }}
      >
        {cells.map((cell) => (
          <Stack key={cell.key} data-tally={cell.key} sx={{ minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
              {t(RECONCILE_LABEL[cell.key])}
            </Typography>
            <Typography variant="kpi">{cell.value}</Typography>
          </Stack>
        ))}
      </Box>
      <RejectionBars tally={snapshot.tally} />
      <Stack sx={{ mt: 1.5, gap: 0.5 }}>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
          {t('simulation:reconcile.inFlight', { count: inFlight(snapshot.tally) })}
        </Typography>
        {/*
         * Unreachable is not a rejection: nobody judged it. Shown only when non-zero, since an alert
         * that is always on becomes background.
         */}
        {unreachable > 0 && (
          <Typography sx={{ fontSize: fs.caption, color: 'probe.warningText' }}>
            {t('simulation:reconcile.unreachable', { count: unreachable })}
          </Typography>
        )}
        {/*
         * Orphans are not a standing cell: zero in a clean run, then a jump by the whole in-flight
         * count when the fleet restarts. That jump is the restart symptom, and a permanent zero cell
         * would bury the signal (server `Tally::orphaned`).
         */}
        {orphaned > 0 && (
          <Typography sx={{ fontSize: fs.caption, color: 'probe.warningText' }}>
            {t('simulation:reconcile.orphaned', { count: orphaned })}
          </Typography>
        )}
      </Stack>
    </Box>
  );
}

/**
 * Distribution per reason: why rejections happened (ADR-034).
 *
 * Zero reasons are not drawn: seven permanent rows would leave six empty forever, and that
 * wall would bury the one real rejection. With no reasons at all the block is absent.
 */
function RejectionBars({ tally }: { tally: Tally }) {
  const { t } = useTranslation('simulation');
  const bars = rejectionBars(tally);
  if (bars.length === 0) return null;
  const max = Math.max(...bars.map(([, count]) => count));

  return (
    <Stack sx={{ mt: 1.5, gap: 0.75 }}>
      <Typography sx={{ fontSize: fs.caption, fontWeight: 600, color: 'text.secondary' }}>
        {t('reasons.title')}
      </Typography>
      {bars.map(([reason, count]) => (
        <Stack key={reason} direction="row" alignItems="center" sx={{ gap: 1 }}>
          <Typography sx={{ fontSize: fs.caption, minWidth: 116, color: 'text.secondary' }}>
            {t(`reasons.${reason}`)}
          </Typography>
          {/* The bar is decoration: the number sits beside it, and screen readers read only the text. */}
          <Box
            aria-hidden
            sx={{
              height: 8,
              borderRadius: 1,
              bgcolor: 'error.light',
              width: `${Math.max(4, (count / max) * 100)}%`,
              maxWidth: 240,
            }}
          />
          <Typography sx={{ fontSize: fs.caption, fontVariantNumeric: 'tabular-nums' }}>
            {count}
          </Typography>
        </Stack>
      ))}
    </Stack>
  );
}

/**
 * Schedule list, the core of this screen and its editing surface.
 *
 * The table draws `/state` (run facts: next publish, cumulative counts), and edit actions
 * attach the Solution DB rows (id and version) by index and name. ADR-043 guarantees the two
 * orders match; a row that drifts between a push and a poll loses its actions until the
 * next poll. Editing works only on a bound simulator, and only starting a solution in
 * simulation mode binds one, so this surface never appears for a live solution.
 */
function Schedules({ snapshot }: { snapshot: SimSnapshot }) {
  const { t } = useTranslation('simulation');
  const scenario = useScenario(snapshot.solution_id);
  const [dialog, setDialog] = useState<{ open: boolean; row: SimulationReservation | null }>({
    open: false,
    row: null,
  });
  const [doomed, setDoomed] = useState<SimulationReservation | null>(null);
  const [saving, setSaving] = useState(false);
  const bound = Boolean(snapshot.solution_id);

  const perHour = ordersPerHour(snapshot.schedules);
  const inflow = inflowByDestination(snapshot.schedules);
  const active = snapshot.schedules.filter((s) => s.next_due_in_ms !== null).length;

  const save = async (body: UpsertReservation) => {
    setSaving(true);
    const ok = dialog.row
      ? await scenario.updateRow(dialog.row, body)
      : await scenario.addRow(body);
    setSaving(false);
    if (ok) setDialog({ open: false, row: null });
  };
  const remove = async () => {
    if (!doomed) return;
    setSaving(true);
    const ok = await scenario.removeRow(doomed);
    setSaving(false);
    if (ok) setDoomed(null);
  };

  const addButton = (
    <span>
      <Button
        variant="contained"
        startIcon={<AddIcon />}
        disabled={!bound}
        onClick={() => setDialog({ open: true, row: null })}
        data-testid="reservation-add"
      >
        {t('schedules.add')}
      </Button>
    </span>
  );

  return (
    <Box component="section" sx={{ height: '100%' }}>
      <Stack direction="row" alignItems="center" sx={{ mb: 1, gap: 1 }}>
        <Typography sx={{ fontWeight: 700, flex: 1 }}>{t('schedules.title')}</Typography>
        {/*
         * When unbound the tooltip gives the reason; a disabled button emits no events, so the span
         * receives them.
         */}
        {bound ? addButton : <Tooltip title={t('schedules.addUnbound')}>{addButton}</Tooltip>}
      </Stack>
      {snapshot.schedules.length === 0 ? (
        <EmptyState
          variant="panel"
          title={t('schedules.empty.title')}
          description={t(bound ? 'schedules.empty.boundBody' : 'schedules.empty.body')}
        />
      ) : (
        <>
          <Stack sx={{ gap: 0.25, mb: 1 }}>
            <Typography sx={{ fontSize: fs.body }}>
              {t('schedules.summary', {
                total: snapshot.schedules.length,
                active,
                perHour: Math.round(perHour),
              })}
            </Typography>
            {/*
             * Shared destinations are normal: load on a merge point is spread over the schedule rows
             * and stays invisible unless summed here.
             */}
            <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
              {inflow
                .map(([dest, rate]) => `${dest} ${Math.round(rate)}/h`)
                .join(' · ')}
            </Typography>
          </Stack>
          <Divider />
          <Table>
            <TableHead sx={{ '& th': { whiteSpace: 'nowrap' } }}>
              <TableRow>
                <TableCell>{t('schedules.col.name')}</TableCell>
                <TableCell>{t('schedules.col.route')}</TableCell>
                <TableCell align="right">{t('schedules.col.period')}</TableCell>
                <TableCell align="right">{t('schedules.col.next')}</TableCell>
                <TableCell align="right">{t('schedules.col.published')}</TableCell>
                {bound && <TableCell align="right" sx={{ width: 76 }} />}
              </TableRow>
            </TableHead>
            <TableBody>
              {snapshot.schedules.map((s, i) => (
                <ScheduleRow
                  key={s.name}
                  schedule={s}
                  rate={snapshot.rate}
                  editable={bound ? editableRowAt(s, scenario.rows, i) : null}
                  showActions={bound}
                  onEdit={(row) => setDialog({ open: true, row })}
                  onDelete={setDoomed}
                />
              ))}
            </TableBody>
          </Table>
        </>
      )}
      {scenario.error && !dialog.open && (
        <Typography sx={{ mt: 1, fontSize: fs.caption, color: 'error.main' }}>
          {scenario.error}
        </Typography>
      )}
      <ReservationDialog
        open={dialog.open}
        row={dialog.row}
        saving={saving}
        error={dialog.open ? scenario.error : null}
        onSave={(body) => void save(body)}
        onClose={() => setDialog({ open: false, row: null })}
      />
      <ConfirmDeleteDialog
        open={doomed !== null}
        targetName={doomed?.name ?? ''}
        deleting={saving}
        onConfirm={() => void remove()}
        onClose={() => setDoomed(null)}
      />
    </Box>
  );
}

/**
 * Reservations of a simulation that is not running, edited before its start (ADR-046). There are no
 * run facts to show: the Solution rows are the whole truth until the simulator takes them at the
 * start, so the table carries only what the reservation says.
 */
function IdleReservations({ solutionId }: { solutionId: string }) {
  const { t } = useTranslation('simulation');
  const scenario = useScenario(solutionId);
  const [dialog, setDialog] = useState<{ open: boolean; row: SimulationReservation | null }>({
    open: false,
    row: null,
  });
  const [doomed, setDoomed] = useState<SimulationReservation | null>(null);
  const [saving, setSaving] = useState(false);

  const save = async (body: UpsertReservation) => {
    setSaving(true);
    const ok = dialog.row ? await scenario.updateRow(dialog.row, body) : await scenario.addRow(body);
    setSaving(false);
    if (ok) setDialog({ open: false, row: null });
  };
  const remove = async () => {
    if (!doomed) return;
    setSaving(true);
    const ok = await scenario.removeRow(doomed);
    setSaving(false);
    if (ok) setDoomed(null);
  };

  return (
    <Box component="section" data-testid="idle-reservations">
      <Stack direction="row" alignItems="center" sx={{ mb: 1, gap: 1 }}>
        <Typography sx={{ fontWeight: 700, flex: 1 }}>{t('schedules.title')}</Typography>
        <Button
          variant="contained"
          startIcon={<AddIcon />}
          onClick={() => setDialog({ open: true, row: null })}
          data-testid="reservation-add"
        >
          {t('schedules.add')}
        </Button>
      </Stack>
      {scenario.loading && scenario.rows.length === 0 ? (
        <Typography color="text.secondary" sx={{ p: 2 }}>
          {t('loading')}
        </Typography>
      ) : scenario.rows.length === 0 ? (
        <EmptyState variant="panel" title={t('schedules.empty.title')} description={t('schedules.empty.boundBody')} />
      ) : (
        <Table>
          <TableHead sx={{ '& th': { whiteSpace: 'nowrap' } }}>
            <TableRow>
              <TableCell>{t('schedules.col.name')}</TableCell>
              <TableCell>{t('schedules.col.route')}</TableCell>
              <TableCell align="right">{t('schedules.col.period')}</TableCell>
              <TableCell align="right" sx={{ width: 76 }} />
            </TableRow>
          </TableHead>
          <TableBody>
            {scenario.rows.map((row) => (
              <TableRow key={row.id}>
                <TableCell>
                  <Stack direction="row" alignItems="center" sx={{ gap: 1 }}>
                    <Typography sx={{ fontSize: fs.body }}>{row.name}</Typography>
                    {row.paused && <Chip label={t('schedules.paused')} />}
                  </Stack>
                  <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{row.payload_type}</Typography>
                </TableCell>
                <TableCell sx={{ fontSize: fs.body, whiteSpace: 'nowrap' }}>
                  {row.origin} → {row.destination}
                </TableCell>
                <TableCell align="right" sx={{ fontSize: fs.body, fontVariantNumeric: 'tabular-nums' }}>
                  {row.jitter_secs > 0 ? `${row.period_secs}s ±${row.jitter_secs}` : `${row.period_secs}s`}
                </TableCell>
                <TableCell align="right" sx={{ py: 0.5, px: 1, whiteSpace: 'nowrap' }}>
                  <Stack direction="row" spacing={0.5} sx={{ justifyContent: 'flex-end' }}>
                    <RowIconButton title={t('schedules.edit', { name: row.name })} onClick={() => setDialog({ open: true, row })}>
                      <EditIcon />
                    </RowIconButton>
                    <RowIconButton title={t('schedules.delete', { name: row.name })} color="error" onClick={() => setDoomed(row)}>
                      <DeleteIcon />
                    </RowIconButton>
                  </Stack>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      {scenario.error && !dialog.open && (
        <Typography sx={{ mt: 1, fontSize: fs.caption, color: 'error.main' }}>{scenario.error}</Typography>
      )}
      <ReservationDialog
        open={dialog.open}
        row={dialog.row}
        saving={saving}
        error={dialog.open ? scenario.error : null}
        onSave={(body) => void save(body)}
        onClose={() => setDialog({ open: false, row: null })}
      />
      <ConfirmDeleteDialog
        open={doomed !== null}
        targetName={doomed?.name ?? ''}
        deleting={saving}
        onConfirm={() => void remove()}
        onClose={() => setDoomed(null)}
      />
    </Box>
  );
}

function ScheduleRow({
  schedule,
  rate,
  editable,
  showActions,
  onEdit,
  onDelete,
}: {
  schedule: ScheduleView;
  rate: number;
  /** The editable store row matched to this run row; without a match the actions are omitted. */
  editable: SimulationReservation | null;
  showActions: boolean;
  onEdit: (row: SimulationReservation) => void;
  onDelete: (row: SimulationReservation) => void;
}) {
  const { t } = useTranslation('simulation');
  // Rows that will not publish again are dimmed, so their absence from the sum is readable. The
  // dimming is the secondary text colour, not opacity: faded text falls short of 4.5:1.
  const nextDueMs = schedule.next_due_in_ms;
  const dormant = nextDueMs === null;
  return (
    <TableRow sx={dormant ? { '& .MuiTableCell-root, & .MuiTypography-root': { color: 'text.secondary' } } : undefined}>
      <TableCell>
        <Stack direction="row" alignItems="center" sx={{ gap: 1 }}>
          <Typography sx={{ fontSize: fs.body }}>{schedule.name}</Typography>
          {schedule.paused && <Chip label={t('schedules.paused')} />}
        </Stack>
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
          {schedule.payload_type}
        </Typography>
      </TableCell>
      <TableCell sx={{ fontSize: fs.body, whiteSpace: 'nowrap' }}>
        {schedule.origin} → {schedule.destination}
      </TableCell>
      <TableCell align="right" sx={{ fontSize: fs.body, fontVariantNumeric: 'tabular-nums' }}>
        {schedule.jitter_secs > 0
          ? `${schedule.period_secs}s ±${schedule.jitter_secs}`
          : `${schedule.period_secs}s`}
      </TableCell>
      <TableCell align="right" sx={{ fontSize: fs.body, fontVariantNumeric: 'tabular-nums' }}>
        {nextDueMs === null ? '—' : countdown(nextDueMs / rate)}
      </TableCell>
      <TableCell align="right" sx={{ fontSize: fs.body, fontVariantNumeric: 'tabular-nums' }}>
        {schedule.limit === null
          ? schedule.published
          : `${schedule.published}/${schedule.limit}`}
      </TableCell>
      {showActions && (
        <TableCell align="right" sx={{ py: 0.5, px: 1, whiteSpace: 'nowrap' }}>
          {/*
           * Row actions: the same 28px outlined icon buttons as master-data lists, with the meaning
           * in the tooltip text.
           */}
          {editable && (
            <Stack direction="row" spacing={0.5} sx={{ justifyContent: 'flex-end' }}>
              <RowIconButton title={t('schedules.edit', { name: schedule.name })} onClick={() => onEdit(editable)}>
                <EditIcon />
              </RowIconButton>
              <RowIconButton
                title={t('schedules.delete', { name: schedule.name })}
                color="error"
                onClick={() => onDelete(editable)}
              >
                <DeleteIcon />
              </RowIconButton>
            </Stack>
          )}
        </TableCell>
      )}
    </TableRow>
  );
}

/** Recent publications: where the tally lands, plus targeted cancel. */
function RecentPublications({ url, snapshot }: { url: string; snapshot: SimSnapshot }) {
  const { t } = useTranslation('simulation');
  const { pending, failed, withdraw } = useWithdraw(url);
  return (
    <Box component="section" sx={{ height: '100%' }}>
      <Stack direction="row" alignItems="baseline" sx={{ gap: 1, mb: 1 }}>
        <Typography sx={{ fontWeight: 700 }}>{t('recent.title')}</Typography>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
          {t('recent.count', { count: snapshot.recent.length })}
        </Typography>
      </Stack>
      {snapshot.recent.length === 0 ? (
        <EmptyState variant="panel" title={t('recent.empty')} />
      ) : (
        /*
         * The action column makes six columns, which do not fit a half-width panel. Hiding the
         * reason in a tooltip would leave someone coming down from the tally without the why, so the
         * table keeps its width and the panel scrolls horizontally.
         */
        <Box sx={{ maxHeight: 420, overflowY: 'auto', overflowX: 'auto' }}>
          <Table stickyHeader sx={{ minWidth: 560 }}>
            <TableHead sx={{ '& th': { whiteSpace: 'nowrap' } }}>
              <TableRow>
                <TableCell>{t('recent.col.time')}</TableCell>
                <TableCell>{t('recent.col.order')}</TableCell>
                <TableCell>{t('recent.col.schedule')}</TableCell>
                <TableCell>{t('recent.col.route')}</TableCell>
                <TableCell>{t('recent.col.result')}</TableCell>
                <TableCell align="right" sx={{ width: 48 }}>
                  {t('recent.col.action')}
                </TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {snapshot.recent.map((p) => (
                <TableRow key={p.external_id}>
                  <TableCell sx={{ fontSize: fs.caption, fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }}>
                    {localClock(p.wall_time_ms)}
                  </TableCell>
                  <TableCell sx={{ fontSize: fs.caption, whiteSpace: 'nowrap' }}>{p.external_id}</TableCell>
                  <TableCell sx={{ fontSize: fs.caption, whiteSpace: 'nowrap' }}>{p.schedule}</TableCell>
                  <TableCell sx={{ fontSize: fs.caption, whiteSpace: 'nowrap' }}>
                    {p.origin} → {p.destination}
                  </TableCell>
                  <TableCell>
                    <Result outcome={p.outcome} />
                  </TableCell>
                  <TableCell align="right" sx={{ p: 0.25 }}>
                    <WithdrawAction
                      externalId={p.external_id}
                      outcome={p.outcome}
                      pending={pending[p.external_id] === true}
                      failed={failed[p.external_id]}
                      onWithdraw={withdraw}
                    />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Box>
      )}
    </Box>
  );
}

/**
 * Targeted cancel button: the half a random cancel rate cannot do.
 *
 * Random cancels are background noise: they fire unpredictably and do not reproduce.
 * Whether the fleet handles an in-flight cancel correctly can only be seen by pressing that
 * order at that moment.
 *
 * Finished rows draw nothing: a dimmed button looks pressable, and its failure, which is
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
  failed?: WithdrawError;
  onWithdraw: (externalId: string) => void;
}) {
  const { t } = useTranslation('simulation');
  if (!isWithdrawable(outcome)) return null;
  // The reason goes into the accessible name: a tooltip also opens on focus, but screen
  // readers read the name. A narrow table with no room for text must not lose the reason.
  const label = failed
    ? `${t('recent.withdraw')} — ${t(`recent.withdrawError.${failed}`)}`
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
  const key = resultKey(outcome);
  const state = outcome.kind === 'accepted' ? outcome.state : null;
  // Deadline exceeded and orphaned share tones with failed and cancelled, so without an icon
  // they blur. A clock (deadline) and a history icon (lost to a restart) make them readable by
  // shape as well.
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
  // The reason is attached to the row as text: someone coming down from "rejected N" in the
  // tally must see why (a tooltip does not open without a mouse). Cancel too: before or after
  // assignment calls for a different next step.
  const rejection =
    outcome.kind !== 'accepted'
      ? undefined
      : outcome.reason
        ? t(`reasons.${outcome.reason}`)
        : outcome.cancel_kind
          ? t(`cancelKind.${outcome.cancel_kind}`)
          : undefined;
  const hint = outcome.kind === 'accepted' ? undefined : outcome.message;
  // How many missions an order split into. A count of one is not shown: it is the common case,
  // and showing it would turn the number into background. What must stand out is an order
  // split into several legs.
  const legs = outcome.kind === 'accepted' ? (outcome.mission_ids?.length ?? 0) : 0;
  const label = (
    <Stack direction="row" alignItems="center" sx={{ gap: 0.5 }}>
      <Icon sx={{ fontSize: 15, color: `${tone}.main` }} />
      <Typography sx={{ fontSize: fs.caption }}>
        {t(RESULT_LABEL[key])}
        {rejection && ` · ${rejection}`}
        {legs > 1 && ` · ${t('missionCount', { count: legs })}`}
      </Typography>
    </Stack>
  );
  return hint ? <Tooltip title={hint}>{label}</Tooltip> : label;
}
