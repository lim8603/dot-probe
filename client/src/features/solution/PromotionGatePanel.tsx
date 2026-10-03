import { useCallback, useEffect, useState, type ReactElement } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  CircularProgress,
  FormControlLabel,
  List,
  ListItem,
  ListItemIcon,
  ListItemText,
  Stack,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import {
  Cancel as CancelOutlinedIcon,
  CheckCircle as CheckCircleOutlineIcon,
  HourglassEmpty as HourglassEmptyIcon,
  LockOpen as LockOpenIcon,
  Schedule as ScheduleIcon,
  SwapHoriz as SwapHorizIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../../features/ui/uiSlice';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { GATE_GROUPS, messageParams } from './solutionMeta';
import { useMapVersion } from './useMapVersions';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { asStringArray } from '../master/capabilityList';
import { formatDateTime } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';
import { errorText } from '../master/refusalText';

type Solution = components['schemas']['Solution'];
type PromoteOutcome = components['schemas']['PromoteOutcome'];
type PromotionGate = components['schemas']['PromotionGate'];
type CheckResult = components['schemas']['CheckResult'];
type CheckSpec = components['schemas']['CheckSpec'];
type GateWaiver = components['schemas']['GateWaiver'];
type SwPackage = components['schemas']['SwPackage'];

interface Props {
  solution: Solution;
  /**
   * Name of the pinned background for the candidate line "pinned background: name · v{n}";
   * this component reads the version.
   */
  backgroundName: string | null;
  /**
   * `solution:promote`. Without it the verdict is read-only (the run button shows, locked).
   * Waiving takes the same permission (ADR-075).
   */
  canPromote: boolean;
  /** Reason the state prevents running; `null` when nothing does. */
  blockedReason: string | null;
  /** Software catalogue, to show pinned package ids by name; `null` falls back to ids. */
  swPackages: SwPackage[] | null;
  /** Called after a successful promotion; refetching the detail and list is the caller's job. */
  onPromoted: (outcome: PromoteOutcome) => void;
}

/** Checklist row state; `failed` means the run just failed and the force-approve path is open. */
type Phase = 'idle' | 'checking' | 'failed';

/** One checklist row: only the catalogue entry before a verdict, the recorded result after. */
interface Row {
  key: string;
  group: CheckSpec['group'];
  severity: CheckSpec['severity'];
  result: CheckResult | null;
}

function waiversOf(solution: Solution): GateWaiver[] {
  return Array.isArray(solution.gate_waivers) ? (solution.gate_waivers as GateWaiver[]) : [];
}

/**
 * Promotion gate panel, a tab of the solution detail. The gate is a check list (ADR-075).
 *
 * The gate is verification plus switch-over with no build step: the server's `POST /promote`
 * evaluates the checks and switches to live atomically, so running promotion is running
 * verification, and there is no way to verify ahead. Instead the panel reads the previous
 * verdict from `GET /promotion-gates` when it opens and fills the checklist with it.
 *
 * The checklist comes from the server catalogue (`GET /promotion-gate-catalog`), so new
 * checks need no screen change. Each result is one of four: passed, failed, skipped (no
 * engine or input to check with; not a green light) or waived (this solution exempted
 * the check).
 *
 * A record is a snapshot of its moment. The configuration may have changed since, so the
 * verdict time is shown along with the note that the run verifies again.
 *
 * On failure the gate record (per-check results) comes back, failed rows are marked and
 * the force-approve path opens (reason required plus a confirmation, BR-SOL-03). A single
 * failed row can also be waived, so one narrow link does not force-approve the whole gate
 * (ADR-075). Both need administrator.
 */
export default function PromotionGatePanel({
  solution,
  backgroundName,
  canPromote,
  blockedReason,
  swPackages,
  onPromoted,
}: Props) {
  const { t } = useTranslation('solution');
  const { t: tCommon } = useTranslation('common');
  const dispatch = useAppDispatch();
  const pinnedVersion = useMapVersion(solution.map_id, solution.map_version_id);
  // Target summary with human-readable values only: background "name · v" (no hash), the four
  // overlays and software names.
  const overlay = useOverlayDocument(solution.id);
  const pinnedSoftware = asStringArray(solution.sw_package_ids).map(
    (id) => swPackages?.find((p) => p.id === id)?.name ?? id,
  );
  const [phase, setPhase] = useState<Phase>('idle');
  /**
   * What the checklist shows: one verdict and when it is from, held together. Kept apart, a
   * result just run could be labelled as an old record.
   */
  const [verdict, setVerdict] = useState<{ gate: PromotionGate; historic: boolean } | null>(null);
  const gate = verdict?.gate ?? null;
  const [catalog, setCatalog] = useState<CheckSpec[]>([]);
  // This solution's waivers: start from the prop, then take the solution the server returns
  // after a waiver is written.
  const [waivers, setWaivers] = useState<GateWaiver[]>(() => waiversOf(solution));
  const [waiving, setWaiving] = useState<{ key: string; reason: string } | null>(null);
  const [reason, setReason] = useState('');
  const [ack, setAck] = useState(false);
  const [requestError, setRequestError] = useState<string | null>(null);
  // One live solution per site (background): names the current live one the switch replaces.
  const [currentLive, setCurrentLive] = useState<Solution | null>(null);

  useEffect(() => {
    setWaivers(waiversOf(solution));
  }, [solution]);

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<CheckSpec[]>('/promotion-gate-catalog')
      .then((specs) => {
        if (!cancelled) setCatalog(specs);
      })
      .catch(() => {
        /* The catalogue is only a preview before a verdict; without it the verdict record fills the rows. */
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<Solution>>(
        `/solutions${buildPageQuery({
          page: 0,
          pageSize: 1,
          filters: { map_id: solution.map_id, lifecycle: 'live' },
        })}`,
      )
      .then((paged) => {
        if (!cancelled) setCurrentLive(paged.items[0] ?? null);
      })
      .catch(() => {
        /* The replacement notice is secondary; its failure never blocks promotion. */
      });
    return () => {
      cancelled = true;
    };
  }, [solution.map_id]);

  // Previous verdict: the latest record. It never overwrites a result just run.
  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<PromotionGate>>(
        `/solutions/${solution.id}/promotion-gates${buildPageQuery({
          page: 0,
          pageSize: 1,
          sort: 'created_at:desc',
        })}`,
      )
      .then((paged) => {
        const last = paged.items[0];
        if (cancelled || !last) return;
        // The user may have run promotion while this fetch was in flight; do not overwrite that result.
        setVerdict((current) => current ?? { gate: last, historic: true });
      })
      .catch(() => {
        /* The previous verdict is secondary; without it the panel says nothing has been judged yet. */
      });
    return () => {
      cancelled = true;
    };
  }, [solution.id]);

  // Rows: the verdict record when there is one, otherwise the catalogue without results, in
  // `GATE_GROUPS` order.
  const rows: Row[] = gate
    ? gate.checks.map((c) => ({ key: c.key, group: c.group, severity: c.severity, result: c }))
    : catalog.map((s) => ({ key: s.key, group: s.group, severity: s.severity, result: null }));
  const groups = GATE_GROUPS.map((group) => ({
    group,
    rows: rows.filter((r) => r.group === group),
  })).filter((g) => g.rows.length > 0);

  const failedChecks = gate
    ? gate.checks.filter((c) => c.status === 'failed' && c.severity === 'blocking')
    : [];
  // Force approval opens only for a run that just failed: a failure in an old record may have
  // been fixed since, so the right move is to run again for a current verdict.
  const forceMode = phase === 'failed';
  const canSubmit =
    canPromote &&
    !blockedReason &&
    (phase === 'idle' || (forceMode && reason.trim().length > 0 && ack));

  const runPromote = useCallback(
    async (force: boolean) => {
      setPhase('checking');
      setRequestError(null);
      try {
        const outcome = await apiClient.post<PromoteOutcome>(
          `/solutions/${solution.id}/promote`,
          force ? { force_approved: true, force_reason: reason.trim() } : {},
        );
        setVerdict({ gate: outcome.gate, historic: false });
        if (outcome.promoted) {
          // The verdict is done, so the rows leave the checking state even after success.
          setPhase('idle');
          dispatch(notificationEnqueued(t('gate.promoted', { name: solution.name }), 'success'));
          onPromoted(outcome);
        } else {
          setPhase('failed');
        }
      } catch (error) {
        setPhase(gate ? 'failed' : 'idle');
        setRequestError(error instanceof Error ? errorText(t, error) : String(error));
      }
    },
    [solution.id, solution.name, reason, gate, dispatch, t, onPromoted],
  );

  const checkName = (key: string) => t(`gate.checks.${key}`, { defaultValue: key });

  const submitWaiver = useCallback(async () => {
    if (!waiving || waiving.reason.trim().length === 0) return;
    setRequestError(null);
    try {
      const updated = await apiClient.put<Solution>(
        `/solutions/${solution.id}/gate-waivers/${waiving.key}`,
        { reason: waiving.reason.trim() },
      );
      setWaivers(waiversOf(updated));
      dispatch(
        notificationEnqueued(t('gate.waived', { name: checkName(waiving.key) }), 'success'),
      );
      setWaiving(null);
      // The waiver changed the verdict's inputs: close the force-approve path and return to a normal
      // run. The row that just failed is now waived, so the next verdict must stand without it.
      setPhase('idle');
      setReason('');
      setAck(false);
    } catch (error) {
      setRequestError(error instanceof Error ? error.message : String(error));
    }
    // `checkName` is a pure function over `t`, so `t` is enough as a dependency.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [waiving, solution.id, dispatch, t]);

  const removeWaiver = useCallback(
    async (key: string) => {
      setRequestError(null);
      try {
        const updated = await apiClient.del<Solution>(
          `/solutions/${solution.id}/gate-waivers/${key}`,
        );
        setWaivers(waiversOf(updated));
        dispatch(notificationEnqueued(t('gate.unwaived', { name: checkName(key) }), 'success'));
        setPhase('idle');
      } catch (error) {
        setRequestError(error instanceof Error ? error.message : String(error));
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [solution.id, dispatch, t],
  );

  const checkIcon = (row: Row) => {
    if (phase === 'checking') return <CircularProgress size={18} />;
    if (!row.result) return <ScheduleIcon fontSize="small" color="disabled" />;
    switch (row.result.status) {
      case 'passed':
        return <CheckCircleOutlineIcon fontSize="small" color="success" />;
      case 'failed':
        return (
          <CancelOutlinedIcon
            fontSize="small"
            color={row.severity === 'blocking' ? 'error' : 'warning'}
          />
        );
      case 'waived':
        return <LockOpenIcon fontSize="small" color="warning" />;
      case 'skipped':
      default:
        // Skipped is a grey hourglass, not a green light (ADR-075), distinct from not yet judged (clock).
        return <HourglassEmptyIcon fontSize="small" color="disabled" />;
    }
  };

  const checkSecondary = (row: Row): string | undefined => {
    if (phase === 'checking') return t('gate.checkRunning');
    // Before a verdict the second line stays empty: one line under the checklist says nothing
    // has been judged yet, instead of every row repeating it.
    if (!row.result) return undefined;
    const { status, waiver_reason, detail_code, detail_params } = row.result;
    // A coded detail is drawn in the screen's language; `detail` is its English fallback
    // and, on checks not yet coded, the text itself (ADR-076).
    const detail = detail_code
      ? t(`server.${detail_code}`, {
          ...messageParams(detail_params),
          defaultValue: row.result.detail ?? detail_code,
        })
      : row.result.detail;
    const statusWord = t(`gate.status.${status}`);
    switch (status) {
      case 'passed':
        // A pass may say what the promotion will do, such as which fleet it runs on.
        return detail ?? t(`gate.results.${row.key}.pass`, { defaultValue: statusWord });
      case 'waived':
        // Both the failure detail and the waiver reason: what was overlooked is the record.
        return [detail, waiver_reason ? t('gate.waiverReason', { reason: waiver_reason }) : null]
          .filter(Boolean)
          .join(' · ');
      case 'skipped':
        // Older records carry a work item id (`MS-` plus digits) in the detail; replace it with
        // screen wording.
        if (!detail) return statusWord;
        return `${statusWord} — ${/MS-\d+/.test(detail) ? t('gate.skippedNoEngine') : detail}`;
      case 'failed':
      default:
        // Show the reason the server sent: information that points at what to fix, such as an
        // unreachable node's name, cannot be replaced by a summary.
        return detail ? `${statusWord} — ${detail}` : statusWord;
    }
  };

  const secondaryColor = (row: Row) => {
    if (!row.result || phase === 'checking') return 'text.secondary';
    if (row.result.status === 'failed') return row.severity === 'blocking' ? 'error' : 'warning.main';
    if (row.result.status === 'waived') return 'warning.main';
    return 'text.secondary';
  };

  const submitLabel = phase === 'checking'
    ? t('gate.checking')
    : forceMode
      ? t('gate.forceSubmit')
      : t('gate.submit');
  const isLive = solution.lifecycle === 'live';
  // Overall verdict: "not judged" while checking or without a verdict, "blocked" when a
  // blocking check failed.
  const overall: 'none' | 'blocked' | 'passed' =
    phase === 'checking' || !gate ? 'none' : failedChecks.length > 0 ? 'blocked' : 'passed';
  // Why the button cannot be pressed: permission first, then state. It is written out as text:
  // a lone disabled button carries no reason, and a tooltip must be hovered to be read.
  const submitReason = !canPromote ? t('gate.rbacCaption') : blockedReason;
  // Waivers only when not live and with permission: a live solution's gate is already history.
  const canWaive = canPromote && !isLive;

  return (
    <Stack spacing={2} useFlexGap data-testid="solution-gate-panel">
      {/* Header: the transition eyebrow plus the overall verdict chip; the detail header already shows the name. */}
      <Stack direction="row" alignItems="flex-start" spacing={1}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography variant="caption" color="text.secondary" fontWeight={600} component="div" data-testid="gate-transition">
            {/*
             * Reactivation (retired to live, ADR-020 rollback), promotion (draft to live) and already live
             * are told apart. Showing "draft -> live" on a live solution would be a lie.
             */}
            {isLive
              ? t('gate.transitionAlreadyLive')
              : solution.lifecycle === 'retired'
                ? t('gate.transitionReactivate')
                : t('gate.transitionPromote')}
          </Typography>
        </Box>
        <Chip
          variant="outlined"
          color={overall === 'blocked' ? 'error' : overall === 'passed' ? 'success' : 'default'}
          label={t(`gate.overall.${overall}`)}
          data-testid="gate-overall"
        />
      </Stack>

      {/*
       * Target summary in three fields, human-readable values only: background "name · v" (no
       * hash), the four overlays and software names.
       */}
      <Box>
        <Typography variant="subtitle2" sx={{ mb: 1 }}>
          {t('gate.summary.title')}
        </Typography>
        <Box sx={{ display: 'grid', gridTemplateColumns: { xs: '1fr', sm: 'repeat(3, minmax(0, 1fr))' }, gap: 1 }}>
          {[
            {
              label: t('gate.summary.background'),
              testId: 'gate-candidate',
              value: pinnedVersion
                ? t('gate.candidate', { name: backgroundName ?? '', version: pinnedVersion.version_no })
                : t('gate.candidateNone'),
            },
            {
              label: t('gate.summary.overlay'),
              testId: 'gate-overlay',
              value: overlay.loading
                ? t('gate.overlayLoading')
                : t('gate.overlaySummary', {
                    nodes: overlay.doc.nodes.length,
                    links: overlay.doc.links.length,
                    zones: overlay.doc.zones.length,
                    equipments: overlay.doc.equipments.length,
                  }),
            },
            {
              label: t('gate.summary.software'),
              testId: 'gate-software',
              value: pinnedSoftware.length > 0 ? t('gate.softwareSummary', { names: pinnedSoftware.join(' · ') }) : t('gate.softwareNone'),
            },
          ].map((cell) => (
            <Box key={cell.testId} sx={{ px: 1.5, py: 1, border: 1, borderColor: 'divider', borderRadius: 1, minWidth: 0 }}>
              <Typography variant="caption" color="text.secondary" component="div">
                {cell.label}
              </Typography>
              <Typography variant="body2" fontWeight={600} noWrap title={cell.value} data-testid={cell.testId}>
                {cell.value}
              </Typography>
            </Box>
          ))}
        </Box>
      </Box>

      {/*
       * Replacement notice: one live solution per background (ADR-022). When this solution is that
       * live one there is nothing to replace, so no line.
       */}
      {!isLive && (
        <Stack
          direction="row"
          spacing={1}
          alignItems="center"
          sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }}
          data-testid="gate-replace"
        >
          <SwapHorizIcon fontSize="small" color="action" />
          <Typography variant="body2" color="text.secondary">
            {currentLive ? t('gate.replaceLive', { name: currentLive.name }) : t('gate.firstLive')}
          </Typography>
        </Stack>
      )}

      <Box>
        <Typography variant="subtitle2">{t('gate.checklist')}</Typography>
        {groups.map(({ group, rows: groupRows }) => (
          <Box key={group} sx={{ mb: 0.5 }} data-testid={`gate-group-${group}`}>
            <Typography variant="caption" color="probe.textFaint" sx={{ display: 'block', mt: 0.5 }}>
              {t(`gate.groups.${group}`)}
            </Typography>
            <List dense disablePadding>
              {groupRows.map((row) => {
                const waiver = waivers.find((w) => w.key === row.key) ?? null;
                const failedNow = row.result?.status === 'failed' && row.severity === 'blocking';
                const showWaive = canWaive && failedNow && !waiver && phase !== 'checking';
                return (
                  <ListItem
                    key={row.key}
                    disableGutters
                    data-testid={`gate-check-${row.key}`}
                    secondaryAction={
                      showWaive ? (
                        <Button
                          color="warning"
                          onClick={() => setWaiving({ key: row.key, reason: '' })}
                        >
                          {t('gate.waive')}
                        </Button>
                      ) : waiver && canWaive ? (
                        <Button onClick={() => void removeWaiver(row.key)}>
                          {t('gate.unwaive')}
                        </Button>
                      ) : undefined
                    }
                  >
                    {/* The verdict glyph sits in a 36px circle; the glyph itself follows the icon map. */}
                    <ListItemIcon sx={{ minWidth: 48 }}>
                      <Box
                        sx={{
                          width: 36,
                          height: 36,
                          borderRadius: '50%',
                          bgcolor: 'probe.bgSubtle',
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                        }}
                      >
                        {checkIcon(row)}
                      </Box>
                    </ListItemIcon>
                    <ListItemText
                      primary={
                        row.severity === 'advisory' ? (
                          // A warning check shows its name plus a small grey chip, with the meaning in the tooltip,
                          // so rows do not repeat the same sentence.
                          <Stack direction="row" alignItems="center" spacing={0.75} component="span">
                            <span>{checkName(row.key)}</span>
                            <Tooltip title={t('gate.advisoryHint')}>
                              <Chip component="span" label={t('gate.advisory')} sx={{ height: 18, fontSize: fs.badge, fontWeight: 700 }} />
                            </Tooltip>
                          </Stack>
                        ) : (
                          checkName(row.key)
                        )
                      }
                      secondary={
                        // A waiver was just registered but the verdict is older: the row says it applies from the next verdict.
                        waiver && row.result?.status !== 'waived'
                          ? [checkSecondary(row), t('gate.waiverPending')].filter(Boolean).join(' · ')
                          : checkSecondary(row)
                      }
                      slotProps={{ secondary: { color: secondaryColor(row) } }}
                    />
                  </ListItem>
                );
              })}
            </List>
          </Box>
        ))}
        {/* Says when the verdict is from: the record is a snapshot and the configuration may have changed. */}
        <Typography variant="caption" color="probe.textFaint" data-testid="gate-verdict-age">
          {!verdict
            ? t('gate.neverRun')
            : verdict.historic
              ? // A live solution has no run line, so "verified again on promotion" has nowhere to
                // point; only the time is shown.
                t(isLive ? 'gate.verdictAt' : 'gate.lastVerdict', {
                  when: formatDateTime(verdict.gate.created_at),
                })
              : t('gate.justRan')}
        </Typography>
      </Box>

      {waiving && (
        <Alert
          severity="warning"
          icon={false}
          sx={{ '& .MuiAlert-message': { width: '100%' } }}
          data-testid="gate-waive-form"
        >
          <Typography variant="subtitle2">{checkName(waiving.key)}</Typography>
          <Typography variant="body2" sx={{ mb: 1.5 }}>
            {t('gate.waiveCaption')}
          </Typography>
          <TextField
            label={t('gate.waiveReason')}
            required
            multiline
            minRows={2}
            fullWidth
            value={waiving.reason}
            onChange={(e) => setWaiving({ key: waiving.key, reason: e.target.value })}
          />
          <Stack direction="row" spacing={1} sx={{ mt: 1 }}>
            <Button
              variant="contained"
              color="warning"
              disabled={waiving.reason.trim().length === 0}
              onClick={() => void submitWaiver()}
            >
              {t('gate.waiveConfirm')}
            </Button>
            <Button variant="outlined" color="inherit" onClick={() => setWaiving(null)}>
              {tCommon('action.cancel')}
            </Button>
          </Stack>
        </Alert>
      )}

      {requestError && <Alert severity="error">{requestError}</Alert>}

      {forceMode && (
        <Alert severity="warning" icon={false} sx={{ '& .MuiAlert-message': { width: '100%' } }}>
          <Typography variant="subtitle2">{t('gate.forceTitle')}</Typography>
          <Typography variant="body2" sx={{ mb: 1.5 }}>
            {t('gate.forceCaption', { count: failedChecks.length })}
          </Typography>
          <TextField
            label={t('gate.forceReason')}
            required
            multiline
            minRows={2}
            fullWidth
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            placeholder={t('gate.forceReasonPlaceholder')}
          />
          <FormControlLabel
            sx={{ mt: 0.5 }}
            control={<Checkbox checked={ack} onChange={(e) => setAck(e.target.checked)} />}
            label={t('gate.forceAck')}
          />
        </Alert>
      )}

      {/*
       * A live solution has no run line. "Visible but disabled when unusable" applies to blocked
       * actions; here the work is done. There is no way back to draft either (copy a live
       * solution to change it), and the top line already says so.
       */}
      {!isLive && (
      // Run line: a footer stuck to the bottom of the scroll area, help text on the left and the
      // button on the right, covering the scroll area's side padding.
      <Stack
        direction="row"
        spacing={1.5}
        alignItems="center"
        data-testid="gate-footer"
        sx={{
          position: 'sticky',
          bottom: 0,
          zIndex: 1,
          mx: -2.5,
          px: 2.5,
          py: 1.5,
          borderTop: 1,
          borderColor: 'divider',
          bgcolor: 'background.paper',
        }}
      >
        {/*
         * The permission or state reason shows only when blocked: left on permanently, an
         * administrator blocked by state would read it as a missing permission. Otherwise one line
         * says what this run does.
         */}
        <Typography
          variant="body2"
          color="text.secondary"
          sx={{ flex: 1, minWidth: 0 }}
          data-testid={submitReason ? 'gate-blocked-reason' : undefined}
        >
          {submitReason ?? t('gate.subtitle')}
        </Typography>
        <GateAction reason={submitReason}>
          <Button
            variant="contained"
            color={forceMode ? 'warning' : 'primary'}
            // `canSubmit` already excludes checking (`idle`, or the force conditions after a failure).
            disabled={!canSubmit}
            startIcon={
              phase === 'checking' ? (
                <CircularProgress size={16} color="inherit" />
              ) : forceMode ? (
                <LockOpenIcon fontSize="small" />
              ) : undefined
            }
            onClick={() => void runPromote(forceMode)}
          >
            {submitLabel}
          </Button>
        </GateAction>
      </Stack>
      )}
    </Stack>
  );
}

/** A locked button carries its reason in a tooltip, like the detail header's `HeaderAction`. */
function GateAction({
  reason,
  children,
}: {
  reason: string | null;
  children: ReactElement;
}) {
  if (!reason) return children;
  return (
    <Tooltip title={reason} placement="bottom">
      <span style={{ display: 'inline-flex' }}>{children}</span>
    </Tooltip>
  );
}
