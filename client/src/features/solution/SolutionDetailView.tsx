import { useCallback, useEffect, useMemo, useRef, useState, type FormEventHandler, type ReactElement } from 'react';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Chip,
  CircularProgress,
  Divider,
  Link,
  ListItemText,
  ListSubheader,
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
import { Add as AddIcon, ArrowBack as ArrowBackIcon, Edit as EditIcon, MoreHoriz as MoreIcon, PlayArrow as PlayArrowIcon, Stop as StopIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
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
import AdvancedToggle from '../../components/CrudTable/AdvancedToggle';
import VersionLineagePanel from './VersionLineagePanel';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import RemoveRobotsDialog from './RemoveRobotsDialog';
import { StopSolutionDialog, StoppingBand, type StopMode } from './SolutionStop';
import { isRunning, removedRobots, robotCountOf, shortHash, stateLabelKey } from './solutionMeta';
import LifecycleChip from './LifecycleChip';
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
import { pollEvery } from '../../api/pollSignal';
import type { EveryField } from '../../api/everyField';

/** How often a stopping solution is read again, ms. */
const STOPPING_POLL_MS = 5_000;

const SHEET_FORMATS = ['json', 'csv', 'xlsx'] as const;
type SheetFormat = (typeof SHEET_FORMATS)[number];

/**
 * One header action. With `reason` it explains itself in a tooltip: a locked button's reason
 * belongs where the button is. MUI Tooltip gets no events from a disabled button, so it is
 * wrapped in a `span`.
 */
function HeaderAction({ reason, children }: { reason: string | null; children: ReactElement }) {
  if (!reason) return children;
  return (
    <Tooltip title={reason} placement="bottom">
      <span style={{ display: 'inline-flex' }}>{children}</span>
    </Tooltip>
  );
}
import { useMapVersion, useMapVersions } from '../master/useMapVersions';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { type Protocol } from '../master/useProtocols';
import { fs } from '../../theme/tokens';
import { systemName } from '../../lib/systemNames';
import CountChip from '../../components/CountChip';
import PickField from '../../components/master/PickField';
import PoliciesTab from './PoliciesTab';
import { useAppliedPolicy } from './useAppliedPolicy';
import {
  policyProblems,
  policyRefusal,
  policyToSave,
  policyValuesOf,
  setPolicyCount,
  type PolicyKey,
  type PolicyProblem,
  type PolicyValues,
} from './policyForm';
import { compareNames } from '../../lib/nameOrder';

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

/** One empty problem set, so the policy tab's props keep their identity between renders. */
const NO_PROBLEMS: Partial<Record<PolicyKey, PolicyProblem>> = {};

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
 * Save sends it in one go. The policy is held as every option's value and written back as what
 * changed (see `policyToSave`).
 */
interface EditDraft {
  sim_order_sw_instance_id: string;
  sim_robot_sw_instance_id: string;
  sw_package_ids: string[];
  work_instruction_ids: string[];
  job_template_ids: string[];
  payload_ids: string[];
  robot_assignments: AssignmentRow[];
  policy: PolicyValues;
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
    policy: policyValuesOf(solution.policy_json),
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
export default function SolutionDetailView({
  onChanged,
  onClone,
}: {
  onChanged?: () => void;
  /** Opens the add dialog on "copy" with this solution chosen; the button hides without it. */
  onClone?: (source: Solution) => void;
}) {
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
  const [moreAnchor, setMoreAnchor] = useState<HTMLElement | null>(null);
  const [sheetBusy, setSheetBusy] = useState(false);
  // Edit draft, together with which solution it belongs to, like the tab choice, so a copy's
  // new URL never shows another solution's draft.
  // The policy's problems are what the form found or the server refused, by option; `policyRefused`
  // is a refusal about the policy that names no option. An edit clears both.
  const [edit, setEdit] = useState<{
    id: string;
    draft: EditDraft;
    policyProblems: Partial<Record<PolicyKey, PolicyProblem>>;
    policyRefused: string | null;
  } | null>(null);
  const draft = edit?.id === id ? edit.draft : null;
  const draftPolicyProblems = edit?.id === id ? edit.policyProblems : NO_PROBLEMS;
  const policyRefused = edit?.id === id ? edit.policyRefused : null;
  const patchDraft = useCallback(
    (patch: Partial<EditDraft>) =>
      setEdit((prev) => (prev ? { ...prev, draft: { ...prev.draft, ...patch }, policyProblems: NO_PROBLEMS, policyRefused: null } : prev)),
    [],
  );

  // Integration reference sheet, drafts included: the server bytes are saved as a file named
  // after the solution.
  const exportSheet = useCallback(
    async (format: SheetFormat) => {
      if (!solution) return;
      setMoreAnchor(null);
      setSheetBusy(true);
      try {
        const blob = await apiClient.getBlob(
          `/solutions/${solution.id}/reference-sheet?format=${format}`,
        );
        downloadBlob(`reference-sheet-${fileNameSafe(solution.name)}.${format}`, blob);
      } catch (e) {
        const detail = e instanceof Error ? e.message : String(e);
        dispatch(notificationEnqueued(t('detail.referenceSheetFailed', { detail }), 'error'));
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

  /** Reads the solution; a read cut off by `signal` keeps the last one on screen. */
  const load = useCallback(async (signal?: AbortSignal) => {
    try {
      const { data, etag: nextEtag } = await apiClient.getWithMeta<Solution>(`/solutions/${id}`, { signal });
      if (idRef.current !== id) return null;
      setSolution(data);
      setEtag(nextEtag);
      setLoadError(null);
      return data;
    } catch (error) {
      if (idRef.current === id && !signal?.aborted) {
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
          toast(error instanceof Error ? error.message : String(error), 'error');
        }
        await load();
        return false;
      } finally {
        setBusy(false);
      }
    },
    [toast, tc, load, id, onChanged],
  );

  /** Saves the definition (whole-row PUT); the only place that handles the ETag and `updateBody`. */
  const saveDefinition = useCallback(
    (patch: Partial<UpdateSolution>, successMessage: string, shown?: (error: unknown) => boolean): Promise<boolean> => {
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
        shown,
      );
    },
    [act, solution, etag],
  );

  // Simulator candidates are read once and shared by two tabs. The robots tab only displays
  // the names; choosing them belongs to the composition tab with the run mode.
  const simulators = useSimulatorCandidates();
  const fleetData = useFleetChoiceData(true);
  // What the fleet acts on is asked only while the policy tab is open on a running solution.
  const appliedPolicy = useAppliedPolicy(id, tab === 'policies' && isRunning(String(solution?.state ?? '')));
  /** Names of the robots a save would take off, while a person is asked whether they are off the floor. */
  const [removing, setRemoving] = useState<string[] | null>(null);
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
    const left = new AbortController();
    pollEvery(
      STOPPING_POLL_MS,
      left.signal,
      (signal) => {
        setNow(Date.now());
        return load(signal);
      },
      { now: false },
    );
    return () => left.abort();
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
  const startEdit = () => setEdit({ id, draft: draftOf(solution), policyProblems: NO_PROBLEMS, policyRefused: null });
  const cancelEdit = () => setEdit(null);
  /**
   * Asks about the robots the draft takes off, and says whether it did. A solution neither running
   * nor live has no floor its robots stand on.
   */
  const asksRemoval = (rows: AssignmentRow[]): boolean => {
    if (!running && !isLive) return false;
    const gone = removedRobots(parseAssignments(solution.robot_assignments), rows);
    if (gone.length === 0) return false;
    setRemoving(gone.map((robot) => units?.find((u) => u.id === robot)?.serial_number ?? shortHash(robot)));
    return true;
  };
  /** @param offFloor - A person said the robots taken off are off the floor. */
  const saveEdit = async (offFloor = false) => {
    if (!draft) return;
    if (!isDraft) {
      if (!offFloor && asksRemoval(draft.robot_assignments)) return;
      if (await saveAssignments(draft.robot_assignments, t('detail.saved'))) setEdit(null);
      return;
    }
    // A policy that cannot be saved is reported on its own tab, even when Save was pressed on another.
    const showPolicy = (problems: Partial<Record<PolicyKey, PolicyProblem>>, refused: string | null) => {
      setEdit({ id, draft, policyProblems: problems, policyRefused: refused });
      setTab('policies');
    };
    const problems = policyProblems(draft.policy);
    if (Object.keys(problems).length > 0) {
      showPolicy(problems, null);
      return;
    }
    if (!offFloor && asksRemoval(draft.robot_assignments)) return;
    const policy = policyToSave(solution.policy_json, draft.policy);
    // The server's refusal of the policy goes beside the option it names, not into a toast.
    const policyRefusalShown = (error: unknown) => {
      if (!(error instanceof ApiError)) return false;
      const refusal = policyRefusal(error.problem);
      if (!refusal) return false;
      if (refusal.kind === 'option') showPolicy({ [refusal.key]: refusal.problem }, null);
      else showPolicy(NO_PROBLEMS, refusal.kind === 'unknownKeys' ? refusal.keys.join(', ') : error.message);
      return true;
    };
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
      policyRefusalShown,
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
  const layoutReason = isDraft ? editingReason : t('detail.reasons.notDraft');
  // A disabled menu item cannot show a tooltip, so a locked one carries its reason as a second
  // line, kept readable rather than faded with the label.
  const moreItem = (key: string, label: string, reason: string | null, onClick: () => void) => (
    <MenuItem
      key={key}
      data-menu-item={key}
      disabled={busy || reason !== null}
      onClick={() => {
        setMoreAnchor(null);
        onClick();
      }}
      sx={{
        '&.Mui-disabled': { opacity: 1, '& .MuiListItemText-primary': { color: 'text.disabled' } },
      }}
    >
      <ListItemText
        primary={label}
        secondary={reason}
        slotProps={{ secondary: { sx: { maxWidth: 280, whiteSpace: 'normal' } } }}
      />
    </MenuItem>
  );

  return (
    <Stack sx={{ flex: 1, minHeight: 0 }}>
      {/*
       * Header: one row with the name and chips on the left and, on the right, only the actions this
       * lifecycle uses, then More for the rest; the attributes follow. Actions are hidden without the
       * permission and shown locked with the reason when the state prevents them. Promotion is not in
       * the header: the gate tab holds the checklist and the run together.
       */}
      <Box sx={{ px: 2.5, pt: 2.25, pb: 2, flex: 'none' }}>
        {/* A fixed height, so the attributes do not jump when Edit hides during editing. */}
        <Stack direction="row" spacing={1} alignItems="center" sx={{ minHeight: 36 }}>
          <Stack direction="row" alignItems="center" useFlexGap sx={{ flex: 1, minWidth: 0, flexWrap: 'wrap', columnGap: 1.25, rowGap: 0.5 }}>
            {/* No back button: the list is right beside the detail. */}
            <Typography variant="h5" component="h2" noWrap sx={{ maxWidth: '100%' }}>
              {solution.name}
            </Typography>
            <LifecycleChip lifecycle={lifecycle} testId="solution-lifecycle-chip" />
            {/* The lifecycle pill beside it already says live, so a running state is just "running" here. */}
            {isLive && (
              <Chip
                color={running ? 'success' : 'default'}
                variant="outlined"
                label={running ? t('solutions.state.running') : stateKey ? t(stateKey) : solution.state}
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
          {/* Only a draft's layout can change, so the header offers it only there; More keeps it with the reason otherwise. */}
          {canWrite && isDraft && (
            <HeaderAction reason={editingReason}>
              <Button
                variant="outlined"
                color="inherit"
                disabled={busy || editing}
                onClick={() => void navigate(`/solutions/${solution.id}/layout`)}
                sx={{ flex: 'none' }}
              >
                {t('detail.editLayout')}
              </Button>
            </HeaderAction>
          )}
          {canWrite && !editing && (
            <HeaderAction reason={editLocked}>
              <Button
                variant="outlined"
                color="inherit"
                startIcon={<EditIcon />}
                disabled={busy || editLocked !== null}
                onClick={startEdit}
                data-testid="detail-edit"
                sx={{ flex: 'none' }}
              >
                {tc('action.edit')}
              </Button>
            </HeaderAction>
          )}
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
          {/* The span keeps the tooltip working while an export holds the button disabled. */}
          <Tooltip title={tc('action.more')}>
            <Box component="span" sx={{ display: 'inline-flex', flex: 'none' }}>
              <Button
                variant="outlined"
                color="inherit"
                aria-label={tc('action.more')}
                aria-haspopup="menu"
                aria-expanded={moreAnchor !== null}
                disabled={sheetBusy}
                onClick={(e) => setMoreAnchor(e.currentTarget)}
                data-testid="solution-more"
                sx={{ flex: 'none', minWidth: 36, px: 0 }}
              >
                <MoreIcon fontSize="small" />
              </Button>
            </Box>
          </Tooltip>
        </Stack>
        <Menu
          anchorEl={moreAnchor}
          open={moreAnchor !== null}
          onClose={() => setMoreAnchor(null)}
          anchorOrigin={{ vertical: 'bottom', horizontal: 'right' }}
          transformOrigin={{ vertical: 'top', horizontal: 'right' }}
          slotProps={{ list: { dense: true, 'aria-label': tc('action.more') } }}
        >
          {canWrite && !isDraft &&
            moreItem('layout', t('detail.editLayout'), layoutReason, () => void navigate(`/solutions/${solution.id}/layout`))}
          {canWrite && moreItem('background', t('detail.updateBackground'), layoutReason, () => setRepinOpen(true))}
          {canWrite && onClone && moreItem('clone', t('detail.clone'), editingReason, () => onClone(solution))}
          {canWrite && <Divider />}
          {/* Every lifecycle can export; a draft's sheet carries values from before promotion. */}
          <ListSubheader sx={{ lineHeight: 1.5, py: 0.75, bgcolor: 'transparent' }}>
            <Typography variant="body2" fontWeight={600} color="text.primary">
              {t('detail.referenceSheet')}
            </Typography>
            {isDraft && (
              <Typography variant="caption" color="text.secondary" component="div">
                {t('detail.referenceSheetHint')}
              </Typography>
            )}
          </ListSubheader>
          {SHEET_FORMATS.map((format) => (
            <MenuItem
              key={format}
              data-menu-item={`sheet-${format}`}
              disabled={sheetBusy}
              onClick={() => void exportSheet(format)}
            >
              {t(`detail.referenceSheetFormats.${format}`)}
            </MenuItem>
          ))}
        </Menu>
        {/*
         * Attribute row. Permission hints are not always on screen; the page help carries them. The
         * background pin is the composition tab's first row. There is no "last gate" field, since
         * no contract carries the gate result here.
         */}
        <Stack direction="row" spacing={3} flexWrap="wrap" useFlexGap sx={{ mt: 1.75 }} data-testid="solution-attributes">
          {[
            { key: 'organization', label: t('detail.attrs.organization'), value: orgLabel(solution.organization_id ?? null) },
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
        {removing && (
          <RemoveRobotsDialog
            robots={removing}
            busy={busy}
            onConfirm={() => void saveEdit(true).finally(() => setRemoving(null))}
            onClose={() => setRemoving(null)}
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
            values={isDraft && draft ? draft.policy : null}
            problems={draftPolicyProblems}
            refused={policyRefused}
            onChange={(key, value) => draft && patchDraft({ policy: { ...draft.policy, [key]: value } })}
            applied={appliedPolicy}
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

/** What the server keeps when a definition save leaves it out: the fleet has its own endpoint. */
type KeptSolutionFields = 'fleet_sw_instance_id' | 'fleet_backup_sw_instance_id' | 'map_version_id';

/**
 * Body for a whole-definition update: the server's `UpdateSolution` replaces the whole row,
 * so current values are carried over.
 */
function updateBody(solution: Solution, patch: Partial<UpdateSolution>): EveryField<UpdateSolution, KeptSolutionFields> {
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
  options: Array<{ id: string; name: string; is_system?: boolean | null }>;
  editable: boolean;
  busy: boolean;
  onChange: (next: string[]) => void;
  testId: string;
}) {
  const { t } = useTranslation('solution');
  const label = (o: { name: string; is_system?: boolean | null }) => systemName(t, o.name, o.is_system);
  const nameOf = (id: string) => {
    const option = options.find((o) => o.id === id);
    return option ? label(option) : shortHash(id);
  };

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
        getOptionLabel={(o) => label(o)}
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
  const [advancedOpen, setAdvancedOpen] = useState(false);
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
  const protocolName = (id: string) => {
    const protocol = protocols.find((p) => p.id === id);
    return protocol ? systemName(t, protocol.name, protocol.is_system) : shortHash(id);
  };
  const pinned = pinnedIds.map(
    (pid) => swPackages.find((p) => p.id === pid) ?? null,
  );
  // Software pins: a draft declares package families and promotion freezes each family's
  // newest release. So a draft shows the picker, and live and retired read `name@version`,
  // the software versions the manifest requires (ADR-020).
  const swReleasePins = parseSwReleasePins(solution.sw_release_pins);
  // Options the solution sets itself, not its document's top-level keys: one section holds several.
  const policyCount = useMemo(() => setPolicyCount(solution.policy_json), [solution.policy_json]);

  const runMode = runModeOf(solution.environment_profile);
  const simNames = [
    simulatorName(solution.sim_order_sw_instance_id, simulators.items),
    simulatorName(solution.sim_robot_sw_instance_id, simulators.items),
  ];

  const rows: Array<{ label: string; content: React.ReactNode; advanced?: boolean }> = [
    {
      label: t('detail.manifest.runMode'),
      content: (
        <Stack spacing={0.75} sx={{ minWidth: 320 }} data-testid="solution-run-mode-row">
          {/*
           * The mode itself is read-only: only the promotion gate goes live (ADR-022; `promote` sets
           * lifecycle and profile together), and flipping a draft's profile alone would reach a dead
           * end where neither start nor promote works. The axis stays visible, and its tooltip says
           * where the way to change it is.
           */}
          <Tooltip title={t('detail.manifest.runModeByPromotion')} describeChild placement="top-start">
            <Box sx={{ alignSelf: 'flex-start' }}>
              <RunModeSegment value={runMode} />
            </Box>
          </Tooltip>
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
      advanced: true,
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
      advanced: true,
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
      advanced: true,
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
      advanced: true,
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
      advanced: true,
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

  // The run mode, background, overlay and software tell solutions apart; the declarations and pins
  // fold under one row, and a draft being edited unfolds them so every picker stays reachable.
  const primaryRows = rows.filter((row) => !row.advanced);
  const advancedRows = rows.filter((row) => row.advanced);
  const showAdvanced = advancedOpen || editable;
  const rowView = (row: (typeof rows)[number]) => (
    <Stack key={row.label} direction="row" spacing={1.5} alignItems="center" sx={{ py: 1, borderBottom: 1, borderColor: 'divider' }}>
      <Typography variant="body2" sx={{ width: 110, fontWeight: 600, color: 'text.secondary', flexShrink: 0 }}>
        {row.label}
      </Typography>
      <Box sx={{ flex: 1, minWidth: 0 }}>{row.content}</Box>
    </Stack>
  );
  // Title over label/value rows. The detail pane is already a card, so no second border.
  return (
    <Stack>
      <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 0.5 }}>
        <Typography variant="subtitle2">{t('detail.manifest.title')}</Typography>
        <CountChip count={t('detail.manifest.count', { count: rows.length })} />
      </Stack>
      {primaryRows.map(rowView)}
      {!editable && (
        <Box sx={{ mx: -0.75, pt: 1 }}>
          <AdvancedToggle open={showAdvanced} count={advancedRows.length} onToggle={() => setAdvancedOpen(!advancedOpen)} />
        </Box>
      )}
      {showAdvanced && advancedRows.map(rowView)}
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
        <CountChip count={count} />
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
    .sort((a, b) => compareNames(modelName(a.model_id), modelName(b.model_id)));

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
        <Typography variant="body2">{t(`solutions.runMode.${runMode}`)}</Typography>
        {runMode === 'SIMULATION' && (
          <Typography variant="caption" color={simNames.length > 0 ? 'text.secondary' : 'warning.main'}>
            {simNames.length > 0 ? simNames.join(' · ') : t('detail.manifest.runModeSimulators')}
          </Typography>
        )}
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
              <TableCell sx={{ whiteSpace: 'nowrap' }}>
                {t(`detail.history.actions.${entry.action}`, { defaultValue: entry.action })}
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
  // A failed read says so on the field; opening the dialog again reads it again.
  const { versions, error: versionsError } = useMapVersions(open ? solution.map_id : null);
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
      {/* The version the solution runs is listed but cannot be picked again. */}
      <PickField
        name={t('detail.repin.mapVersion')}
        label={t('detail.repin.mapVersion')}
        value={selectedVersion}
        onChange={setPicked}
        // Reason for the locked submit: no version to choose, or none could be read.
        error={versionsError !== null}
        helperText={
          versionsError !== null
            ? tc('crud.failed', { detail: versionsError })
            : versions.length > 0 && !latest
              ? t('detail.repin.noNewer')
              : undefined
        }
        noOptionsText={versions.length === 0 && versionsError === null ? t('solutions.form.noMapVersions') : undefined}
        testId="repin-map-version"
        options={versions.map((v, index) => ({
          id: v.id,
          label: `v${v.version_no} · ${formatDate(v.created_at)}${
            v.id === solution.map_version_id
              ? ` (${t('detail.repin.current')})`
              : index === 0
                ? ` (${t('detail.repin.latest')})`
                : ''
          }`,
          disabled: v.id === solution.map_version_id,
        }))}
      />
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
            {selected.created_by_name ? ` · ${selected.created_by_name}` : ''} · {originLabel(originOf(selected), tc)}
          </Typography>
        </Box>
      )}
    </FormDialogFrame>
  );
}
