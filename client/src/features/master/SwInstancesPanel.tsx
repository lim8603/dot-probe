import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  MenuItem,
  Stack,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import {
  HelpOutline,
  Layers,
  PlayCircle,
  PowerOff,
  StopCircle,
  SyncProblem,
  WarningAmber,
} from '../../components/icons';
import { SwDrillCard } from './swParts';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import EditToggleBar from '../../components/master/EditToggleBar';
import PickField from '../../components/master/PickField';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { installChangeBody, type InstallAddresses, type KeptInstallFields } from './swInstanceBody';
import { useOrganizations } from './useOrganizations';
import {
  SW_INSTANCE_STATES,
  SW_RESTART_POLICIES,
  SW_STATE_COLOR,
  asInstanceState,
  opsGate,
  opsReason,
  type SwControlVerb,
  type SwInstanceState,
  type SwOpsGate,
  type SwRestartPolicy,
} from './swPackageMeta';
import type { SoftwareLink, SwPanelProps } from './softwareScope';
import { FilterSelect, SearchField } from '../../components/master/FilterField';
import { fs } from '../../theme/tokens';
import { MONO_FONT } from '../../theme/theme';
import { formatDateTime } from '../../lib/dateFormat';
import SwAutostartSection from './SwAutostartSection';
import StopFleetDialog from './StopFleetDialog';
import { pairedFleetOf, usePairedFleets } from './usePairedFleets';
import { otherFleetOf, type OtherFleet, type OtherFleetRefusal } from '../settings/pairSettings';
import OtherFleetSeenDialog from './OtherFleetSeenDialog';
import {
  draftOf,
  draftOverride,
  draftValid,
  overrideChanged,
  ownedFields,
  type AutostartDraft,
} from './swAutostart';
import CountChip from '../../components/CountChip';

/**
 * The list state column speaks by shape (icon-map): circle, square, triangle, plug and question
 * mark are distinct silhouettes, with the word in a tooltip. Text chips were too wide and clipped
 * the host name.
 */
const SW_STATE_ICON: Record<SwInstanceState, typeof PlayCircle> = {
  Running: PlayCircle,
  Stopped: StopCircle,
  Unresponsive: WarningAmber,
  Unreachable: PowerOff,
  CrashLoop: SyncProblem,
  Unknown: HelpOutline,
};

type SwInstance = components['schemas']['SwInstance'];
type InstallAutostart = components['schemas']['InstallAutostart'];

/** The install's restart option; an unknown value reads as the default. */
function restartOf(instance: SwInstance): SwRestartPolicy {
  return (SW_RESTART_POLICIES as readonly string[]).includes(instance.restart_policy)
    ? (instance.restart_policy as SwRestartPolicy)
    : 'on_failure';
}
type SwPackage = components['schemas']['SwPackage'];
type SwRelease = components['schemas']['SwRelease'];
type UpsertSwInstance = components['schemas']['UpsertSwInstance'];

/** The ports a solution reaches an install on when it has no address override (ADR-082). */
const DEFAULT_SERVICE_PORT = 21061;
const DEFAULT_CONSOLE_PORT = 8081;

/** Install form; "install package" and "update" open the same form differently. */
interface InstallDraft {
  /** The install it was opened on; hidden while another is picked, as it would go to that one's host. */
  of: string;
  /** Whether the package is fixed. An update is a new version of this package, so it cannot switch packages. */
  lockedPackage: boolean;
  packageId: string;
  version: string;
}

/** One operation asked of an install. */
interface Ask {
  /** The install it was asked on. */
  of: string;
  path: string;
  body?: object;
  successText: string;
  /** Whether it starts a fleet, and how. */
  action?: 'start' | 'install';
  onDone?: () => void;
}

/** What came of an operation, shown on the install it was asked on. */
interface Notice {
  of: string;
  tone: 'success' | 'error';
  text: string;
  /** The other fleet of a pair it was refused for, with what to ask again and the words given so far. */
  refused?: { other: OtherFleetRefusal; ask: Ask; confirmed: string[] };
}

/**
 * Instances tab: the installed-instance layer (see ADR-046).
 *
 * This is the only tab where the ledger says what is running now; the other two are catalogs.
 *
 * # State is observed, not requested
 *
 * A successful operation does not optimistically draw `Running`. The server returns operate ->
 * re-observe -> result in one response, and the panel shows what it received. `Control` can be
 * refused for safety by the layer below, and an optimistic update would erase that refusal.
 *
 * # Organization is usually read-only
 *
 * The organization is set once per host; the host's other installations inherit it from the agent
 * row (see ADR-030). The view supplies `organization_inherited`, and editing opens only when it is
 * false: writing an organization on an inheriting row would store the same fact twice, with no way
 * to tell which is true once they diverge. The server rejects it too.
 */
export default function SwInstancesPanel({
  scope,
  onDrill,
  entry = null,
}: SwPanelProps & { entry?: SoftwareLink | null }) {
  const { t } = useTranslation(['solution', 'common']);
  // Install, start and stop change the host: Administrator and above (server `require_sw_install`).
  const canOperate = usePermission('solution:sw:install');
  // Force stop is one rung higher (Developer only): it is the one operation that skips the safety query.
  const canForceStop = usePermission('solution:forceStop');
  // A link that names a state opens the list narrowed to it, with its row picked; read on mount only.
  const crud = useCrudResource<SwInstance, UpsertSwInstance, KeptInstallFields>(
    'sw-instances',
    entry?.installState ? { search: { state: entry.installState } } : undefined,
  );
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items, entry?.selectId ?? null);
  // The link's row may sort onto a later page (the alarm tab lists every crash loop, read across all
  // pages), and a pick resolves against the rows shown: read it by id so it stays in view with its
  // detail open. Once, on mount, as the link is read.
  const { reveal } = crud;
  const linkRevealed = useRef(false);
  useEffect(() => {
    if (linkRevealed.current || !entry?.selectId) return;
    linkRevealed.current = true;
    void reveal(entry.selectId);
  }, [entry?.selectId, reveal]);
  const { organizations } = useOrganizations();

  const [busy, setBusy] = useState(false);
  const [lastNotice, setNotice] = useState<Notice | null>(null);
  const notice = lastNotice?.of === selectedId ? lastNotice : null;
  const refused = notice?.refused;
  const [paired, readPairedAgain] = usePairedFleets();
  /** The fleet of a pair whose stop is being asked about. */
  const [stopping, setStopping] = useState<OtherFleet | null>(null);
  /** Asking a person whether they saw the refusing fleet stopped. */
  const [askingWord, setAskingWord] = useState(false);
  const [installDraft, setInstall] = useState<InstallDraft | null>(null);
  const install = installDraft?.of === selectedId ? installDraft : null;
  const [orgEdit, setOrgEdit] = useState<string | null>(null);
  const [restartEdit, setRestartEdit] = useState<SwRestartPolicy | null>(null);
  const [addrEdit, setAddrEdit] = useState<InstallAddresses | null>(null);
  const [autostartEdit, setAutostartEdit] = useState<AutostartDraft | null>(null);
  /** The selected install's start options with their package value, and the host's other installs. */
  const [autostart, setAutostart] = useState<{ id: string; detail: InstallAutostart; host: SwInstance[] } | null>(
    null,
  );
  const [autostartTick, setAutostartTick] = useState(0);
  // Force stop cannot be undone, so it asks once more before sending.
  const [confirmKill, setConfirmKill] = useState(false);

  /** Choices for the install form: every package, but only versions that have a build for this host's OS. */
  const [packages, setPackages] = useState<SwPackage[]>([]);
  const [releases, setReleases] = useState<SwRelease[]>([]);

  const { patchFilter, refresh } = crud;
  const onSearchChange = useDebouncedCallback((value: string) => {
    patchFilter('host_name', value);
  });

  // Carry the shell's scope into server filters.
  const { packageId, releaseId } = scope;
  useEffect(() => {
    patchFilter('package_id', packageId ?? '');
  }, [packageId, patchFilter]);
  useEffect(() => {
    patchFilter('release_id', releaseId ?? '');
  }, [releaseId, patchFilter]);

  useEffect(() => {
    void fetchAllPages<SwPackage>('/sw-packages', { sort: 'name:asc' })
      .then(setPackages)
      .catch(() => setPackages([]));
  }, []);

  // Once a package is chosen, fetch only its versions. The old list is dropped during render:
  // calling setState inside the effect cascades renders and leaves another package's versions open
  // for a frame.
  const draftPackageId = install?.packageId ?? '';
  const [releasesOf, setReleasesOf] = useState(draftPackageId);
  if (releasesOf !== draftPackageId) {
    setReleasesOf(draftPackageId);
    if (releases.length > 0) setReleases([]);
  }
  useEffect(() => {
    if (!draftPackageId) return undefined;
    let cancelled = false;
    void fetchAllPages<SwRelease>('/sw-releases', {
      sort: 'created_at:desc',
      filters: { package_id: draftPackageId },
    })
      .then((rows) => {
        if (!cancelled) setReleases(rows);
      })
      .catch(() => {
        if (!cancelled) setReleases([]);
      });
    return () => {
      cancelled = true;
    };
  }, [draftPackageId]);

  // Only an install a host agent starts has start options; the agent row and a row with no agent do not.
  const autostartId = selected?.autostart ? selected.id : null;
  const hostAgentId = selected?.agent_instance_id ?? null;
  useEffect(() => {
    if (!autostartId || !hostAgentId) return undefined;
    let cancelled = false;
    void Promise.all([
      apiClient.get<InstallAutostart>(`/sw-instances/${autostartId}/autostart`),
      fetchAllPages<SwInstance>('/sw-instances', { filters: { agent_instance_id: hostAgentId } }),
    ])
      .then(([detail, host]) => {
        if (!cancelled) setAutostart({ id: autostartId, detail, host });
      })
      .catch(() => {
        if (!cancelled) setAutostart(null);
      });
    return () => {
      cancelled = true;
    };
  }, [autostartId, hostAgentId, autostartTick]);

  /**
   * Runs one operation and then reloads the whole list.
   *
   * The response carries the updated row, but only swapping that one row would be wrong: `observe`
   * also moves the host's other installations (all become `Unreachable` when the host is not
   * reached), and install creates a new row. Patching one row would leave the rest of the screen
   * silently stale.
   *
   * The success text arrives already translated: passing a key would bypass the typed i18n key
   * check and let a typo survive until runtime.
   *
   * A refusal for the pair's other fleet carries that fleet, so the way on is offered beside the
   * words. `confirmed` names the fleets a person saw stopped: the server asks for one at a time, so
   * each is added to those before it, and an operation pressed anew begins with none.
   */
  const run = useCallback(
    (ask: Ask, confirmed: string[] = []) => {
      const { of } = ask;
      setBusy(true);
      setNotice(null);
      void apiClient
        .post<SwInstance>(ask.path, confirmed.length > 0 ? { ...ask.body, confirmed_stopped: confirmed } : ask.body)
        .then(() => {
          setNotice({ of, tone: 'success', text: ask.successText });
          ask.onDone?.();
          refresh();
          readPairedAgain();
        })
        .catch((e: Error) => {
          const other = otherFleetOf(e);
          setNotice({ of, tone: 'error', text: e.message, refused: other ? { other, ask, confirmed } : undefined });
        })
        .finally(() => setBusy(false));
    },
    [refresh, readPairedAgain],
  );

  const state = asInstanceState(selected?.state);
  const editing = orgEdit !== null || restartEdit !== null || addrEdit !== null || autostartEdit !== null;
  // A fetch for the install selected before stays hidden until this one's arrives.
  const autostartShown = autostart && autostart.id === autostartId ? autostart : null;
  const orgEditable = !!selected && !selected.organization_inherited;
  // The agent does not supervise itself, and a row tied to no agent has nobody to take the option.
  const restartEditable =
    !!selected && !selected.agent_id && !!selected.agent_instance_id;

  /**
   * Saves what the edit toggle changed. The organization and the addresses go in one row PUT; the
   * restart option and the start options have their own endpoints.
   */
  async function saveEdits() {
    if (!selected) return;
    const orgChanged = orgEdit !== null && orgEdit !== (selected.organization_id ?? '');
    const addrChanged =
      addrEdit !== null &&
      (addrEdit.service_url.trim() !== (selected.service_url ?? '') ||
        addrEdit.console_url.trim() !== (selected.console_url ?? ''));
    if (orgChanged || addrChanged) {
      const organization = orgChanged ? orgEdit || null : (selected.organization_id ?? null);
      await crud.update(
        selected.id,
        installChangeBody(selected, organization, addrChanged ? addrEdit : null),
      );
    }
    if (restartEdit !== null && restartEdit !== restartOf(selected)) {
      await apiClient.put<SwInstance>(`/sw-instances/${selected.id}/restart-option`, {
        restart_policy: restartEdit,
      });
    }
    if (autostartEdit && autostartShown) {
      const next = draftOverride(autostartEdit, autostartShown.detail.package);
      if (next && overrideChanged(autostartShown.detail.overrides, next)) {
        await apiClient.put<InstallAutostart>(`/sw-instances/${selected.id}/autostart`, next);
        setNotice({ of: selected.id, tone: 'success', text: t('software.autostart.saved', { host: selected.host_name }) });
      }
    }
  }
  function closeEdits() {
    setOrgEdit(null);
    setRestartEdit(null);
    setAddrEdit(null);
    setAutostartEdit(null);
  }
  const gate: SwOpsGate = opsGate(state);
  /** The fleet of a pair the open install form would start again. */
  const restarts = selected && install ? pairedFleetOf(paired, selected, install.packageId) : null;
  // Only the agent (supervisor) row offers installing a new package; other rows offer "update" there instead.
  const isAgentRow = !!selected?.agent_id;
  // Force stop passes three gates: role (`canForceStop` decides whether the button is drawn at
  // all), state (only `Unresponsive`, since it kills a process that runs but does not answer) and
  // binding (only host processes not bound to a robot or equipment, which need the fleet safety
  // query first). The tooltip names whichever gate closed it.
  const machineBound = !!(selected?.robot_instance_id ?? selected?.equipment_id);
  const forceStopOpen = state === 'Unresponsive' && !machineBound;
  const forceStopReason = machineBound
    ? 'machineBound'
    : state === 'Unresponsive'
      ? 'unavailable'
      : 'forceStopState';
  /** Only versions built for this host's OS; the OS alone decides installability. */
  const installableVersions = useMemo(
    () => (selected ? releases.filter((r) => r.os_list.split(',').includes(selected.os)) : []),
    [releases, selected],
  );

  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'host_name',
        headerName: t('software.instances.columns.host'),
        flex: 1,
        minWidth: 120,
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3 }}>
              {String(params.row.organization_name ?? t('organizations.field.unassigned'))}
            </Typography>
            <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
              {String(params.row.host_name)}
              {params.row.host_address ? ` · ${String(params.row.host_address)}` : ''}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'host_kind',
        headerName: t('software.instances.columns.kind'),
        width: 76,
        sortable: false,
        renderCell: (params) => {
          const kind = params.value ? String(params.value) : null;
          const entity =
            (params.row.robot_serial_number as string | null) ??
            (params.row.equipment_name as string | null);
          return (
            <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
              <Typography noWrap sx={{ fontSize: fs.label }}>
                {kind ? t(`software.hostKinds.${kind}`, { defaultValue: kind }) : '—'}
              </Typography>
              {/* Server hosts have no bound robot or equipment, so this line shows `—`. */}
              <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                {entity ?? '—'}
              </Typography>
            </Stack>
          );
        },
      },
      {
        field: 'package_name',
        headerName: t('software.instances.columns.package'),
        flex: 1,
        minWidth: 110,
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: fs.label }}>
              {String(params.value)}
            </Typography>
            <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
              {String(params.row.release_version)} ·{' '}
              {t(`swPackages.os.${String(params.row.os)}`, { defaultValue: String(params.row.os) })}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'state',
        headerName: t('software.instances.columns.state'),
        // Narrow column: header sort and menu buttons are removed because they overflowed into a horizontal scroll. The state filter does the filtering.
        width: 64,
        sortable: false,
        disableColumnMenu: true,
        align: 'center',
        headerAlign: 'center',
        renderCell: (params) => {
          const value = asInstanceState(String(params.value));
          const Icon = SW_STATE_ICON[value];
          const label = t(`software.states.${value}`);
          const tone = SW_STATE_COLOR[value];
          // SvgIcon hides itself from assistive tech unless told otherwise; the glyph is the cell's only word.
          return (
            <Tooltip title={label}>
              <Icon
                fontSize="small"
                color={tone === 'default' ? 'action' : tone}
                role="img"
                aria-label={label}
                aria-hidden={false}
              />
            </Tooltip>
          );
        },
      },
      {
        field: 'autostart',
        headerName: t('software.instances.columns.autostart'),
        width: 76,
        sortable: false,
        disableColumnMenu: true,
        align: 'center',
        headerAlign: 'center',
        // The value the host agent gets; a row no agent starts has none.
        renderCell: (params) => {
          const row = params.row as SwInstance;
          if (!row.autostart) {
            return <Typography sx={{ fontSize: fs.label, color: 'probe.textFaint' }}>—</Typography>;
          }
          const on = row.autostart.enabled;
          return (
            <Stack sx={{ justifyContent: 'center', alignItems: 'center', height: '100%', minWidth: 0 }}>
              <Typography
                sx={{ fontSize: fs.label, fontWeight: on ? 700 : 400, color: on ? 'text.primary' : 'text.secondary' }}
              >
                {on ? t('software.autostart.on') : t('software.autostart.off')}
              </Typography>
              {row.autostart_overridden.length > 0 && (
                <Typography noWrap sx={{ fontSize: fs.help, color: 'primary.main' }}>
                  {t('software.autostart.own')}
                </Typography>
              )}
            </Stack>
          );
        },
      },
    ],
    [t],
  );

  /**
   * Changes or closes the install form. A word that the other fleet was seen stopped would send the
   * install as it was refused, so what offers it goes with the form it was asked from.
   */
  function editInstall(next: InstallDraft | null) {
    setInstall(next);
    if (refused?.ask.action === 'install' && refused.other.remedy === 'confirm') setNotice(null);
  }

  function runVerb(verb: SwControlVerb) {
    if (!selected) return;
    const accepted = {
      Start: t('software.ops.requested.Start'),
      Stop: t('software.ops.requested.Stop'),
      Restart: t('software.ops.requested.Restart'),
    }[verb];
    run({
      of: selected.id,
      path: `/sw-instances/${selected.id}/control`,
      body: { verb },
      successText: accepted,
      action: verb === 'Start' ? 'start' : undefined,
    });
  }

  /**
   * One remote operation button. Closed buttons are disabled, never hidden, so each button keeps
   * its place; the tooltip gives the reason.
   */
  function opButton(
    op: keyof SwOpsGate,
    label: string,
    open: boolean,
    onClick: () => void,
    tone: 'primary' | 'inherit' = 'inherit',
  ) {
    const button = (
      <span>
        <Button
          variant={tone === 'primary' ? 'contained' : 'outlined'}
          color={tone}
          disabled={!open || busy || !canOperate}
          onClick={onClick}
        >
          {label}
        </Button>
      </span>
    );
    if (open) return <span key={op}>{button}</span>;
    return (
      <Tooltip key={op} title={t(`software.opsReason.${opsReason(state, op)}`, { defaultValue: '' })}>
        {button}
      </Tooltip>
    );
  }

  const head = (
    <Stack direction="row" sx={{ alignItems: 'center', gap: 1, minWidth: 0 }}>
      <Typography variant="h6" noWrap>
        {t('software.instances.title')}
      </Typography>
      <CountChip count={crud.total} />
    </Stack>
  );

  return (
    <Stack sx={{ height: '100%', minHeight: 0 }}>
      <Box sx={{ flex: 1, minHeight: 0 }}>
        <MasterDetailLayout
          placeholder={{
            title: t('software.instances.placeholderTitle'),
          }}
          list={
            <CrudTable
              header={head}
              fillHeight
              columns={columns}
              rows={crud.items}
              rowCount={crud.total}
              loading={crud.loading}
              {...grid}
              onRowClick={toggle}
              selectedRowId={selectedId}
              toolbarSlot={
                <>
                  <SearchField placeholder={t('software.instances.searchPlaceholder')} onChange={onSearchChange} />
                  <OrganizationFilter
                    organizations={organizations}
                    value={crud.query.filters.organization_id ?? ''}
                    onChange={(value) => patchFilter('organization_id', value)}
                  />
                  <FilterSelect
                    label={t('software.instances.columns.state')}
                    value={crud.query.filters.state ?? ''}
                    onChange={(value) => patchFilter('state', value)}
                  >
                    <MenuItem value="">{t('swPackages.filter.allStates')}</MenuItem>
                    {SW_INSTANCE_STATES.map((value) => (
                      <MenuItem key={value} value={value}>
                        {t(`software.states.${value}`)}
                      </MenuItem>
                    ))}
                  </FilterSelect>
                </>
              }
            />
          }
          detail={
            selected ? (
              <MasterDetailShell
                title={selected.host_name}
                titleAdornment={
                  <Chip
                    variant="outlined"
                    color={SW_STATE_COLOR[state]}
                    label={t(`software.states.${state}`)}
                  />
                }
                subtitle={selected.host_address ?? undefined}
                editing={editing}
                footer={
                  editing ? (
                    <EditToggleBar
                      onCancel={closeEdits}
                      onSave={() => {
                        setBusy(true);
                        void saveEdits()
                          .then(() => {
                            closeEdits();
                            refresh();
                            setAutostartTick((n) => n + 1);
                          })
                          .catch((e: Error) => setNotice({ of: selected.id, tone: 'error', text: e.message }))
                          .finally(() => setBusy(false));
                      }}
                      saving={busy}
                      saveDisabled={!!autostartEdit && !draftValid(autostartEdit)}
                    />
                  ) : undefined
                }
                onEdit={
                  canOperate
                    ? () => {
                        // Inherited rows keep their host's organization; the server rejects it too.
                        if (orgEditable) setOrgEdit(selected.organization_id ?? '');
                        if (restartEditable) setRestartEdit(restartOf(selected));
                        if (autostartShown) {
                          const { effective, overrides } = autostartShown.detail;
                          setAutostartEdit(draftOf(effective, ownedFields(overrides)));
                        }
                        setAddrEdit({
                          service_url: selected.service_url ?? '',
                          console_url: selected.console_url ?? '',
                        });
                      }
                    : undefined
                }
                attributes={[
                  {
                    label: t('organizations.field.label'),
                    // The value slot renders inside a `<p>` in `MasterDetailShell`: a `Stack` (div) or `Typography`
                    // (p) would nest invalidly. Stack two lines with `<span>`s set to `display: block`.
                    value: selected.organization_inherited ? (
                      <Box component="span" sx={{ display: 'block' }}>
                        {selected.organization_name ?? '—'}
                        <Box
                          component="span"
                          sx={{ display: 'block', fontSize: fs.help, color: 'probe.textFaint' }}
                        >
                          {t('software.instances.orgInherited')}
                        </Box>
                      </Box>
                    ) : (
                      selected.organization_name ?? null
                    ),
                    editor:
                      orgEdit !== null ? (
                        <OrganizationSelect
                          organizations={organizations}
                          value={orgEdit || null}
                          onChange={(value) => setOrgEdit(value ?? '')}
                        />
                      ) : undefined,
                  },
                  { label: t('software.package'), value: selected.package_name },
                  ...(restartEditable
                    ? [
                        {
                          label: t('software.instances.restart.label'),
                          value: (
                            <Tooltip title={t('software.instances.restart.help')}>
                              <span>{t(`software.instances.restart.${restartOf(selected)}`)}</span>
                            </Tooltip>
                          ),
                          editor:
                            restartEdit !== null ? (
                              <TextField
                                select
                                fullWidth
                                size="small"
                                value={restartEdit}
                                onChange={(e) => setRestartEdit(e.target.value as SwRestartPolicy)}
                              >
                                {SW_RESTART_POLICIES.map((policy) => (
                                  <MenuItem key={policy} value={policy}>
                                    {t(`software.instances.restart.${policy}`)}
                                  </MenuItem>
                                ))}
                              </TextField>
                            ) : undefined,
                        },
                      ]
                    : []),
                  { label: t('swPackages.columns.version'), value: selected.release_version },
                  {
                    label: t('software.instances.columns.kind'),
                    value: selected.host_kind
                      ? `${t(`software.hostKinds.${selected.host_kind}`, {
                          defaultValue: selected.host_kind,
                        })}${
                          selected.robot_serial_number || selected.equipment_name
                            ? ` · ${selected.robot_serial_number ?? selected.equipment_name}`
                            : ''
                        }`
                      : null,
                  },
                  {
                    label: t('software.instances.hostOs'),
                    value: t(`swPackages.os.${selected.os}`, { defaultValue: selected.os }),
                  },
                  {
                    label: t('software.instances.installedAt'),
                    value: selected.installed_at ? formatDateTime(selected.installed_at) : null,
                  },
                  // Where a solution reaches this install when the host's default port is not it:
                  // the fleet or order simulator's gRPC, and the fleet's console socket (ADR-082).
                  ...(['service_url', 'console_url'] as const).map((key) => {
                    const fallback = `${selected.host_address ?? selected.host_name}:${
                      key === 'service_url' ? DEFAULT_SERVICE_PORT : `${DEFAULT_CONSOLE_PORT}/ws`
                    }`;
                    return {
                      label: t(`software.instances.address.${key}`),
                      value: selected[key] ? (
                        <Box component="span" sx={{ fontFamily: MONO_FONT }}>
                          {selected[key]}
                        </Box>
                      ) : (
                        t('software.instances.address.default', { value: fallback })
                      ),
                      editor:
                        addrEdit !== null ? (
                          <TextField
                            fullWidth
                            size="small"
                            value={addrEdit[key]}
                            placeholder={fallback}
                            onChange={(e) => setAddrEdit({ ...addrEdit, [key]: e.target.value })}
                            slotProps={{
                              htmlInput: {
                                'data-testid': `sw-instance-${key}`,
                                style: { fontFamily: MONO_FONT },
                              },
                            }}
                          />
                        ) : undefined,
                    };
                  }),
                  { label: t('software.instances.agentVersion'), value: null, pending: true },
                ]}
              >
                {notice && (
                  <Alert
                    severity={notice.tone}
                    variant="outlined"
                    sx={{ fontSize: fs.body, mb: 1.75 }}
                    onClose={() => setNotice(null)}
                  >
                    {notice.text}
                    {refused?.other.former && (
                      <Box sx={{ mt: 1 }}>
                        {t('fleetPairs.installing.former', { host: refused.other.startHost, other: refused.other.host })}
                      </Box>
                    )}
                    {refused?.other.remedy === 'stop' && canOperate && (
                      <Box sx={{ mt: 1 }}>
                        <Button
                          size="small"
                          variant="outlined"
                          color="inherit"
                          data-stop-other-fleet
                          onClick={() => setStopping(refused.other)}
                        >
                          {t('fleetPairs.installing.stopOther', { other: refused.other.host })}
                        </Button>
                      </Box>
                    )}
                    {refused?.other.remedy === 'unheard' && refused.ask.action === 'start' && (
                      <Box sx={{ mt: 1 }} data-turn-off-first>
                        {t('fleetPairs.installing.turnOffFirst', { host: refused.other.startHost, other: refused.other.host })}
                      </Box>
                    )}
                    {refused?.other.remedy === 'confirm' && refused.ask.action && canOperate && (
                      <Box sx={{ mt: 1 }}>
                        {/* A fleet known to be stopped is refused for its records alone: the words above say so. */}
                        {refused.other.records && !refused.other.saysStopped && (
                          <Box sx={{ mb: 1 }}>
                            {t(`fleetPairs.installing.records.${refused.other.records}`, {
                              other: refused.other.host,
                              host: refused.other.startHost,
                            })}
                          </Box>
                        )}
                        <Box sx={{ mb: 1 }}>
                          {t(refused.other.saysStopped ? 'fleetPairs.installing.orTakeOver' : 'fleetPairs.installing.orSeen', {
                            other: refused.other.host,
                            host: refused.other.startHost,
                          })}
                        </Box>
                        <Button
                          size="small"
                          variant="outlined"
                          color="inherit"
                          data-other-fleet-seen
                          disabled={busy}
                          onClick={() => setAskingWord(true)}
                        >
                          {t(`fleetPairs.installing.seen.${refused.ask.action}`)}
                        </Button>
                      </Box>
                    )}
                  </Alert>
                )}
                {askingWord && refused?.ask.action && (
                  <OtherFleetSeenDialog
                    other={refused.other}
                    action={refused.ask.action}
                    onConfirm={() => {
                      setAskingWord(false);
                      run(refused.ask, [...refused.confirmed, refused.other.installId]);
                    }}
                    onClose={() => setAskingWord(false)}
                  />
                )}

                {autostartShown && (
                  <SwAutostartSection
                    base={autostartShown.detail.package}
                    install={{
                      effective: autostartShown.detail.effective,
                      own: ownedFields(autostartShown.detail.overrides),
                    }}
                    draft={autostartEdit}
                    onDraft={setAutostartEdit}
                    chip={
                      !autostartEdit && selected.autostart_overridden.length > 0
                        ? t('software.autostart.ownCount', { count: selected.autostart_overridden.length })
                        : undefined
                    }
                    neighbors={{
                      scope: 'host',
                      rows: autostartShown.host.flatMap((row) =>
                        row.id !== selected.id && row.autostart?.enabled
                          ? [{ name: row.package_name, order: row.autostart.start_order }]
                          : [],
                      ),
                    }}
                  />
                )}

                <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                  {t('software.instances.opsTitle')}
                </Typography>
                <Stack direction="row" spacing={1} sx={{ flexWrap: 'wrap', gap: 1 }}>
                  {opButton(
                    'observe',
                    t('software.ops.observe'),
                    gate.observe,
                    () =>
                      run({
                        of: selected.id,
                        path: `/sw-instances/${selected.id}/observe`,
                        successText: t('software.ops.observed'),
                      }),
                    // On a row nobody has observed, observing is the first step.
                    state === 'Unknown' ? 'primary' : 'inherit',
                  )}
                  {isAgentRow &&
                    opButton('install', t('software.ops.install'), gate.install, () =>
                      editInstall({ of: selected.id, lockedPackage: false, packageId: '', version: '' }),
                    )}
                  {opButton(
                    'start',
                    t('software.ops.start'),
                    gate.start,
                    () => runVerb('Start'),
                    // Start is the one way out of a crash loop.
                    state === 'CrashLoop' ? 'primary' : 'inherit',
                  )}
                  {/* Stop is reversible; red is reserved for force stop. */}
                  {opButton('stop', t('software.ops.stop'), gate.stop, () => {
                    // The other fleet of a pair may or may not take over, so its stop is asked about.
                    if (paired.some((fleet) => fleet.installId === selected.id)) {
                      setStopping({ host: selected.host_name, installId: selected.id });
                    } else runVerb('Stop');
                  })}
                  {opButton('update', t('software.ops.update'), gate.update, () =>
                    editInstall({
                      of: selected.id,
                      lockedPackage: true,
                      packageId: selected.package_id,
                      version: '',
                    }),
                  )}
                  {/*
 * Force stop is drawn for Developer only. Normal stop asks the safety query and honors a
 * refusal; this skips it, so it is not something to reach for in a hurry. Lower roles do not see
 * it at all: a disabled button would suggest it is fine to press given the permission, and it is
 * not. It does not use `opButton` because it is gated by role, state and binding rather than by
 * `SwOpsGate`.
 */}
                  {canForceStop && (
                    <Tooltip
                      title={
                        forceStopOpen ? '' : t(`software.opsReason.${forceStopReason}`)
                      }
                    >
                      <span>
                        <Button
                          variant="outlined"
                          color="error"
                          disabled={!forceStopOpen || busy}
                          onClick={() => setConfirmKill(true)}
                        >
                          {t('software.ops.kill')}
                        </Button>
                      </span>
                    </Tooltip>
                  )}
                </Stack>

                {/* Force stop confirmation: it is irreversible and skips the safety query, so show what will be killed before sending. */}
                <Dialog open={confirmKill} onClose={() => setConfirmKill(false)}>
                  <DialogTitle>{t('software.ops.killConfirmTitle')}</DialogTitle>
                  <DialogContent>
                    <DialogContentText sx={{ whiteSpace: 'pre-line' }}>
                      {t('software.ops.killConfirmBody', {
                        host: selected.host_name,
                        package: selected.package_name,
                      })}
                    </DialogContentText>
                  </DialogContent>
                  <DialogActions>
                    <Button variant="outlined" color="inherit" onClick={() => setConfirmKill(false)}>
                      {t('common:action.cancel')}
                    </Button>
                    <Button
                      color="error"
                      variant="contained"
                      onClick={() => {
                        setConfirmKill(false);
                        run({
                          of: selected.id,
                          path: `/sw-instances/${selected.id}/force-stop`,
                          body: {},
                          successText: t('software.ops.killed'),
                        });
                      }}
                    >
                      {t('software.ops.killConfirmGo')}
                    </Button>
                  </DialogActions>
                </Dialog>

                {stopping && (
                  <StopFleetDialog
                    host={stopping.host}
                    installId={stopping.installId}
                    onStopped={() => {
                      setNotice({
                        of: selected.id,
                        tone: 'success',
                        text:
                          stopping.installId === selected.id
                            ? t('software.ops.requested.Stop')
                            : t('fleetPairs.installing.stopped', { other: stopping.host }),
                      });
                      refresh();
                      readPairedAgain();
                    }}
                    onClose={() => setStopping(null)}
                  />
                )}

                {install && (
                  <Stack
                    spacing={1.5}
                    sx={{
                      mt: 2,
                      p: 1.75,
                      border: '1px solid',
                      borderColor: 'divider',
                      borderRadius: 1.25,
                    }}
                  >
                    {restarts && (
                      <Alert severity="warning" data-install-restarts>
                        {t('fleetPairs.installing.restarts', { host: restarts.host })}
                        {restarts.awaits && ` ${t('fleetPairs.installing.carries')}`}
                      </Alert>
                    )}
                    <Stack direction="row" spacing={1.25} sx={{ flexWrap: 'wrap', gap: 1.25 }}>
                      <PickField
                        value={install.packageId}
                        onChange={(id) => editInstall({ ...install, packageId: id, version: '' })}
                        options={packages.map((pkg) => ({ id: pkg.id, label: pkg.name }))}
                        name={t('software.package')}
                        label={t('software.package')}
                        disabled={install.lockedPackage}
                        sx={{ minWidth: 190, flex: '1 1 190px' }}
                      />
                      {/* The install is asked by version, so the version is the value. */}
                      <PickField
                        value={install.version}
                        onChange={(version) => editInstall({ ...install, version })}
                        options={installableVersions.map((release) => ({ id: release.version, label: release.version }))}
                        name={t('swPackages.columns.version')}
                        label={t('swPackages.columns.version')}
                        sx={{ minWidth: 150, flex: '1 1 150px' }}
                      />
                      <Button
                        variant="contained"
                        disabled={!install.packageId || !install.version || busy}
                        onClick={() => {
                          run({
                            of: selected.id,
                            path: `/sw-instances/${selected.id}/install`,
                            body: { package_id: install.packageId, version: install.version },
                            successText: t('software.ops.installed'),
                            action: 'install',
                            // A refused one keeps its form: it is pressed again once the other fleet stops.
                            onDone: () => setInstall((open) => (open?.of === selected.id ? null : open)),
                          });
                        }}
                      >
                        {t('software.ops.installGo')}
                      </Button>
                      <Button variant="outlined" color="inherit" onClick={() => editInstall(null)}>
                        {t('common:action.cancel')}
                      </Button>
                    </Stack>
                  </Stack>
                )}

                <Typography variant="subtitle2" sx={{ mt: 2.5, mb: 1.25 }}>
                  {t('software.instances.drillTitle')}
                </Typography>
                <Stack direction="row" spacing={1.25} sx={{ flexWrap: 'wrap', gap: 1.25 }}>
                  <SwDrillCard
                    icon={Layers}
                    label={t('software.instances.drillPackage', { name: selected.package_name })}
                    sub={t('software.instances.drillPackageSub')}
                    onClick={() =>
                      onDrill('packages', {
                        packageId: selected.package_id,
                        packageName: selected.package_name,
                        releaseId: undefined,
                        releaseLabel: undefined,
                      })
                    }
                  />
                </Stack>
              </MasterDetailShell>
            ) : null
          }
        />
      </Box>
    </Stack>
  );
}
