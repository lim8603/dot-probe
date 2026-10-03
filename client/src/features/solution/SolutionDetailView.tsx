import { useCallback, useEffect, useMemo, useRef, useState, type FormEventHandler, type ReactElement } from 'react';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Chip,
  CircularProgress,
  Link,
  Menu,
  MenuItem,
  Stack,
  Tab,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Tabs,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { Add as AddIcon, ArrowBack as ArrowBackIcon, Edit as EditIcon, Lock as LockOutlinedIcon, PlayArrow as PlayArrowIcon, Stop as StopIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { errorText } from '../master/refusalText';
import { useNavigate, useParams } from 'react-router-dom';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../../features/ui/uiSlice';
import { apiClient, type ApiResponse } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { ApiError } from '../../api/types';
import { type components } from '../../api/types';
import { asStringArray } from '../master/capabilityList';
import { narrowByOrganization } from '../master/organizationScope';
import { usePermission } from '../auth/usePermission';
import PromotionGatePanel from './PromotionGatePanel';
import VersionLineagePanel from './VersionLineagePanel';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { StopSolutionDialog, StoppingBand, type StopMode } from './SolutionStop';
import { isRunning, lifecycleChip, robotCountOf, shortHash, stateLabelKey } from './solutionMeta';
import EditToggleBar from '../../components/master/EditToggleBar';
import { formatDate, formatDateTime } from '../../lib/dateFormat';
import { useOrganizationLabel, useOrganizations } from '../master/useOrganizations';
import { RunModeSegment, SimulatorSelect } from './RunModeFields';
import { type SwInstanceRow, runModeOf, simulatorName, useSimulatorCandidates } from './runMode';
import FleetCard from './FleetCard';
import { fleetSummary, isChoiceRefusal, servingText, useFleetChoiceData, type fleetBody } from './fleetChoice';
import { downloadBlob, fileNameSafe } from '../../components/master/downloadFile';
import { originLabel } from '../../components/master/versionRows';
import { originOf } from '../master/mapVersionJobs';

const SHEET_FORMATS = ['json', 'csv', 'xlsx'] as const;
type SheetFormat = (typeof SHEET_FORMATS)[number];

/**
 * One header action. With `reason` it explains itself in a tooltip: a locked button's reason
 * belongs where the button is. MUI Tooltip gets no events from a disabled button, so it is
 * wrapped in a `span`. `asHint` is a secondary explanation on an enabled button.
 */
function HeaderAction({ reason, asHint, children }: { reason: string | null; asHint?: boolean; children: ReactElement }) {
  if (!reason) return children;
  return (
    <Tooltip title={reason} placement="bottom" describeChild={asHint}>
      <span style={{ display: 'inline-flex' }}>{children}</span>
    </Tooltip>
  );
}
import { useMapVersion, useMapVersions } from './useMapVersions';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { type Protocol } from '../master/useProtocols';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';

type Solution = components['schemas']['Solution'];
type UpdateSolution = components['schemas']['UpdateSolution'];
type BackgroundMap = components['schemas']['Map'];
type SwPackage = components['schemas']['SwPackage'];
type RobotModel = components['schemas']['RobotModel'];
type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type JobTemplate = components['schemas']['JobTemplate'];
type Payload = components['schemas']['Payload'];
type RobotUnit = components['schemas']['RobotInstance'];
type AuditEntry = components['schemas']['AuditEntry'];

/**
 * Detail tabs. The promotion gate lives here, so whether the solution can go live is visible
 * without opening anything.
 */
type TabKey = 'composition' | 'robots' | 'policies' | 'gate' | 'history';

/**
 * Robot assignment row: one model plus the ids of its robot instances. The same shape for
 * draft and live and for either run mode (ADR-073: simulated and real robots differ only in
 * their connection address).
 */
interface AssignmentRow {
  model_id: string;
  instances: string[];
}

/**
 * Draft of the edit toggle: every value edited inside the cards. It survives tab switches, and
 * Save sends it in one go. The policy is held as typed text and parsed as JSON on save.
 */
interface EditDraft {
  sim_order_sw_instance_id: string;
  sim_robot_sw_instance_id: string;
  sw_package_ids: string[];
  work_instruction_ids: string[];
  job_template_ids: string[];
  payload_ids: string[];
  robot_assignments: AssignmentRow[];
  policy: string;
}

function draftOf(solution: Solution): EditDraft {
  return {
    sim_order_sw_instance_id: solution.sim_order_sw_instance_id ?? '',
    sim_robot_sw_instance_id: solution.sim_robot_sw_instance_id ?? '',
    sw_package_ids: asStringArray(solution.sw_package_ids),
    work_instruction_ids: asStringArray(solution.work_instruction_ids),
    job_template_ids: asStringArray(solution.job_template_ids),
    payload_ids: asStringArray(solution.payload_ids),
    robot_assignments: parseAssignments(solution.robot_assignments),
    policy: JSON.stringify(solution.policy_json ?? {}, null, 2),
  };
}

function parseAssignments(value: unknown): AssignmentRow[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (typeof item !== 'object' || item === null) return [];
    const row = item as Record<string, unknown>;
    if (typeof row.model_id !== 'string' || !Array.isArray(row.instances)) return [];
    return [
      {
        model_id: row.model_id,
        instances: row.instances.filter((v): v is string => typeof v === 'string'),
      },
    ];
  });
}

/**
 * Solution detail with a tabbed layout.
 *
 * Header: name, promotion axis badge, run axis chip (live only) and the edit toggle; then a
 * row of actions; then attributes. Tabs: composition, robots, policies, promotion gate and
 * history.
 *
 * Lifecycle rules: a draft is editable and goes live through the gate tab. A live solution
 * has operating actions and a locked definition (copy it to change it), except robot
 * assignments. A retired one is read-only and can be reactivated through the gate (rollback
 * is re-promotion). "Update background" (an explicit repin) is draft-only, because a live
 * solution is immutable (ADR-020).
 */
export default function SolutionDetailView({ onChanged }: { onChanged?: () => void }) {
  const { id = '' } = useParams();
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const navigate = useNavigate();
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  // Start and stop are operating actions, open to manager even without edit rights, matching
  // the server's `require_solution_operate`.
  const canOperate = usePermission('solution:operate');
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const canPromote = usePermission('solution:promote');

  const [solution, setSolution] = useState<Solution | null>(null);
  const [etag, setEtag] = useState<string | null>(null);
  const [map, setMap] = useState<BackgroundMap | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  /**
   * The chosen tab, together with which solution it was chosen for. A copy moves to the new
   * solution's URL while staying on this screen (`/solutions/:id`), so a bare tab choice would
   * open another solution on the previous one's tab. It is masked during render rather than
   * reset in an effect, avoiding set-state-in-effect.
   */
  const [tabPick, setTabPick] = useState<{ id: string; tab: TabKey }>({ id, tab: 'composition' });
  const tab: TabKey = tabPick.id === id ? tabPick.tab : 'composition';
  const setTab = useCallback((next: TabKey) => setTabPick({ id, tab: next }), [id]);
  const [busy, setBusy] = useState(false);

  const [lineageOpen, setLineageOpen] = useState(false);
  const [repinOpen, setRepinOpen] = useState(false);
  const [stopOpen, setStopOpen] = useState(false);
  const [sheetAnchor, setSheetAnchor] = useState<HTMLElement | null>(null);
  const [sheetBusy, setSheetBusy] = useState(false);
  // Edit draft, together with which solution it belongs to, like the tab choice, so a copy's
  // new URL never shows another solution's draft.
  const [edit, setEdit] = useState<{ id: string; draft: EditDraft; policyError: string | null } | null>(null);
  const draft = edit?.id === id ? edit.draft : null;
  const policyError = edit?.id === id ? edit.policyError : null;
  const patchDraft = useCallback(
    (patch: Partial<EditDraft>) =>
      setEdit((prev) => (prev ? { ...prev, draft: { ...prev.draft, ...patch }, policyError: null } : prev)),
    [],
  );

  // Integration reference sheet, drafts included: the server bytes are saved as a file named
  // after the solution.
  const exportSheet = useCallback(
    async (format: SheetFormat) => {
      if (!solution) return;
      setSheetAnchor(null);
      setSheetBusy(true);
      try {
        const blob = await apiClient.getBlob(
          `/solutions/${solution.id}/reference-sheet?format=${format}`,
        );
        downloadBlob(`reference-sheet-${fileNameSafe(solution.name)}.${format}`, blob);
      } catch (e) {
        dispatch(
          notificationEnqueued(e instanceof ApiError ? e.message : t('detail.referenceSheetFailed'), 'error'),
        );
      } finally {
        setSheetBusy(false);
      }
    },
    [solution, dispatch, t],
  );

  const toast = useCallback(
    (message: string, severity: 'success' | 'error' | 'warning') =>
      dispatch(notificationEnqueued(message, severity)),
    [dispatch],
  );

  // After a route change (e.g. copy, then the new detail) a late response for the old id must
  // not overwrite the new screen, so `load` applies state only while the id it started with
  // is still current.
  const idRef = useRef(id);
  useEffect(() => {
    idRef.current = id;
  }, [id]);

  const load = useCallback(async () => {
    try {
      const { data, etag: nextEtag } = await apiClient.getWithMeta<Solution>(`/solutions/${id}`);
      if (idRef.current !== id) return null;
      setSolution(data);
      setEtag(nextEtag);
      setLoadError(null);
      return data;
    } catch (error) {
      if (idRef.current === id) {
        setLoadError(error instanceof Error ? error.message : String(error));
      }
      return null;
    }
  }, [id]);

  useEffect(() => {
    void load().then((data) => {
      if (!data) return;
      void apiClient
        .get<BackgroundMap>(`/maps/${data.map_id}`)
        .then(setMap)
        .catch(() => {
          /* The background name is secondary; the hash alone is enough. */
        });
    });
  }, [load]);

  // Tab dictionaries load on the tab's first activation and are reused for the life of the
  // detail, not refetched on every tab remount. A failure stays `null` so re-entering the tab
  // retries, instead of one failure freezing an empty dictionary for the session. Robot
  // models belong to the robots tab only and are never fetched unless it is visited.
  const [swPackages, setSwPackages] = useState<SwPackage[] | null>(null);
  // Protocol dictionary: the protocol pins row reads ids as names (ADR-063). Same lifetime as
  // the software dictionary.
  const [protocols, setProtocols] = useState<Protocol[] | null>(null);
  // The two declaration dictionaries: the composition tab reads ids as names, and for a draft
  // they are the pick candidates. Same lifetime and retry as the protocol dictionary.
  const [workInstructions, setWorkInstructions] = useState<WorkInstructionPack[] | null>(null);
  const [jobTemplates, setJobTemplates] = useState<JobTemplate[] | null>(null);
  // Payload declaration dictionary; same lifetime and retry.
  const [payloads, setPayloads] = useState<Payload[] | null>(null);
  const [models, setModels] = useState<RobotModel[] | null>(null);
  useEffect(() => {
    // Used by the composition tab and by the gate tab (software names in the target summary).
    if ((tab !== 'composition' && tab !== 'gate') || swPackages !== null) return;
    let cancelled = false;
    void fetchAllPages<SwPackage>('/sw-packages')
      .then((rows) => {
        if (!cancelled) setSwPackages(rows);
      })
      .catch(() => {
        /* On failure show ids only; re-entering the tab retries. */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, swPackages]);
  useEffect(() => {
    if (tab !== 'composition' || protocols !== null) return;
    let cancelled = false;
    void fetchAllPages<Protocol>('/protocols')
      .then((rows) => {
        if (!cancelled) setProtocols(rows);
      })
      .catch(() => {
        /* On failure show ids only; re-entering the tab retries. */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, protocols]);
  useEffect(() => {
    if (tab !== 'composition' || workInstructions !== null) return;
    let cancelled = false;
    void fetchAllPages<WorkInstructionPack>('/work-instructions')
      .then((rows) => {
        if (!cancelled) setWorkInstructions(rows);
      })
      .catch(() => {
        /* On failure show ids only; re-entering the tab retries. */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, workInstructions]);
  useEffect(() => {
    if (tab !== 'composition' || jobTemplates !== null) return;
    let cancelled = false;
    void fetchAllPages<JobTemplate>('/job-templates')
      .then((rows) => {
        if (!cancelled) setJobTemplates(rows);
      })
      .catch(() => {
        /* On failure show ids only; re-entering the tab retries. */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, jobTemplates]);
  useEffect(() => {
    if (tab !== 'composition' || payloads !== null) return;
    let cancelled = false;
    void fetchAllPages<Payload>('/payloads')
      .then((rows) => {
        if (!cancelled) setPayloads(rows);
      })
      .catch(() => {
        /* On failure show ids only; re-entering the tab retries. */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, payloads]);
  useEffect(() => {
    if (tab !== 'robots' || models !== null) return;
    let cancelled = false;
    void fetchAllPages<RobotModel>('/robot-models')
      .then((rows) => {
        if (!cancelled) setModels(rows);
      })
      .catch(() => {
        /* On failure show ids only; re-entering the tab retries. */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, models]);
  // Robot instances to assign; robots tab only, same lifetime as the model dictionary (ADR-073).
  const [units, setUnits] = useState<RobotUnit[] | null>(null);
  useEffect(() => {
    if (tab !== 'robots' || units !== null) return;
    let cancelled = false;
    void fetchAllPages<RobotUnit>('/robot-instances', { sort: 'serial_number:asc' })
      .then((rows) => {
        if (!cancelled) setUnits(rows);
      })
      .catch(() => {
        /* On failure show ids only; re-entering the tab retries. */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, units]);

  /**
   * Shared wrapper for server actions; returns whether it succeeded.
   * 412 (optimistic lock conflict) raises a warning toast, anything else an error toast.
   * `sync` states how to resync after success:
   * - 'apply'  = take the updated entity and ETag the action returned, with no refetch; for
   *              put/postWithMeta calls whose response carries an ETag (transitions do too).
   * - 'reload' = refetch (default).
   * - 'none'   = the action leaves the screen (copy, then the new detail), so no refetch.
   * On failure it refetches regardless of mode, resyncing state and ETag so a retry does not
   * chain into further 412s.
   */
  const act = useCallback(
    async (
      action: () => Promise<ApiResponse<Solution> | void>,
      successMessage: string,
      sync: 'apply' | 'reload' | 'none' = 'reload',
      /** Shows a failure in place instead of a toast; returns whether it did. */
      shown?: (error: unknown) => boolean,
    ): Promise<boolean> => {
      setBusy(true);
      try {
        const result = await action();
        if (sync === 'apply' && result && result.etag && idRef.current === id) {
          setSolution(result.data);
          setEtag(result.etag);
        } else if (sync !== 'none') {
          await load();
        }
        toast(successMessage, 'success');
        // The list row shows the same facts (status chip, background version, robot count), so tell the list.
        onChanged?.();
        return true;
      } catch (error) {
        if (error instanceof ApiError && error.status === 412) {
          toast(tc('crud.conflictTitle'), 'warning');
        } else if (!shown?.(error)) {
          toast(error instanceof Error ? errorText(t, error) : String(error), 'error');
        }
        await load();
        return false;
      } finally {
        setBusy(false);
      }
    },
    [toast, t, tc, load, id, onChanged],
  );

  /** Saves the definition (whole-row PUT); the only place that handles the ETag and `updateBody`. */
  const saveDefinition = useCallback(
    (patch: Partial<UpdateSolution>, successMessage: string): Promise<boolean> => {
      const current = solution;
      if (!current) return Promise.resolve(false);
      return act(
        () =>
          apiClient.putWithMeta<Solution>(
            `/solutions/${current.id}`,
            updateBody(current, patch),
            etag ? { ifMatch: etag } : undefined,
          ),
        successMessage,
        'apply',
      );
    },
    [act, solution, etag],
  );

  // Simulator candidates are read once and shared by two tabs. The robots tab only displays
  // the names; choosing them belongs to the composition tab with the run mode.
  const simulators = useSimulatorCandidates();
  const fleetData = useFleetChoiceData(true);
  /** A start refused because another solution runs on the same fleet, as a band under the header. */
  const [servingBand, setServingBand] = useState<string | null>(null);

  /** Saves robot assignments through the dedicated endpoint shared by draft and live. */
  const saveAssignments = useCallback(
    (rows: AssignmentRow[], successMessage: string): Promise<boolean> => {
      const current = solution;
      if (!current) return Promise.resolve(false);
      return act(
        () =>
          apiClient.putWithMeta<Solution>(
            `/solutions/${current.id}/robot-assignments`,
            { robot_assignments: rows },
            etag ? { ifMatch: etag } : undefined,
          ),
        successMessage,
        'apply',
      );
    },
    [act, solution, etag],
  );

  const dirty = useMemo(
    () => (solution && draft ? JSON.stringify(draft) !== JSON.stringify(draftOf(solution)) : false),
    [solution, draft],
  );

  // While its fleet ends the work, the solution is read again every few seconds: the band's elapsed
  // time moves and the band leaves the moment the fleet lets go.
  const stoppingNow = solution?.state === 'Stopping';
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!stoppingNow) return undefined;
    const timer = setInterval(() => {
      setNow(Date.now());
      void load();
    }, 5_000);
    return () => clearInterval(timer);
  }, [stoppingNow, load]);

  if (loadError) {
    return (
      <Box sx={{ p: 2 }}>
        <Alert severity="error">{loadError}</Alert>
        <Button startIcon={<ArrowBackIcon />} onClick={() => void navigate('/solutions')} sx={{ mt: 2 }}>
          {t('detail.backToList')}
        </Button>
      </Box>
    );
  }
  if (!solution) {
    return (
      <Box sx={{ p: 4, display: 'flex', justifyContent: 'center' }}>
        <CircularProgress />
      </Box>
    );
  }

  const lifecycle = solution.lifecycle;
  const isDraft = lifecycle === 'draft';
  const isLive = lifecycle === 'live';
  const isRetired = lifecycle === 'retired';
  const running = isRunning(solution.state);
  // Its fleet is still ending the work the solution started (PROP-003 D5).
  const stopping = solution.state === 'Stopping';
  const chip = lifecycleChip(lifecycle);

  // Transition responses carry an ETag too, so they apply directly without a refetch. If-Match
  // is checked atomically in the server's transition predicate.
  // Stopping first asks how the fleet lets go (PROP-003 D5); starting goes at once.
  const stopWith = (mode: StopMode) =>
    act(
      () =>
        apiClient.postWithMeta<Solution>(
          `/solutions/${solution.id}/stop`,
          { mode },
          etag ? { ifMatch: etag } : undefined,
        ),
      t('detail.stopped'),
      'apply',
    );
  const confirmStop = () =>
    act(
      () =>
        apiClient.postWithMeta<Solution>(
          `/solutions/${solution.id}/confirm-stop`,
          undefined,
          etag ? { ifMatch: etag } : undefined,
        ),
      t('detail.stoppingBand.confirmed'),
      'apply',
    );
  const startStop = running
    ? () => setStopOpen(true)
    : () => {
        setServingBand(null);
        void act(
          () =>
            apiClient.postWithMeta<Solution>(
              `/solutions/${solution.id}/start`,
              undefined,
              etag ? { ifMatch: etag } : undefined,
            ),
          t('detail.started'),
          'apply',
          (error) => {
            const text = servingText(t, error, fleetData);
            setServingBand(text);
            return text !== null;
          },
        );
      };

  /**
   * "Change fleet" (`PUT /solutions/{id}/fleet`): a refusal of the choice goes back to the dialog's
   * fields; anything else is toasted. Reloads after a save for the active install, which only
   * the detail read carries.
   */
  const saveFleet = async (body: ReturnType<typeof fleetBody>): Promise<unknown> => {
    let refused: unknown;
    await act(
      () => apiClient.putWithMeta<Solution>(`/solutions/${solution.id}/fleet`, body, etag ? { ifMatch: etag } : undefined),
      t('solutions.fleet.changed'),
      'reload',
      (error) => {
        refused = error;
        return isChoiceRefusal(error);
      },
    );
    return refused;
  };

  const cloneSolution = () =>
    void act(
      async () => {
        const copy = await apiClient.post<Solution>(`/solutions/${solution.id}/clone`, {
          name: t('detail.cloneName', { name: solution.name }),
        });
        void navigate(`/solutions/${copy.id}`);
      },
      t('detail.cloned'),
      'none',
    );

  // Edit: a draft edits its whole definition, a live solution only its robot assignments (ADR-020;
  // assignments have a dedicated endpoint that works for live too).
  const editing = draft !== null;
  const editLocked = !canWrite
    ? null
    : isDraft
      ? null
      : isLive
        ? tab === 'robots'
          ? null
          : t('detail.reasons.liveEdit')
        : t('detail.reasons.notDraft');
  const startEdit = () => setEdit({ id, draft: draftOf(solution), policyError: null });
  const cancelEdit = () => setEdit(null);
  const saveEdit = async () => {
    if (!draft) return;
    if (!isDraft) {
      if (await saveAssignments(draft.robot_assignments, t('detail.saved'))) setEdit(null);
      return;
    }
    let policy: unknown;
    try {
      policy = JSON.parse(draft.policy) as unknown;
    } catch {
      // An invalid policy is reported on its own tab, even when Save was pressed on another.
      setEdit({ id, draft, policyError: t('detail.policies.invalidJson') });
      setTab('policies');
      return;
    }
    const ok = await saveDefinition(
      {
        sim_order_sw_instance_id: draft.sim_order_sw_instance_id || null,
        sim_robot_sw_instance_id: draft.sim_robot_sw_instance_id || null,
        sw_package_ids: draft.sw_package_ids,
        work_instruction_ids: draft.work_instruction_ids,
        job_template_ids: draft.job_template_ids,
        payload_ids: draft.payload_ids,
        robot_assignments: draft.robot_assignments,
        policy_json: policy,
      },
      t('detail.saved'),
    );
    if (ok) setEdit(null);
  };
  // While editing, buttons that leave the screen or write the definition separately are locked,
  // so the draft never vanishes silently.
  const editingReason = editing ? t('detail.reasons.editing') : null;
  const fleetLocked = isRetired
    ? t('solutions.fleet.changeBlocked.retired')
    : stopping
      ? t('solutions.fleet.changeBlocked.stopping')
      : running
        ? t('solutions.fleet.changeBlocked.running')
        : editing
          ? t('solutions.fleet.changeBlocked.editing')
          : null;
  const stateKey = stateLabelKey(solution.state);

  return (
    <Stack sx={{ flex: 1, minHeight: 0 }}>
      {/*
       * Header: row one is name, chips and Edit; row two is actions (always one line, so the tab row
       * never jumps); row three is attributes.
       */}
      <Box sx={{ px: 2.5, pt: 2.25, pb: 2, flex: 'none' }}>
        {/* Row one has a fixed height for the Edit button, so rows below do not jump when it hides during editing. */}
        <Stack direction="row" spacing={2} alignItems="center" sx={{ minHeight: 36 }}>
          <Stack direction="row" alignItems="center" useFlexGap sx={{ flex: 1, minWidth: 0, flexWrap: 'wrap', columnGap: 1.25, rowGap: 0.5 }}>
            {/* No back button: the list is right beside the detail. */}
            <Typography variant="h5" component="h2" noWrap sx={{ maxWidth: '100%' }}>
              {solution.name}
            </Typography>
            <Chip
              label={t(`solutions.lifecycle.${lifecycle}`, { defaultValue: lifecycle })}
              color={chip.color}
              variant={chip.variant}
              data-testid="solution-lifecycle-chip"
            />
            {isLive && (
              <Chip
                color={running ? 'success' : 'default'}
                variant="outlined"
                label={stateKey ? t(stateKey) : solution.state}
                data-testid="solution-state-chip"
              />
            )}
            {editing && (
              <Chip
                color="warning"
                variant="outlined"
                label={tc('detail.editing')}
                data-testid="detail-editing"
                sx={{ height: 22, fontSize: fs.tag, fontWeight: 700 }}
              />
            )}
          </Stack>
          {canWrite && !editing && (
            <HeaderAction reason={editLocked}>
              <Button
                variant="outlined"
                color="inherit"
                startIcon={<EditIcon />}
                disabled={busy || editLocked !== null}
                onClick={startEdit}
                data-testid="detail-edit"
              >
                {tc('action.edit')}
              </Button>
            </HeaderAction>
          )}
        </Stack>
        {/*
         * Actions are hidden without the permission, and shown locked with the reason in a tooltip
         * when the state prevents them. Promotion is not in the header: the gate tab holds the
         * checklist and the run together.
         */}
        <Stack direction="row" spacing={1} sx={{ mt: 1.5, flexWrap: 'nowrap', overflowX: 'auto' }}>
          {canOperate && (
            <HeaderAction
              reason={
                isRetired ? t('detail.reasons.retired') : stopping ? t('detail.reasons.stopping') : editingReason
              }
            >
              {/* Start is filled, stop is a grey outline, as in the order simulation. */}
              <Button
                variant={running ? 'outlined' : 'contained'}
                color={running ? 'inherit' : 'primary'}
                startIcon={running ? <StopIcon /> : <PlayArrowIcon />}
                disabled={busy || isRetired || editing || stopping}
                onClick={startStop}
                sx={{ flex: 'none' }}
              >
                {running ? t('detail.stop') : t('detail.start')}
              </Button>
            </HeaderAction>
          )}
          {canWrite && (
            <HeaderAction reason={isDraft ? editingReason : t('detail.reasons.notDraft')}>
              <Button
                variant="outlined"
                color="inherit"
                disabled={busy || !isDraft || editing}
                onClick={() => void navigate(`/solutions/${solution.id}/layout`)}
                sx={{ flex: 'none' }}
              >
                {t('detail.editLayout')}
              </Button>
            </HeaderAction>
          )}
          {canWrite && (
            <HeaderAction reason={isDraft ? editingReason : t('detail.reasons.notDraft')}>
              <Button
                variant="outlined"
                color="inherit"
                disabled={busy || !isDraft || editing}
                onClick={() => setRepinOpen(true)}
                sx={{ flex: 'none' }}
              >
                {t('detail.updateBackground')}
              </Button>
            </HeaderAction>
          )}
          {canWrite && (
            <HeaderAction reason={editingReason}>
              <Button variant="outlined" color="inherit" disabled={busy || editing} onClick={cloneSolution} sx={{ flex: 'none' }}>
                {t('detail.clone')}
              </Button>
            </HeaderAction>
          )}
          {/*
           * The reference sheet is available in every lifecycle; for a draft the sheet header says it
           * is pre-promotion.
           */}
          <HeaderAction reason={isDraft ? t('detail.referenceSheetHint') : null} asHint>
            <Button
              variant="outlined"
              color="inherit"
              disabled={sheetBusy}
              data-testid="solution-reference-sheet"
              onClick={(e) => setSheetAnchor(e.currentTarget)}
              sx={{ flex: 'none' }}
            >
              {t('detail.referenceSheet')}
            </Button>
          </HeaderAction>
          <Menu anchorEl={sheetAnchor} open={sheetAnchor !== null} onClose={() => setSheetAnchor(null)}>
            {SHEET_FORMATS.map((format) => (
              <MenuItem key={format} onClick={() => void exportSheet(format)}>
                {t(`detail.referenceSheetFormats.${format}`)}
              </MenuItem>
            ))}
          </Menu>
        </Stack>
        {/*
         * Attribute row. Permission hints are not always on screen; the page help carries them. The
         * background pin is the composition tab's first row. There is no "last gate" field, since
         * no contract carries the gate result here.
         */}
        <Stack direction="row" spacing={3} flexWrap="wrap" useFlexGap sx={{ mt: 1.75 }} data-testid="solution-attributes">
          {[
            { key: 'organization', label: t('detail.attrs.organization'), value: orgLabel(solution.organization_id ?? null) },
            {
              // Run mode: what this solution starts (ADR-070). The composition tab holds the two simulators.
              key: 'runMode',
              label: t('detail.attrs.runMode'),
              value: t(`solutions.runMode.${runModeOf(solution.environment_profile)}`),
              testId: 'solution-run-mode-attr',
            },
            // The fleet it runs on; the composition tab's fleet card holds the installs (ADR-082).
            { key: 'fleet', label: t('solutions.fleet.title'), value: fleetSummary(t, solution, fleetData), testId: 'solution-fleet-attr' },
            { key: 'robots', label: t('detail.attrs.robots'), value: t('detail.attrs.robotsValue', { count: robotCountOf(solution.robot_assignments) }) },
            { key: 'updatedAt', label: t('detail.attrs.updatedAt'), value: formatDateTime(solution.updated_at) },
          ].map((attr) => (
            <Box key={attr.key}>
              <Typography variant="caption" color="text.secondary" component="div">
                {attr.label}
              </Typography>
              <Typography variant="body2" fontWeight={600} data-testid={attr.testId}>
                {attr.value}
              </Typography>
            </Box>
          ))}
        </Stack>
        {servingBand && (
          <Alert severity="warning" onClose={() => setServingBand(null)} sx={{ mt: 1.5 }} data-testid="solution-fleet-serving">
            {servingBand}
          </Alert>
        )}
        {stopping && (
          <StoppingBand
            solutionName={solution.name}
            since={solution.updated_at}
            now={now}
            onConfirmStop={confirmStop}
          />
        )}
        {stopOpen && <StopSolutionDialog live={isLive} onClose={() => setStopOpen(false)} onStop={stopWith} />}
      </Box>

      {/*
       * Tabs: header and tabs stay put and only the body scrolls (the save bar sits outside, the
       * gate's run line sticks to the bottom).
       */}
      <Tabs value={tab} onChange={(_, value: TabKey) => setTab(value)} sx={{ borderBottom: 1, borderColor: 'divider', px: 1.25, flex: 'none' }}>
        <Tab value="composition" label={t('detail.tabs.composition')} />
        <Tab value="robots" label={t('detail.tabs.robots')} />
        <Tab value="policies" label={t('detail.tabs.policies')} />
        <Tab value="history" label={t('detail.tabs.history')} />
        <Tab value="gate" label={t('detail.tabs.gate')} />
      </Tabs>
      <Box
        className={editing ? 'probe-form' : undefined}
        sx={{ flex: 1, minHeight: 0, overflowY: 'auto', px: 2.5, pt: 2, pb: tab === 'gate' ? 0 : 2.5 }}
      >
        {tab === 'composition' && (
          <CompositionTab
            solution={solution}
            draft={isDraft ? draft : null}
            patchDraft={patchDraft}
            map={map}
            swPackages={swPackages ?? []}
            protocols={protocols ?? []}
            workInstructions={workInstructions ?? []}
            jobTemplates={jobTemplates ?? []}
            payloads={payloads ?? []}
            busy={busy}
            simulators={simulators}
            onOpenLineage={() => setLineageOpen(true)}
          />
        )}
        {tab === 'composition' && (
          <FleetCard
            solution={solution}
            data={fleetData}
            lockedReason={canWrite ? fleetLocked : undefined}
            onSave={canWrite ? saveFleet : undefined}
          />
        )}
        {tab === 'robots' && (
          <RobotsTab
            solution={solution}
            models={models ?? []}
            units={units ?? []}
            rows={draft ? draft.robot_assignments : parseAssignments(solution.robot_assignments)}
            onRowsChange={draft ? (rows) => patchDraft({ robot_assignments: rows }) : null}
            busy={busy}
            simulators={simulators}
          />
        )}
        {tab === 'policies' && (
          <PoliciesTab
            solution={solution}
            policy={isDraft && draft ? draft.policy : null}
            error={policyError}
            onPolicyChange={(policy) => patchDraft({ policy })}
          />
        )}
        {/*
         * The gate is readable without the permission: whether it can go live is something a manager
         * needs to know too. Only the run button is gated.
         */}
        {tab === 'gate' && (
          <PromotionGatePanel
            solution={solution}
            backgroundName={map?.name ?? null}
            swPackages={swPackages}
            canPromote={canPromote}
            blockedReason={
              editing
                ? t('detail.reasons.editing')
                : running
                  ? t('detail.reasons.running')
                  : !isDraft && !isRetired
                    ? t('detail.reasons.notDraft')
                    : null
            }
            onPromoted={() => {
              void load();
              onChanged?.();
            }}
          />
        )}
        {tab === 'history' && <HistoryTab solutionId={solution.id} version={solution.version} />}
      </Box>
      {editing && (
        <EditToggleBar
          onCancel={cancelEdit}
          onSave={() => void saveEdit()}
          saving={busy}
          saveDisabled={!dirty}
          note={isLive ? t('detail.liveEditNote') : undefined}
        />
      )}

      {/*
       * Mounted only while open, so the dialog state resets on every open (remount instead of
       * set-state-in-effect).
       */}
      {lineageOpen && (
        <VersionLineagePanel
          map={map}
          pinnedHash={solution.world_pack_hash ?? null}
          open
          onClose={() => setLineageOpen(false)}
        />
      )}
      {repinOpen && (
        <RepinDialog
          solution={solution}
          mapName={map?.name ?? null}
          open
          onClose={() => setRepinOpen(false)}
          saveDefinition={saveDefinition}
        />
      )}
    </Stack>
  );
}

type SaveDefinitionFn = (
  patch: Partial<UpdateSolution>,
  successMessage: string,
) => Promise<boolean>;

/**
 * Body for a whole-definition update: the server's `UpdateSolution` replaces the whole row,
 * so current values are carried over.
 */
function updateBody(solution: Solution, patch: Partial<UpdateSolution>): UpdateSolution {
  return {
    name: solution.name,
    robot_assignments: solution.robot_assignments,
    policy_json: solution.policy_json,
    sw_package_ids: solution.sw_package_ids,
    // The server overwrites these columns as sent, so leaving one out erases it; only
    // `map_version_id` is protected by `COALESCE`.
    organization_id: solution.organization_id,
    sim_order_sw_instance_id: solution.sim_order_sw_instance_id,
    sim_robot_sw_instance_id: solution.sim_robot_sw_instance_id,
    work_instruction_ids: solution.work_instruction_ids,
    job_template_ids: solution.job_template_ids,
    payload_ids: solution.payload_ids,
    ...patch,
  };
}

// ── Composition tab: the Run Bundle pin manifest ──

/**
 * `solutions.protocol_pins`: `[{ protocol_id, version }]` written by the server on
 * promotion; malformed entries are dropped.
 */
function parseProtocolPins(value: unknown): Array<{ protocol_id: string; version: number }> {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (!item || typeof item !== 'object') return [];
    const pin = item as Record<string, unknown>;
    return typeof pin.protocol_id === 'string' && typeof pin.version === 'number'
      ? [{ protocol_id: pin.protocol_id, version: pin.version }]
      : [];
  });
}

/** `{ <idKey>, version }` pin array; malformed entries are dropped, as for protocol pins. */
function parseMasterPins(value: unknown, idKey: string): Array<{ id: string; version: number }> {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (!item || typeof item !== 'object') return [];
    const pin = item as Record<string, unknown>;
    const id = pin[idKey];
    return typeof id === 'string' && typeof pin.version === 'number' ? [{ id, version: pin.version }] : [];
  });
}

/**
 * One master-data declaration row; work instructions and job templates share the shape.
 *
 * A draft edits the declaration; live and retired solutions read the pins promotion froze,
 * as `name@v{n}`. The same rule as the protocol pins row but anchored elsewhere: protocols
 * are referenced by the overlay, so there is nothing to edit here, while these two are held
 * by the solution itself.
 */
function MasterDeclarationRow({
  lifecycle,
  declaredIds,
  pins,
  options,
  editable,
  busy,
  onChange,
  testId,
}: {
  lifecycle: string;
  declaredIds: string[];
  /**
   * Pins frozen by promotion. `null` for master data without versions (payloads); a live
   * solution then reads the declaration as is.
   */
  pins: Array<{ id: string; version: number }> | null;
  options: Array<{ id: string; name: string }>;
  editable: boolean;
  busy: boolean;
  onChange: (next: string[]) => void;
  testId: string;
}) {
  const { t } = useTranslation('solution');
  const nameOf = (id: string) => options.find((o) => o.id === id)?.name ?? shortHash(id);

  if (lifecycle !== 'draft' && pins === null) {
    return (
      <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-testid={`${testId}-pinned`}>
        {declaredIds.length === 0 && (
          <Typography variant="body2" color="probe.textFaint">
            {t('detail.manifest.noDeclaration')}
          </Typography>
        )}
        {declaredIds.map((id) => (
          <Chip key={id} variant="outlined" label={nameOf(id)} />
        ))}
      </Stack>
    );
  }

  if (lifecycle !== 'draft' && pins !== null) {
    return (
      <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-testid={`${testId}-pinned`}>
        {pins.length === 0 && (
          <Typography variant="body2" color="probe.textFaint">
            {t('detail.manifest.noMasterPins')}
          </Typography>
        )}
        {pins.map((pin) => (
          <Chip key={`${pin.id}@${pin.version}`} variant="outlined" label={`${nameOf(pin.id)}@v${pin.version}`} />
        ))}
      </Stack>
    );
  }

  if (!editable) {
    return (
      <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-testid={`${testId}-declared`}>
        {declaredIds.length === 0 && (
          <Typography variant="body2" color="probe.textFaint">
            {t('detail.manifest.noDeclaration')}
          </Typography>
        )}
        {declaredIds.map((id) => (
          <Chip
            key={id}
            variant="outlined"
            sx={{ borderStyle: 'dashed', color: 'text.secondary' }}
            label={
              <>
                <Box component="span" sx={{ fontSize: fs.tag, fontWeight: 700, mr: 0.5 }}>
                  {t('detail.manifest.protocolPinsPlanned')}
                </Box>
                {nameOf(id)}
              </>
            }
          />
        ))}
      </Stack>
    );
  }

  return (
    <Stack spacing={0.5} sx={{ minWidth: 320 }} data-testid={`${testId}-editor`}>
      <Autocomplete
        multiple
        options={options}
        getOptionLabel={(o) => o.name}
        isOptionEqualToValue={(a, b) => a.id === b.id}
        value={options.filter((o) => declaredIds.includes(o.id))}
        disabled={busy}
        onChange={(_, value) => {
          // Declarations outside the 100-entry dictionary are kept on save, as for software pins.
          const known = new Set(options.map((o) => o.id));
          const preserved = declaredIds.filter((id) => !known.has(id));
          onChange([...new Set([...value.map((o) => o.id), ...preserved])]);
        }}
        renderInput={(params) => <TextField {...params} placeholder={t('detail.manifest.declarePlaceholder')} />}
      />
      {declaredIds.length > 0 && pins !== null && (
        <Typography variant="caption" color="text.secondary" fontWeight={600}>
          {t('detail.manifest.declareNote')}
        </Typography>
      )}
    </Stack>
  );
}

/** `solutions.sw_release_pins`: `[{ package_id, release_id, version }]` written by promotion. */
function parseSwReleasePins(value: unknown): Array<{ package_id: string; version: string }> {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (!item || typeof item !== 'object') return [];
    const pin = item as Record<string, unknown>;
    return typeof pin.package_id === 'string' && typeof pin.version === 'string'
      ? [{ package_id: pin.package_id, version: pin.version }]
      : [];
  });
}

function CompositionTab({
  solution,
  draft,
  patchDraft,
  map,
  swPackages,
  protocols,
  workInstructions,
  jobTemplates,
  payloads,
  busy,
  simulators,
  onOpenLineage,
}: {
  solution: Solution;
  /** Values being edited on a draft; `null` means read-only. */
  draft: EditDraft | null;
  patchDraft: (patch: Partial<EditDraft>) => void;
  map: BackgroundMap | null;
  swPackages: SwPackage[];
  protocols: Protocol[];
  workInstructions: WorkInstructionPack[];
  jobTemplates: JobTemplate[];
  payloads: Payload[];
  busy: boolean;
  simulators: { items: SwInstanceRow[]; loading: boolean };
  onOpenLineage: () => void;
}) {
  const { t } = useTranslation('solution');
  const editable = draft !== null;
  const pinnedVersion = useMapVersion(solution.map_id, solution.map_version_id);

  // The overlay is the one part of the composition the solution owns and edits (ADR-020).
  // With only background, policy and software pins shown, reading "what this bundle pins"
  // would not even tell whether a layout was drawn.
  const overlay = useOverlayDocument(solution.id);
  // Counts of all five object kinds; emptiness is judged on the same five.
  const overlayCounts = overlay.loading
    ? null
    : {
        nodes: overlay.doc.nodes.length,
        links: overlay.doc.links.length,
        zones: overlay.doc.zones.length,
        equipments: overlay.doc.equipments.length,
        ports: overlay.doc.ports.length,
      };
  const overlayEmpty =
    overlayCounts !== null && Object.values(overlayCounts).every((n) => n === 0);

  const pinnedIds = draft ? draft.sw_package_ids : asStringArray(solution.sw_package_ids);
  // Protocol pins (ADR-063): a draft pins the overlay's references on promotion, so only the
  // reference count shows; live and retired show `{protocol_id, version}` as stored, the pin
  // being the snapshot.
  const protocolPins = parseProtocolPins(solution.protocol_pins);
  const overlayProtocolRefs = [
    ...new Set(overlay.doc.ports.flatMap((p) => (p.direct_comm ? [p.direct_comm.protocol_id] : []))),
  ];
  const protocolName = (id: string) => protocols.find((p) => p.id === id)?.name ?? shortHash(id);
  const pinned = pinnedIds.map(
    (pid) => swPackages.find((p) => p.id === pid) ?? null,
  );
  // Software pins: a draft declares package families and promotion freezes each family's
  // newest release. So a draft shows the picker, and live and retired read `name@version`,
  // the software versions the manifest requires (ADR-020).
  const swReleasePins = parseSwReleasePins(solution.sw_release_pins);
  const policyCount = useMemo(() => {
    const value = solution.policy_json;
    if (Array.isArray(value)) return value.length;
    if (value && typeof value === 'object') return Object.keys(value).length;
    return 0;
  }, [solution.policy_json]);

  const runMode = runModeOf(solution.environment_profile);
  const simNames = [
    simulatorName(solution.sim_order_sw_instance_id, simulators.items),
    simulatorName(solution.sim_robot_sw_instance_id, simulators.items),
  ];

  const rows: Array<{ label: string; content: React.ReactNode }> = [
    {
      label: t('detail.manifest.runMode'),
      content: (
        <Stack spacing={0.75} sx={{ minWidth: 320 }} data-testid="solution-run-mode-row">
          {/*
           * The mode itself is read-only: only the promotion gate goes live (ADR-022; `promote` sets
           * lifecycle and profile together), and flipping a draft's profile alone would reach a dead
           * end where neither start nor promote works. The axis stays visible, and the text beside it
           * says where the way to change it is.
           */}
          <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap>
            <RunModeSegment value={runMode} />
            <Typography variant="caption" color="probe.textFaint">
              {t('detail.manifest.runModeByPromotion')}
            </Typography>
          </Stack>
          {runMode === 'SIMULATION' &&
            (draft ? (
              <Stack direction="row" spacing={1} flexWrap="wrap" useFlexGap>
                <SimulatorSelect
                  which="order"
                  value={draft.sim_order_sw_instance_id}
                  items={simulators.items}
                  loading={simulators.loading}
                  disabled={busy}
                  onChange={(next) => patchDraft({ sim_order_sw_instance_id: next })}
                />
                <SimulatorSelect
                  which="robot"
                  value={draft.sim_robot_sw_instance_id}
                  items={simulators.items}
                  loading={simulators.loading}
                  disabled={busy}
                  onChange={(next) => patchDraft({ sim_robot_sw_instance_id: next })}
                />
              </Stack>
            ) : (
              <Typography variant="body2" color={simNames.some(Boolean) ? undefined : 'probe.textFaint'}>
                {simNames.some(Boolean)
                  ? simNames.map((n) => n ?? '—').join(' · ')
                  : t('detail.manifest.runModeSimulators')}
              </Typography>
            ))}
        </Stack>
      ),
    },
    {
      label: t('detail.manifest.background'),
      content: (
        <Stack direction="row" spacing={1} alignItems="center">
          <Typography variant="body2" data-testid="solution-background-pin">
            {map?.name ?? ''}{' '}
            {pinnedVersion && <Box component="span" data-testid="solution-pinned-version">v{pinnedVersion.version_no} </Box>}
            {/* The hash is a promotion artifact (ADR-067): only live and retired have one; a draft gets it on promotion. */}
            {solution.world_pack_hash ? (
              <Box component="span" sx={{ fontFamily: MONO_FONT, color: 'text.secondary' }}>
                @{shortHash(solution.world_pack_hash)}
              </Box>
            ) : (
              <Box component="span" sx={{ color: 'text.secondary' }} data-testid="solution-pack-pending">
                · {t('detail.manifest.packPending')}
              </Box>
            )}
          </Typography>
          <Link component="button" type="button" variant="body2" onClick={onOpenLineage}>
            {t('detail.manifest.viewLineage')}
          </Link>
        </Stack>
      ),
    },
    {
      label: t('detail.manifest.overlay'),
      content: overlayCounts === null ? (
        <Typography variant="body2" color="text.secondary">
          {t('detail.manifest.overlayLoading')}
        </Typography>
      ) : (
        <Typography variant="body2" color={overlayEmpty ? 'probe.textFaint' : undefined}>
          {overlayEmpty
            ? t('detail.manifest.overlayEmpty')
            : t('detail.manifest.overlayCounts', overlayCounts)}
        </Typography>
      ),
    },
    {
      label: t('detail.manifest.policies'),
      content: (
        <Typography variant="body2">
          {policyCount > 0
            ? t('detail.manifest.policyCount', { count: policyCount })
            : t('detail.manifest.noPolicies')}
        </Typography>
      ),
    },
    {
      label: t('detail.manifest.swPins'),
      content: editable ? (
        <Stack spacing={0.5} sx={{ minWidth: 320 }}>
          <Autocomplete
            multiple
            options={swPackages}
            getOptionLabel={(p) => p.name}
            isOptionEqualToValue={(a, b) => a.id === b.id}
            value={swPackages.filter((p) => pinnedIds.includes(p.id))}
            disabled={busy}
            onChange={(_, value) => {
              // Pins the Autocomplete cannot see (outside the 100-entry dictionary, or a failed load) are
              // kept from the original on save.
              const known = new Set(swPackages.map((p) => p.id));
              const preserved = pinnedIds.filter((pid) => !known.has(pid));
              patchDraft({ sw_package_ids: [...new Set([...value.map((p) => p.id), ...preserved])] });
            }}
            renderInput={(params) => (
              <TextField {...params} placeholder={t('detail.manifest.swPlaceholder')} />
            )}
          />
          {pinnedIds.some((pid) => !swPackages.some((p) => p.id === pid)) &&
            swPackages.length > 0 && (
              <Typography variant="caption" color="probe.textFaint">
                {t('detail.manifest.swPreserved', {
                  count: pinnedIds.filter((pid) => !swPackages.some((p) => p.id === pid)).length,
                })}
              </Typography>
            )}
          {pinnedIds.length > 0 && (
            <Typography variant="caption" color="text.secondary" fontWeight={600}>
              {t('detail.manifest.swDraftNote')}
            </Typography>
          )}
        </Stack>
      ) : solution.lifecycle !== 'draft' ? (
        <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-testid="solution-sw-pinned">
          {swReleasePins.length === 0 && (
            <Typography variant="body2" color="probe.textFaint">
              {t('detail.manifest.noSwPins')}
            </Typography>
          )}
          {swReleasePins.map((pin) => (
            <Chip
              key={`${pin.package_id}@${pin.version}`}
              variant="outlined"
              label={`${swPackages.find((p) => p.id === pin.package_id)?.name ?? shortHash(pin.package_id)}@${pin.version}`}
            />
          ))}
        </Stack>
      ) : (
        <Stack direction="row" spacing={0.5} flexWrap="wrap" useFlexGap>
          {pinned.length === 0 && (
            <Typography variant="body2" color="probe.textFaint">
              {t('detail.manifest.noSwPins')}
            </Typography>
          )}
          {pinned.map((p, index) => (
            <Chip
              key={pinnedIds[index]}
              label={p ? p.name : shortHash(pinnedIds[index])}
            />
          ))}
        </Stack>
      ),
    },
    {
      label: t('detail.manifest.protocolPins'),
      // A draft's chips stand in the same place and size as live ones but with a dashed border and
      // a "planned" tag, plus a note at the row end that promotion pins the head version: a
      // preview, not a pin. Not colour alone (WCAG). Live and retired show solid `name@v{n}`.
      content:
        solution.lifecycle === 'draft' ? (
          <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-protocol-pins="draft">
            {overlayProtocolRefs.length === 0 && (
              <Typography variant="body2" color="probe.textFaint">
                {t('detail.manifest.protocolPinsDraftNone')}
              </Typography>
            )}
            {overlayProtocolRefs.map((id) => (
              <Chip
                key={id}
                variant="outlined"
                sx={{ borderStyle: 'dashed', color: 'text.secondary' }}
                label={
                  <>
                    <Box component="span" sx={{ fontSize: fs.tag, fontWeight: 700, mr: 0.5 }}>
                      {t('detail.manifest.protocolPinsPlanned')}
                    </Box>
                    {protocolName(id)}
                  </>
                }
              />
            ))}
            {overlayProtocolRefs.length > 0 && (
              <Typography variant="caption" color="text.secondary" fontWeight={600}>
                {t('detail.manifest.protocolPinsDraftNote')}
              </Typography>
            )}
          </Stack>
        ) : (
          <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-protocol-pins="pinned">
            {protocolPins.length === 0 && (
              <Typography variant="body2" color="probe.textFaint">
                {t('detail.manifest.noProtocolPins')}
              </Typography>
            )}
            {protocolPins.map((pin) => (
              <Chip key={`${pin.protocol_id}@${pin.version}`} variant="outlined" label={`${protocolName(pin.protocol_id)}@v${pin.version}`} />
            ))}
          </Stack>
        ),
    },
    {
      label: t('detail.manifest.workInstructions'),
      content: (
        <MasterDeclarationRow
          lifecycle={solution.lifecycle}
          declaredIds={draft ? draft.work_instruction_ids : asStringArray(solution.work_instruction_ids)}
          pins={parseMasterPins(solution.work_instruction_pins, 'pack_id')}
          options={narrowByOrganization(
            workInstructions,
            solution.organization_id,
            asStringArray(solution.work_instruction_ids),
          )}
          editable={editable}
          busy={busy}
          onChange={(next) => patchDraft({ work_instruction_ids: next })}
          testId="solution-work-instructions"
        />
      ),
    },
    {
      label: t('detail.manifest.jobTemplates'),
      content: (
        <MasterDeclarationRow
          lifecycle={solution.lifecycle}
          declaredIds={draft ? draft.job_template_ids : asStringArray(solution.job_template_ids)}
          pins={parseMasterPins(solution.job_template_pins, 'template_id')}
          options={narrowByOrganization(
            jobTemplates,
            solution.organization_id,
            asStringArray(solution.job_template_ids),
          )}
          editable={editable}
          busy={busy}
          onChange={(next) => patchDraft({ job_template_ids: next })}
          testId="solution-job-templates"
        />
      ),
    },
    {
      // Payloads have no versions and so no pins; live also reads the declaration as is. The gate
      // uses this declaration to judge whether any robot can carry it and the width when loaded.
      label: t('detail.manifest.payloads'),
      content: (
        <MasterDeclarationRow
          lifecycle={solution.lifecycle}
          declaredIds={draft ? draft.payload_ids : asStringArray(solution.payload_ids)}
          pins={null}
          options={payloads}
          editable={editable}
          busy={busy}
          onChange={(next) => patchDraft({ payload_ids: next })}
          testId="solution-payloads"
        />
      ),
    },
  ];

  // Title plus a table header band. The detail pane is already a card, so no second border.
  return (
    <Stack>
      <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1 }}>
        <Typography variant="subtitle2">{t('detail.manifest.title')}</Typography>
        <Chip label={t('detail.manifest.count', { count: rows.length })} color="primary" variant="outlined" sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }} />
      </Stack>
      <Stack
        direction="row"
        spacing={1.5}
        sx={{ px: 1, py: 0.75, bgcolor: 'probe.bgSubtle', borderBottom: 1, borderColor: 'divider' }}
      >
        <Typography variant="caption" color="text.secondary" sx={{ width: 110, flexShrink: 0 }}>
          {t('detail.manifest.colItem')}
        </Typography>
        <Typography variant="caption" color="text.secondary">
          {t('detail.manifest.colValue')}
        </Typography>
      </Stack>
      {rows.map((row) => (
        <Stack key={row.label} direction="row" spacing={1.5} alignItems="center" sx={{ px: 1, py: 1, borderBottom: 1, borderColor: 'divider' }}>
          <Typography variant="body2" sx={{ width: 110, fontWeight: 600, color: 'text.secondary', flexShrink: 0 }}>
            {row.label}
          </Typography>
          <Box sx={{ flex: 1, minWidth: 0 }}>{row.content}</Box>
        </Stack>
      ))}
    </Stack>
  );
}

// ── Robot assignment tab ──

/** Section title inside a tab, shaped like the composition tab's (borderless title plus count chip). */
function SectionTitle({ title, count }: { title: string; count?: string }) {
  return (
    <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1 }}>
      <Typography variant="subtitle2">{title}</Typography>
      {count !== undefined && (
        <Chip label={count} color="primary" variant="outlined" sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }} />
      )}
    </Stack>
  );
}

/**
 * Robot assignment has one shape (ADR-073): draft or live, simulated or real, you choose robot
 * instances and the count follows from the choice. One combo with the full list picks them,
 * grouped by model, and rows appear per model by themselves. A chip removes one (an emptied
 * row disappears). Changes happen only while editing (`onRowsChange`), and the header
 * toggle's save bar saves.
 */
function RobotsTab({
  solution,
  models,
  units,
  rows,
  onRowsChange,
  busy,
  simulators,
}: {
  solution: Solution;
  models: RobotModel[];
  units: RobotUnit[];
  rows: AssignmentRow[];
  /** Edits the assignments while editing; `null` means read-only. */
  onRowsChange: ((rows: AssignmentRow[]) => void) | null;
  busy: boolean;
  simulators: { items: SwInstanceRow[]; loading: boolean };
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const [picked, setPicked] = useState<RobotUnit[]>([]);
  const editable = onRowsChange !== null;

  const modelName = (mid: string) => models.find((m) => m.id === mid)?.name ?? shortHash(mid);
  const unitName = (id: string) => units.find((u) => u.id === id)?.serial_number ?? shortHash(id);
  const assigned = new Set(rows.flatMap((row) => row.instances));
  const candidates = units
    .filter((u) => !assigned.has(u.id))
    .sort((a, b) => modelName(a.model_id).localeCompare(modelName(b.model_id)));

  const addPicked = () => {
    if (!onRowsChange || picked.length === 0) return;
    const next = rows.map((row) => ({ ...row, instances: [...row.instances] }));
    for (const unit of picked) {
      const row = next.find((r) => r.model_id === unit.model_id);
      if (row) row.instances.push(unit.id);
      else next.push({ model_id: unit.model_id, instances: [unit.id] });
    }
    onRowsChange(next);
    setPicked([]);
  };

  const removeUnit = (unitId: string) =>
    onRowsChange?.(
      rows
        .map((row) => ({ ...row, instances: row.instances.filter((id) => id !== unitId) }))
        .filter((row) => row.instances.length > 0),
    );

  const runMode = runModeOf(solution.environment_profile);
  const simNames = [
    simulatorName(solution.sim_order_sw_instance_id, simulators.items),
    simulatorName(solution.sim_robot_sw_instance_id, simulators.items),
  ].filter(Boolean);

  return (
    <Stack spacing={2.5}>
      {/*
       * Run mode and simulators are only displayed here: assignment decides the robots, and the
       * composition decides what they run on (ADR-070). The reason it is read-only is stated in place.
       */}
      <Stack
        direction="row"
        spacing={1}
        alignItems="center"
        flexWrap="wrap"
        useFlexGap
        data-testid="solution-run-mode-mirror"
      >
        <Chip variant="outlined" label={t(`solutions.runMode.${runMode}`)} />
        {runMode === 'SIMULATION' && (
          <Typography variant="caption" color={simNames.length > 0 ? 'text.secondary' : 'warning.main'}>
            {simNames.length > 0 ? simNames.join(' · ') : t('detail.manifest.runModeSimulators')}
          </Typography>
        )}
        <Box sx={{ flex: 1 }} />
        <Typography variant="caption" color="probe.textFaint">
          {t('detail.robots.runModeNote')}
        </Typography>
      </Stack>
      {solution.lifecycle === 'retired' && (
        <Typography variant="caption" color="probe.textFaint">
          {t('detail.robots.retiredNote')}
        </Typography>
      )}

      {editable && (
        <Box>
          <SectionTitle title={t('detail.robots.addTitle')} />
          <Stack direction="row" spacing={1.5} alignItems="center">
            <Autocomplete
              multiple
              options={candidates}
              groupBy={(u) => modelName(u.model_id)}
              getOptionLabel={(u) => u.serial_number}
              isOptionEqualToValue={(a, b) => a.id === b.id}
              value={picked}
              onChange={(_, value) => setPicked(value)}
              noOptionsText={t('detail.robots.noCandidates')}
              renderInput={(params) => (
                <TextField
                  {...params}
                  placeholder={picked.length === 0 ? t('detail.robots.pickPlaceholder') : undefined}
                  slotProps={{ htmlInput: { ...params.inputProps, 'aria-label': t('detail.robots.pickPlaceholder') } }}
                />
              )}
              sx={{ flex: 1 }}
              data-testid="robot-assign-picker"
            />
            <Button variant="contained" startIcon={<AddIcon />} disabled={busy || picked.length === 0} onClick={addPicked} sx={{ flex: 'none' }}>
              {tc('action.add')}
            </Button>
          </Stack>
        </Box>
      )}

      <Box>
        <SectionTitle title={t('detail.robots.listTitle')} count={t('detail.manifest.count', { count: rows.length })} />
        <Table>
          <TableHead>
            <TableRow>
              <TableCell>{t('detail.robots.model')}</TableCell>
              <TableCell>{t('detail.robots.robots')}</TableCell>
              <TableCell align="right">{t('detail.robots.count')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={3}>
                  <Typography variant="body2" color="probe.textFaint">
                    {t('detail.robots.empty')}
                  </Typography>
                </TableCell>
              </TableRow>
            )}
            {rows.map((row, index) => (
              <TableRow key={`${row.model_id}-${String(index)}`}>
                <TableCell>{modelName(row.model_id)}</TableCell>
                <TableCell>
                  <Stack direction="row" spacing={0.5} flexWrap="wrap" useFlexGap>
                    {row.instances.map((id) => (
                      <Chip
                        key={id}
                        label={unitName(id)}
                        onDelete={editable && !busy ? () => removeUnit(id) : undefined}
                      />
                    ))}
                  </Stack>
                </TableCell>
                <TableCell align="right">
                  {t('detail.robots.countValue', { count: row.instances.length })}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Box>
    </Stack>
  );
}

// ── Policies tab ──

function PoliciesTab({
  solution,
  policy,
  error,
  onPolicyChange,
}: {
  solution: Solution;
  /** Text being typed while editing a draft; `null` means read-only. */
  policy: string | null;
  error: string | null;
  onPolicyChange: (policy: string) => void;
}) {
  const { t } = useTranslation('solution');

  if (policy === null) {
    return (
      <Stack spacing={1.5}>
        {solution.lifecycle !== 'draft' && (
          <Stack direction="row" spacing={1} alignItems="center" sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }}>
            <LockOutlinedIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
            <Typography variant="body2" color="text.secondary">
              {solution.lifecycle === 'retired'
                ? t('detail.policies.retiredLock')
                : t('detail.policies.liveLock')}
            </Typography>
          </Stack>
        )}
        <Box component="pre" sx={{ m: 0, p: 1.5, borderRadius: 1, bgcolor: 'action.hover', fontFamily: MONO_FONT, fontSize: fs.body, overflow: 'auto' }}>
          {JSON.stringify(solution.policy_json ?? {}, null, 2)}
        </Box>
      </Stack>
    );
  }

  return (
    <TextField
      fullWidth
      multiline
      minRows={10}
      value={policy}
      onChange={(e) => onPolicyChange(e.target.value)}
      error={!!error}
      helperText={error ?? undefined}
      slotProps={{
        htmlInput: { 'aria-label': t('detail.tabs.policies') },
        input: { sx: { fontFamily: MONO_FONT, fontSize: fs.body } },
      }}
    />
  );
}

// ── History tab: audit timeline, mixing both state axes ──

function HistoryTab({ solutionId, version }: { solutionId: string; version: number }) {
  const { t } = useTranslation('solution');
  // Raw run state or lifecycle value to screen wording; unknown values stay raw.
  const label = (value: string) => {
    const key = stateLabelKey(value);
    return key ? t(key) : value;
  };
  const [entries, setEntries] = useState<AuditEntry[]>([]);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<AuditEntry[]>(`/solutions/${solutionId}/history`)
      .then((data) => {
        if (!cancelled) setEntries(data);
      })
      .catch((error: unknown) => {
        if (!cancelled) setLoadError(error instanceof Error ? error.message : String(error));
      });
    return () => {
      cancelled = true;
    };
    // `version` increases on every transition (start, stop, promote, repin), so an action taken
    // with the tab open shows up in the timeline at once.
  }, [solutionId, version]);

  if (loadError) return <Alert severity="error">{loadError}</Alert>;

  return (
    <Table>
      <TableHead>
        <TableRow>
          <TableCell sx={{ width: 180 }}>{t('detail.history.time')}</TableCell>
          <TableCell>{t('detail.history.event')}</TableCell>
          <TableCell>{t('detail.history.detail')}</TableCell>
        </TableRow>
      </TableHead>
      <TableBody>
        {entries.length === 0 && (
          <TableRow>
            <TableCell colSpan={3}>
              <Typography variant="body2" color="probe.textFaint">
                {t('detail.history.empty')}
              </Typography>
            </TableCell>
          </TableRow>
        )}
        {entries.map((entry) => {
          const detail = (entry.detail ?? {}) as Record<string, unknown>;
          // A promotion record carries only `from`, no `to`: it always goes to live.
          const transition =
            typeof detail.from === 'string'
              ? `${label(detail.from)} → ${label(typeof detail.to === 'string' ? detail.to : 'live')}`
              : '';
          return (
            <TableRow key={entry.id}>
              <TableCell sx={{ whiteSpace: 'nowrap' }}>
                {formatDateTime(entry.created_at)}
              </TableCell>
              <TableCell>
                <Chip
                  variant="outlined"
                  label={t(`detail.history.actions.${entry.action}`, { defaultValue: entry.action })}
                />
              </TableCell>
              <TableCell>
                <Typography variant="body2" color="text.secondary">
                  {transition}
                  {detail.forced === true && ` · ${t('detail.history.forced')}`}
                </Typography>
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
}

// ── Update background (repin) dialog, draft only (ADR-020) ──

function RepinDialog({
  solution,
  mapName,
  open,
  onClose,
  saveDefinition,
}: {
  solution: Solution;
  mapName: string | null;
  open: boolean;
  onClose: () => void;
  saveDefinition: SaveDefinitionFn;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const { versions } = useMapVersions(open ? solution.map_id : null);
  // Empty means the newest version is chosen, unless it is the current pin: the usual reason
  // to open this dialog is "to the newest".
  const [picked, setPicked] = useState('');
  const latest = versions.find((v) => v.id !== solution.map_version_id);
  const selectedVersion = picked || (latest && versions[0]?.id === latest.id ? latest.id : '');
  const selected = versions.find((v) => v.id === selectedVersion) ?? null;
  const current = versions.find((v) => v.id === solution.map_version_id) ?? null;

  // Close only on success, so a failure does not discard the choice as if it had worked.
  // The only axis is the background version (ADR-067); promotion rebuilds the world pack.
  const repin: FormEventHandler<HTMLFormElement> = (event) => {
    event.preventDefault();
    if (!selectedVersion) return;
    void saveDefinition({ map_version_id: selectedVersion }, t('detail.repin.done')).then((ok) => {
      if (ok) onClose();
    });
  };

  return (
    <FormDialogFrame
      open={open}
      narrow
      title={t('detail.repin.title')}
      subtitle={current ? t('detail.repin.subtitle', { name: mapName ?? '', version: current.version_no }) : mapName}
      onSubmit={repin}
      onClose={onClose}
      submitLabel={t('detail.repin.submit')}
      submitDisabled={!selectedVersion}
    >
      <TextField
        select
        fullWidth
        label={t('detail.repin.mapVersion')}
        value={selectedVersion}
        onChange={(e) => setPicked(e.target.value)}
        // Reason for the locked submit: no version to choose.
        helperText={versions.length > 0 && !latest ? t('detail.repin.noNewer') : undefined}
        inputProps={{ 'data-testid': 'repin-map-version' }}
      >
        {versions.length === 0 && (
          <MenuItem value="" disabled>
            {t('solutions.form.noMapVersions')}
          </MenuItem>
        )}
        {versions.map((v, index) => (
          <MenuItem key={v.id} value={v.id} disabled={v.id === solution.map_version_id}>
            v{v.version_no} · {formatDate(v.created_at)}
            {v.id === solution.map_version_id
              ? ` (${t('detail.repin.current')})`
              : index === 0
                ? ` (${t('detail.repin.latest')})`
                : ''}
          </MenuItem>
        ))}
      </TextField>
      {/*
       * The chosen version shows only facts about the current choice; the world pack note follows
       * from this choice, so it sits here.
       */}
      {selected && (
        <Box sx={{ px: 1.5, py: 1, borderRadius: 1, bgcolor: 'probe.bgSubtle' }} data-testid="repin-selected">
          <Typography variant="caption" color="text.secondary" component="div">
            {t('detail.repin.selected')}
          </Typography>
          <Typography variant="body2">
            {t('detail.repin.selectedValue', {
              version: selected.version_no,
              date: formatDate(selected.created_at),
            })}
            {selected.created_by_name ? ` · ${selected.created_by_name}` : ''} · {originLabel(originOf(selected), tc)} ·{' '}
            {t('detail.repin.caption')}
          </Typography>
        </Box>
      )}
    </FormDialogFrame>
  );
}
