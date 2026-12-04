import { useEffect, useState } from 'react';
import {
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  LinearProgress,
  MenuItem,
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
import { useTranslation } from 'react-i18next';
import { apiClient } from '../../api/client';
import type { components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { Cancel, CheckCircle, Dns, HelpOutline, History, Refresh, WarningAmber } from '../../components/icons';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';
import { localClock } from '../fleet/fleetRewind';
import { notificationEnqueued } from '../ui/uiSlice';
import { failuresFirst, formatOffset, timeFaultCode } from './settingsDraft';

type HostClocks = components['schemas']['HostClocks'];
type HostClock = components['schemas']['HostClock'];
type SyncRun = components['schemas']['SyncRun'];
type SyncResult = components['schemas']['SyncResult'];

/** A time not yet known, as a host never measured has, reads as a dash rather than the epoch. */
const clockOf = (iso: string | null | undefined) => (iso ? localClock(new Date(iso).getTime()) : '—');

/**
 * Every agent host's clock against this server's, with who keeps it and the sync actions
 * (ADR-080).
 *
 * The server measures each host every minute and judges a reading stale itself: the screen's own
 * clock is one of the clocks being compared, so it cannot tell how old a reading is. A stale row
 * reads "stale" in place of its level, its offset faint, since a stalled number that looks normal
 * is the one that misleads. Who keeps a clock and a sync are written at once, apart from the
 * settings' save; below administrator the table only reads.
 */
export default function HostClockTable({
  clocks,
  canWrite,
  onChanged,
}: {
  clocks: HostClocks | null;
  canWrite: boolean;
  /** Reads the clocks again after a change or a sync. */
  onChanged: () => void;
}) {
  const { t } = useTranslation('solution');
  const dispatch = useAppDispatch();
  const [confirm, setConfirm] = useState<'all' | HostClock | null>(null);
  const [running, setRunning] = useState(false);
  const [latest, setLatest] = useState<SyncRun | null>(null);
  const [showResult, setShowResult] = useState(false);
  const [busyHost, setBusyHost] = useState<string | null>(null);

  // The last sync-all, for its link; none (404) or a failed read leaves the link out.
  useEffect(() => {
    let alive = true;
    apiClient
      .get<SyncRun>('/host-clocks/sync/latest')
      .then((run) => alive && setLatest(run))
      .catch(() => alive && setLatest(null));
    return () => {
      alive = false;
    };
  }, []);

  const hosts = clocks?.hosts ?? [];
  // A sync-all sends no list, and the server takes every host it keeps, the time server first and
  // hosts not measured yet included; only those handed to site IT stay out.
  const managed = hosts.filter((h) => h.clock_management === 'solution');
  const excluded = hosts.filter((h) => h.clock_management === 'site_it');
  const latestFailed = latest ? latest.results.filter((r) => !r.ok).length : 0;
  // A run with no end is still going, or ended without writing it; its results are not the whole.
  const latestOpen = latest !== null && !latest.finished_at;

  const fail = (key: 'managementFailed' | 'syncFailed', error: unknown) => {
    const detail = error instanceof Error ? error.message : String(error);
    dispatch(notificationEnqueued(t(`settings.clock.hosts.${key}`, { detail }), 'error'));
  };

  const setManagement = async (host: HostClock, mode: string) => {
    setBusyHost(host.instance_id);
    try {
      await apiClient.put(`/host-clocks/${host.instance_id}/management`, { mode });
      onChanged();
    } catch (error) {
      fail('managementFailed', error);
    } finally {
      setBusyHost(null);
    }
  };

  const runSync = async (scope: 'all' | HostClock) => {
    setConfirm(null);
    setRunning(true);
    try {
      const run = await apiClient.post<SyncRun>('/host-clocks/sync', {
        instance_ids: scope === 'all' ? [] : [scope.instance_id],
      });
      setLatest(run);
      setShowResult(true);
      onChanged();
    } catch (error) {
      fail('syncFailed', error);
    } finally {
      setRunning(false);
    }
  };

  return (
    <Stack spacing={1} data-settings-host-clocks>
      <Stack direction="row" alignItems="center" spacing={1.5} sx={{ minHeight: 32 }}>
        <Typography variant="subtitle2" component="h2">
          {t('settings.clock.hosts.title')}
        </Typography>
        <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
          {t('settings.clock.hosts.meta', { count: hosts.length })}
        </Typography>
        {latest && (
          <Button size="small" variant="text" onClick={() => setShowResult(true)} data-settings-sync-latest>
            {latestOpen
              ? t('settings.clock.hosts.result.lastRunning')
              : latestFailed > 0
                ? t('settings.clock.hosts.result.last', { count: latestFailed })
                : t('settings.clock.hosts.result.lastOk')}
          </Button>
        )}
        {canWrite && (
          <Button
            variant="contained"
            startIcon={<Refresh />}
            disabled={running || managed.length === 0}
            onClick={() => setConfirm('all')}
          >
            {running ? t('settings.clock.hosts.syncing') : t('settings.clock.hosts.syncAll')}
          </Button>
        )}
      </Stack>
      {running && (
        <Stack spacing={0.5} data-settings-sync-running>
          <LinearProgress />
          <Typography variant="caption" color="text.secondary">
            {t('settings.clock.hosts.running')}
          </Typography>
        </Stack>
      )}
      {hosts.length === 0 ? (
        <Typography variant="caption" color="text.secondary" sx={{ py: 1 }}>
          {t('settings.clock.hosts.empty')}
        </Typography>
      ) : (
        <Box sx={{ overflowX: 'auto', border: 1, borderColor: 'divider', borderRadius: 1 }}>
          <Table size="small" sx={{ minWidth: 860, tableLayout: 'fixed' }}>
            <TableHead sx={{ '& th': { whiteSpace: 'nowrap' } }}>
              <TableRow>
                <TableCell sx={{ width: 124 }}>{t('settings.clock.hosts.col.level')}</TableCell>
                <TableCell>{t('settings.clock.hosts.col.host')}</TableCell>
                <TableCell align="right" sx={{ width: 96 }}>
                  {t('settings.clock.hosts.col.offset')}
                </TableCell>
                <TableCell align="right" sx={{ width: 72 }}>
                  {t('settings.clock.hosts.col.rtt')}
                </TableCell>
                {/* A wider gap after the two numbers keeps them one group apart from the words. */}
                <TableCell sx={{ pl: 4 }}>{t('settings.clock.hosts.col.service')}</TableCell>
                <TableCell sx={{ width: 144 }}>{t('settings.clock.hosts.col.management')}</TableCell>
                <TableCell align="right" sx={{ width: 84 }}>
                  {t('settings.clock.hosts.col.measured')}
                </TableCell>
                <TableCell align="right" sx={{ width: 60 }}>
                  {t('settings.clock.hosts.col.action')}
                </TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {hosts.map((host) => (
                <HostRow
                  key={host.instance_id}
                  host={host}
                  canWrite={canWrite}
                  busy={running || busyHost === host.instance_id}
                  onManagement={(mode) => void setManagement(host, mode)}
                  onSync={() => setConfirm(host)}
                />
              ))}
            </TableBody>
          </Table>
        </Box>
      )}

      <Dialog open={confirm !== null} onClose={() => setConfirm(null)} maxWidth="xs" fullWidth>
        <DialogTitle>
          {confirm === 'all' || confirm === null
            ? t('settings.clock.hosts.syncAll')
            : t('settings.clock.hosts.syncOne', { name: confirm.host_name })}
        </DialogTitle>
        <DialogContent>
          <Typography sx={{ fontSize: fs.body }}>
            {confirm === 'all'
              ? t('settings.clock.hosts.confirm.allText')
              : t('settings.clock.hosts.confirm.oneText')}
          </Typography>
          {confirm === 'all' && excluded.length > 0 && (
            <Typography variant="caption" color="text.secondary" component="p" sx={{ mt: 1 }}>
              {t('settings.clock.hosts.confirm.excluded', {
                count: excluded.length,
                names: excluded.map((h) => h.host_name).join(', '),
              })}
            </Typography>
          )}
        </DialogContent>
        <DialogActions sx={{ px: 3, pb: 2 }}>
          <Button variant="outlined" color="inherit" onClick={() => setConfirm(null)}>
            {t('settings.clock.hosts.confirm.cancel')}
          </Button>
          <Button variant="contained" onClick={() => confirm && void runSync(confirm)}>
            {t('settings.clock.hosts.confirm.run')}
          </Button>
        </DialogActions>
      </Dialog>

      {latest && <SyncResultDialog open={showResult} run={latest} onClose={() => setShowResult(false)} />}
    </Stack>
  );
}

function HostRow({
  host,
  canWrite,
  busy,
  onManagement,
  onSync,
}: {
  host: HostClock;
  canWrite: boolean;
  busy: boolean;
  onManagement: (mode: string) => void;
  onSync: () => void;
}) {
  const { t } = useTranslation('solution');
  const site = host.clock_management === 'site_it';
  const tone = host.stale ? 'text.secondary' : host.level === 'error' ? 'error.main' : host.level === 'warn' ? 'probe.warningText' : 'text.primary';
  const fault = timeFaultCode(host.time_role_error_code);
  // Site IT keeps the clock, so the host has no time role and a fault left from before is not current.
  const roleError = site ? null : fault ? t(`settings.clock.hosts.reason.${fault}`) : host.time_role_error;
  const blocked = host.solution_host
    ? t('settings.clock.hosts.blockedServer')
    : site
      ? t('settings.clock.hosts.blockedSite')
      : null;
  const kind = host.host_kind ? t(`settings.clock.hosts.kind.${host.host_kind}`, { defaultValue: host.host_kind }) : '—';

  return (
    <TableRow data-host-clock={host.host_name} data-host-stale={host.stale || undefined}>
      <TableCell sx={{ verticalAlign: 'top' }}>
        <Level host={host} />
      </TableCell>
      <TableCell sx={{ verticalAlign: 'top' }}>
        <Stack direction="row" alignItems="center" useFlexGap sx={{ minWidth: 0, flexWrap: 'wrap', columnGap: 0.75, rowGap: 0.25 }}>
          <Typography sx={{ fontSize: fs.body, fontWeight: 600, overflowWrap: 'anywhere' }}>
            {host.host_name}
          </Typography>
          {host.solution_host && (
            <Chip size="small" variant="outlined" icon={<Dns />} label={t('settings.clock.hosts.timeServer')} />
          )}
        </Stack>
        <Typography noWrap sx={{ fontSize: fs.help, color: 'text.secondary' }}>
          {host.robot_serial ? `${kind} · ${host.robot_serial}` : kind}
        </Typography>
      </TableCell>
      <TableCell
        align="right"
        sx={{ verticalAlign: 'top', fontSize: fs.body, fontWeight: 600, color: tone, fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }}
      >
        {host.offset_ms == null ? '—' : formatOffset(host.offset_ms)}
      </TableCell>
      <TableCell
        align="right"
        sx={{ verticalAlign: 'top', fontSize: fs.body, color: host.stale ? 'text.secondary' : 'text.primary', fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }}
      >
        {host.rtt_ms == null ? '—' : `${Math.round(host.rtt_ms)} ms`}
      </TableCell>
      <TableCell sx={{ verticalAlign: 'top', pl: 4 }}>
        <Typography
          noWrap
          sx={{ fontSize: fs.body, color: host.time_synced === false ? 'probe.warningText' : 'text.primary' }}
        >
          {host.time_synced === true
            ? host.time_source
              ? t('settings.clock.hosts.synced', { source: host.time_source })
              : t('settings.clock.hosts.syncedNoSource')
            : host.time_synced === false
              ? t('settings.clock.hosts.unsynced')
              : '—'}
        </Typography>
        {roleError && (
          <Tooltip title={fault && host.time_role_error ? host.time_role_error : ''}>
            <Typography data-host-role-error={fault ?? 'text'} sx={{ fontSize: fs.help, color: 'probe.warningText' }}>
              {roleError}
            </Typography>
          </Tooltip>
        )}
      </TableCell>
      <TableCell sx={{ verticalAlign: 'top' }}>
        <TextField
          select
          size="small"
          fullWidth
          value={host.clock_management}
          disabled={!canWrite || busy}
          onChange={(event) => onManagement(event.target.value)}
          slotProps={{
            select: {
              SelectDisplayProps: {
                'aria-label': `${t('settings.clock.hosts.management.label')} — ${host.host_name}`,
              } as never,
            },
          }}
        >
          <MenuItem value="solution">{t('settings.clock.hosts.management.solution')}</MenuItem>
          <MenuItem value="site_it">{t('settings.clock.hosts.management.site_it')}</MenuItem>
        </TextField>
      </TableCell>
      <TableCell
        align="right"
        data-host-measured
        sx={{ verticalAlign: 'top', fontSize: fs.caption, color: host.stale ? 'probe.warningText' : 'text.secondary', fontVariantNumeric: 'tabular-nums' }}
      >
        {clockOf(host.measured_at)}
      </TableCell>
      <TableCell align="right" sx={{ verticalAlign: 'top', py: 0.5, px: 1 }}>
        {canWrite && (
          <RowIconButton
            title={blocked ?? t('settings.clock.hosts.syncOne', { name: host.host_name })}
            disabled={busy || blocked !== null}
            onClick={onSync}
          >
            <Refresh />
          </RowIconButton>
        )}
      </TableCell>
    </TableRow>
  );
}

/**
 * The level, by icon and word as well as colour. A stale reading says "stale" with when the host
 * last answered, never its last level, which would look current. A host with no reading at all is
 * also stale, but says "not measured yet" in a word of its own: it has never answered, so there
 * is no last answer to date and nothing that once worked to look for.
 */
function Level({ host }: { host: HostClock }) {
  const { t } = useTranslation('solution');
  if (!host.measured_at) {
    return (
      <Tooltip title={t('settings.clock.hosts.unmeasuredHint')}>
        <Chip size="small" variant="outlined" icon={<HelpOutline />} label={t('settings.clock.hosts.level.unmeasured')} />
      </Tooltip>
    );
  }
  if (host.stale) {
    return (
      <Tooltip title={t('settings.clock.hosts.staleHint', { time: clockOf(host.measured_at) })}>
        <Stack spacing={0.25} alignItems="flex-start">
          <Chip size="small" variant="outlined" icon={<History />} label={t('settings.clock.hosts.level.stale')} />
          <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
            {t('settings.clock.hosts.staleSince', { time: clockOf(host.measured_at) })}
          </Typography>
        </Stack>
      </Tooltip>
    );
  }
  const level = host.level === 'error' ? 'error' : host.level === 'warn' ? 'warn' : 'ok';
  const Icon = level === 'error' ? Cancel : level === 'warn' ? WarningAmber : CheckCircle;
  return (
    <Stack spacing={0.25} alignItems="flex-start">
      {level === 'ok' ? (
        <Stack direction="row" alignItems="center" spacing={0.5}>
          <Icon sx={{ fontSize: 15, color: 'success.main' }} />
          <Typography sx={{ fontSize: fs.body }}>{t('settings.clock.hosts.level.ok')}</Typography>
        </Stack>
      ) : (
        <Chip
          size="small"
          color={level === 'error' ? 'error' : 'warning'}
          variant={level === 'error' ? 'filled' : 'outlined'}
          icon={<Icon />}
          label={t(`settings.clock.hosts.level.${level}`)}
        />
      )}
      {host.level_since && (
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary', whiteSpace: 'nowrap' }}>
          {t('settings.clock.hosts.since', { time: clockOf(host.level_since) })}
        </Typography>
      )}
    </Stack>
  );
}

/** What a sync-all came to per host, the failures first and only they in strong text. */
function SyncResultDialog({ open, run, onClose }: { open: boolean; run: SyncRun; onClose: () => void }) {
  const { t } = useTranslation('solution');
  const ok = run.results.filter((r) => r.ok).length;
  return (
    <Dialog open={open} onClose={onClose} maxWidth="md" fullWidth>
      <DialogTitle>
        <Stack direction="row" alignItems="baseline" spacing={1}>
          <span>{t('settings.clock.hosts.result.title')}</span>
          <Typography component="span" variant="caption" color="text.secondary">
            {t(run.finished_at ? 'settings.clock.hosts.result.meta' : 'settings.clock.hosts.result.metaRunning', {
              time: clockOf(run.finished_at ?? run.started_at),
              ok,
              failed: run.results.length - ok,
            })}
          </Typography>
        </Stack>
      </DialogTitle>
      <DialogContent sx={{ px: 0 }}>
        <Table size="small" data-settings-sync-result>
          <TableHead>
            <TableRow>
              <TableCell sx={{ width: 84, pl: 3 }}>{t('settings.clock.hosts.result.col.result')}</TableCell>
              <TableCell>{t('settings.clock.hosts.result.col.host')}</TableCell>
              <TableCell>{t('settings.clock.hosts.result.col.reason')}</TableCell>
              <TableCell align="right" sx={{ width: 112, pr: 3 }}>
                {t('settings.clock.hosts.result.col.offset')}
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {failuresFirst(run.results).map((result) => (
              <ResultRow key={result.instance_id} result={result} />
            ))}
          </TableBody>
        </Table>
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button variant="contained" onClick={onClose}>
          {t('settings.clock.hosts.result.close')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

function ResultRow({ result }: { result: SyncResult }) {
  const { t } = useTranslation('solution');
  const fault = timeFaultCode(result.reason_code);
  return (
    <TableRow data-sync-result={result.host_name} data-sync-ok={result.ok}>
      <TableCell sx={{ pl: 3 }}>
        <Stack direction="row" alignItems="center" spacing={0.5} sx={{ color: result.ok ? 'success.main' : 'error.main' }}>
          {result.ok ? <CheckCircle sx={{ fontSize: 15 }} /> : <Cancel sx={{ fontSize: 15 }} />}
          <Typography sx={{ fontSize: fs.caption, fontWeight: 600 }}>
            {t(result.ok ? 'settings.clock.hosts.result.ok' : 'settings.clock.hosts.result.failed')}
          </Typography>
        </Stack>
      </TableCell>
      <TableCell sx={{ fontSize: fs.body, fontWeight: 600 }}>{result.host_name}</TableCell>
      <TableCell sx={{ fontSize: fs.caption }}>
        {result.ok ? (
          <Box component="span" sx={{ color: 'text.secondary' }}>
            {result.source ?? '—'}
          </Box>
        ) : (
          <>
            <Box component="span">{fault ? t(`settings.clock.hosts.reason.${fault}`) : result.reason}</Box>
            {fault && result.reason && (
              <Box component="span" sx={{ display: 'block', fontFamily: MONO_FONT, color: 'text.secondary' }}>
                {result.reason}
              </Box>
            )}
          </>
        )}
      </TableCell>
      <TableCell align="right" sx={{ pr: 3, fontSize: fs.caption, fontVariantNumeric: 'tabular-nums' }}>
        {result.ok && typeof result.offset_ms === 'number' ? formatOffset(result.offset_ms) : '—'}
      </TableCell>
    </TableRow>
  );
}
