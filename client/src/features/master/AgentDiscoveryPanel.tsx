import { useCallback, useEffect, useId, useMemo, useState, type ReactNode } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  FormControlLabel,
  InputLabel,
  MenuItem,
  Stack,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import AdvancedToggle from '../../components/CrudTable/AdvancedToggle';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import { useTranslation } from 'react-i18next';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { ApiError, type components } from '../../api/types';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import { EMPTY_SCAN, WINDOW_SECS, readScan, type MdnsChoice, type ScanDraft } from './agentScan';
import { SW_HOST_KINDS, formatFileSize, type SwHostKind } from './swPackageMeta';
import { MONO_FONT } from '../../theme/theme';
import { SearchField } from '../../components/master/FilterField';
import HintLabel from '../../components/master/HintLabel';
import PickField from '../../components/master/PickField';
import { withUnit } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import { usePermission } from '../auth/usePermission';

type AgentCandidate = components['schemas']['AgentCandidate'];
type ApproveCandidate = components['schemas']['ApproveCandidate'];
type RebindCandidate = components['schemas']['RebindCandidate'];
type SwInstance = components['schemas']['SwInstance'];
type CandidateHostInfo = components['schemas']['CandidateHostInfo'];
type CandidateHostReport = components['schemas']['CandidateHostReport'];
type HostMatch = components['schemas']['HostMatch'];
type SwRelease = components['schemas']['SwRelease'];
type SwReleaseDetail = components['schemas']['SwReleaseDetail'];
type UpsertSwInstance = components['schemas']['UpsertSwInstance'];
type RobotInstance = components['schemas']['RobotInstance'];
type Equipment = components['schemas']['Equipment'];

/**
 * A pickable row in the candidate list, drawn like a table row of the other list screens: a
 * divider under it, the selection tint when picked and the hover tint otherwise. `border: 0` clears
 * the native button border before the divider is drawn.
 */
const ROW_BUTTON_SX = {
  textAlign: 'left',
  font: 'inherit',
  color: 'inherit',
  cursor: 'pointer',
  px: 1.5,
  py: 1,
  border: 0,
  borderBottom: 1,
  borderColor: 'divider',
  '&:hover': { bgcolor: 'action.hover' },
  '&:disabled': { cursor: 'default', opacity: 0.55 },
} as const;

/** What the approve form holds. Kind, entity and organization are decided once per host. */
interface ApproveDraft {
  hostName: string;
  hostKind: SwHostKind;
  robotInstanceId: string;
  equipmentId: string;
  organizationId: string | null;
  releaseId: string;
  /**
   * Manual registration: there is no discovery reply, so a person supplies the address and OS.
   *
   * Discovery approval and manual registration share one form because only the address and OS
   * differ; two forms would let rules such as "the name is a prefill and stays editable" drift apart.
   */
  manual: boolean;
  hostAddress: string;
  /** Manual registration only; on the discovery path the ledger picks the build from the OS the candidate reported. */
  artifactId: string;
  /**
   * Enroll a host that is already enrolled: with another server, or with this one by an approval
   * whose row is gone. The agent refuses otherwise (ADR-047 Amendment 2).
   */
  takeOver: boolean;
}

/** Why an approve, register or rebind button is closed: a key under `software.discovery.blocked`. */
type BlockedReason =
  | 'busy'
  | 'scanning'
  | 'candidate'
  | 'hostName'
  | 'release'
  | 'build'
  | 'robot'
  | 'equipment'
  | 'takeOver'
  | 'enrollAgain'
  | 'rebindTarget';

interface Props {
  /** List card header (title), built by the parent like the other software tabs. */
  head: ReactNode;
  /** Approval added a ledger row; the parent moves to the installed list, which reloads. */
  onApproved: () => void;
}

/**
 * Agent discovery and approval. See ADR-047.
 *
 * The installation list is not built by hand. Solution asks over broadcast and mDNS, each host's
 * `probe-agent` answers, and responders not yet in the ledger show up here.
 *
 * Approval decides three things:
 *
 * - Name: prefilled from the OS host name the agent reports, and editable. Sites clone a fully set
 *   up SSD to build many machines, so every reported name can be identical, and this is the only
 *   place to tell them apart (the agent is a background service with no UI at install time).
 *   Renaming does not break the ledger, which matches on `agent_id`, not the name.
 * - Kind and entity: properties of the host, asked once rather than on every install.
 * - Organization: the owner. It is set once per host and inherited by the host's other
 *   installations (ADR-030).
 */
export default function AgentDiscoveryPanel({ head, onApproved }: Props) {
  const { t } = useTranslation('solution');
  const { organizations } = useOrganizations();
  // Reading the candidate list is open to every role. Scanning is a write of the master group
  // (server `require_master_write`); approving, rebinding and asking a host for its hardware are
  // `require_sw_install`. Both are Administrator and above, and a role without them sees neither
  // the controls nor their entrances (frontend rule 18).
  const canScan = usePermission('solution:write');
  const canApprove = usePermission('solution:sw:install');

  const [candidates, setCandidates] = useState<AgentCandidate[] | null>(null);
  const [scanning, setScanning] = useState(false);
  /** Where and how the next scan asks. Kept on this screen only: the server holds its own setting. */
  const [scan, setScan] = useState<ScanDraft>(EMPTY_SCAN);
  const [scanTuning, setScanTuning] = useState(false);
  const scanRead = readScan(scan);
  const targetsId = useId();
  const [query, setQuery] = useState('');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState<ApproveDraft | null>(null);
  const [approving, setApproving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** The candidate list could not be read, or the last scan failed; what is listed may be old. */
  const [listError, setListError] = useState<{ key: 'listFailed' | 'scanFailed'; detail: string } | null>(null);
  /**
   * The server refused the approval because this host is enrolled with it already, by an approval
   * whose row is gone. The candidate carries no sign of it, so the choice to enroll it again opens
   * only on that refusal.
   */
  const [enrolledBefore, setEnrolledBefore] = useState(false);

  /** Releases offered as the build installed on this host (every package, newest first). */
  const [agentReleases, setAgentReleases] = useState<SwRelease[]>([]);
  const [robots, setRobots] = useState<RobotInstance[]>([]);
  const [equipments, setEquipments] = useState<Equipment[]>([]);
  /** Manual registration only: the OS builds of the chosen release. The ledger points at an artifact. */
  const [builds, setBuilds] = useState<SwReleaseDetail['artifacts']>([]);
  /**
   * Supervisor rows in the ledger, the candidates for rebinding.
   *
   * The server list has no supervisor-only filter, so rows are filtered here. A row carrying
   * `agent_id` is a supervisor, the only kind of row a rebind can move an identity onto.
   */
  const [agentRows, setAgentRows] = useState<SwInstance[]>([]);
  /** Row chosen in rebind mode; `null` while registering a new row. */
  const [rebindTo, setRebindTo] = useState<string | null>(null);
  /**
   * Hardware facts of the chosen candidate.
   *
   * Pulled on selection rather than during the scan for two reasons: discovery replies are
   * unauthenticated broadcasts, so carrying hardware specs would broadcast reconnaissance data, and on
   * a 200-host site one scan would cost 200 round trips. The moment a person picks one is the moment to ask.
   */
  const [hostInfo, setHostInfo] = useState<CandidateHostInfo | null>(null);
  /**
   * Server suggestions that this candidate may be an existing row, from fingerprint matching.
   *
   * Empty is normal: a machine never seen before, or no ledger host has a fingerprint yet.
   * Suggestions only rank rows; a person makes the link.
   */
  const [matches, setMatches] = useState<HostMatch[]>([]);
  const [hostInfoError, setHostInfoError] = useState<string | null>(null);

  const loadCandidates = useCallback(() => {
    void apiClient
      .get<AgentCandidate[]>('/agent-discovery/candidates')
      .then((rows) => {
        setCandidates(rows);
        setListError(null);
      })
      .catch((e: Error) => {
        setCandidates((held) => held ?? []);
        setListError({ key: 'listFailed', detail: e.message });
      });
  }, []);

  useEffect(() => {
    loadCandidates();
    // Choices for the approve form, each read to the end.
    void fetchAllPages<SwRelease>('/sw-releases', { sort: 'created_at:desc' })
      .then(setAgentReleases)
      .catch(() => setAgentReleases([]));
    void fetchAllPages<RobotInstance>('/robot-instances', { sort: 'serial_number:asc' })
      .then(setRobots)
      .catch(() => setRobots([]));
    void fetchAllPages<Equipment>('/equipments', { sort: 'name:asc' })
      .then(setEquipments)
      .catch(() => setEquipments([]));
    void fetchAllPages<SwInstance>('/sw-instances', { sort: 'host_name:asc' })
      .then((rows) => setAgentRows(rows.filter((row) => row.agent_id)))
      .catch(() => setAgentRows([]));
  }, [loadCandidates]);

  function rescan() {
    if (!scanRead.request || scanning || approving) return;
    setScanning(true);
    setListError(null);
    void apiClient
      .post<AgentCandidate[]>('/agent-discovery/scan', scanRead.request)
      .then(setCandidates)
      .catch((e: Error) => setListError({ key: 'scanFailed', detail: e.message }))
      .finally(() => setScanning(false));
  }

  // Drop the previous release's builds during render; clearing them in an effect would leave
  // another release's OS list open for one frame.
  const buildsOf = draft?.manual ? draft.releaseId : '';
  const [loadedBuildsOf, setLoadedBuildsOf] = useState(buildsOf);
  if (loadedBuildsOf !== buildsOf) {
    setLoadedBuildsOf(buildsOf);
    if (builds.length > 0) setBuilds([]);
  }
  useEffect(() => {
    if (!buildsOf) return undefined;
    let cancelled = false;
    void apiClient
      .get<SwReleaseDetail>(`/sw-releases/${buildsOf}`)
      .then((detail) => {
        if (!cancelled) setBuilds(detail.artifacts);
      })
      .catch(() => {
        if (!cancelled) setBuilds([]);
      });
    return () => {
      cancelled = true;
    };
  }, [buildsOf]);

  const shown = useMemo(() => {
    const rows = candidates ?? [];
    const q = query.trim().toLowerCase();
    if (!q) return rows;
    return rows.filter((c) => `${c.host_name} ${c.host_address}`.toLowerCase().includes(q));
  }, [candidates, query]);

  const selected = shown.find((c) => c.agent_id === selectedId) ?? null;

  // Ask the chosen candidate for its hardware facts. Cloned candidates are skipped: it is unknown
  // which machine answered, so the reply cannot serve as a fingerprint.
  const askedOf = canApprove && selected && selected.clone_addresses.length === 0 ? selected.agent_id : '';
  const [loadedInfoOf, setLoadedInfoOf] = useState(askedOf);
  if (loadedInfoOf !== askedOf) {
    setLoadedInfoOf(askedOf);
    if (hostInfo) setHostInfo(null);
    if (hostInfoError) setHostInfoError(null);
    if (matches.length > 0) setMatches([]);
  }
  useEffect(() => {
    if (!askedOf) return undefined;
    let cancelled = false;
    void apiClient
      .post<CandidateHostReport>(
        `/agent-discovery/candidates/${encodeURIComponent(askedOf)}/host-info`,
      )
      .then((report) => {
        if (cancelled) return;
        setHostInfo(report.info);
        setMatches(report.matches);
        // Open the rebind side when the server suggests a match. A new row is the default, but a
        // server suggestion should be seen first.
        if (report.matches.length > 0) setRebindTo(report.matches[0].instance_id);
      })
      .catch((e: Error) => {
        // A failed query is not a defect (the host may have gone down after the scan) and does not
        // block approval: specs inform the decision, they do not gate it.
        if (!cancelled) setHostInfoError(e.message);
      });
    return () => {
      cancelled = true;
    };
  }, [askedOf]);

  const emptyDraft = (hostName: string, manual: boolean): ApproveDraft => ({
    hostName,
    // A name like `r-12` is guessed to be a robot; it is only a guess the person can change.
    hostKind: /^r-?\d/i.test(hostName) ? 'Robot' : 'Server',
    robotInstanceId: '',
    equipmentId: '',
    organizationId: null,
    releaseId: '',
    manual,
    hostAddress: '',
    artifactId: '',
    takeOver: false,
  });

  function pick(candidate: AgentCandidate) {
    setSelectedId(candidate.agent_id);
    setError(null);
    setEnrolledBefore(false);
    setRebindTo(null);
    // Prefill; machines built from a cloned image may all report the same name.
    setDraft(emptyDraft(candidate.host_name, false));
  }

  function openManual() {
    setSelectedId(null);
    setError(null);
    setEnrolledBefore(false);
    setRebindTo(null);
    setDraft(emptyDraft('', true));
  }

  /** `POST …/rebind`: this candidate is that existing ledger row. */
  function rebind() {
    if (!selected || !rebindTo) return;
    setApproving(true);
    setError(null);
    void apiClient
      .post(`/agent-discovery/candidates/${encodeURIComponent(selected.agent_id)}/rebind`, {
        instance_id: rebindTo,
      } satisfies RebindCandidate)
      .then(() => {
        setRebindTo(null);
        finish();
      })
      .catch((e: Error) => setError(e.message))
      .finally(() => setApproving(false));
  }

  function finish() {
    setSelectedId(null);
    setDraft(null);
    loadCandidates();
    onApproved();
  }

  function submit() {
    if (!draft) return;
    setApproving(true);
    setError(null);
    const robotId = draft.hostKind === 'Robot' ? draft.robotInstanceId || null : null;
    const equipmentId = draft.hostKind === 'Equipment' ? draft.equipmentId || null : null;

    // Manual registration cannot use the approve path because there is no candidate. The row is
    // created directly with an empty `agent_id`, so remote operations stay closed for it (the server
    // answers 409). That is a fact of the row, not a defect.
    const request = draft.manual
      ? apiClient.post('/sw-instances', {
          artifact_id: draft.artifactId,
          host_name: draft.hostName.trim(),
          host_address: draft.hostAddress.trim() || null,
          host_kind: draft.hostKind,
          // No agent to inherit from, so the row carries the organization itself (exception in ADR-030).
          organization_id: draft.organizationId,
          robot_instance_id: robotId,
          equipment_id: equipmentId,
        } satisfies UpsertSwInstance)
      : apiClient.post(
          `/agent-discovery/candidates/${encodeURIComponent(selected?.agent_id ?? '')}/approve`,
          {
            release_id: draft.releaseId,
            organization_id: draft.organizationId,
            host_name: draft.hostName.trim() || null,
            host_kind: draft.hostKind,
            robot_instance_id: robotId,
            equipment_id: equipmentId,
            take_over: draft.takeOver,
          } satisfies ApproveCandidate,
        );

    void request
      .then(finish)
      .catch((e: Error) => {
        if (e instanceof ApiError && e.problem?.reason_code === 'agent.enrolled_here_before') {
          setEnrolledBefore(true);
        } else {
          setError(e.message);
        }
      })
      .finally(() => setApproving(false));
  }

  // `null` when the button is open. The first missing input is named, so the tooltip says what to do next.
  const submitBlocked = ((): BlockedReason | null => {
    if (!draft) return null;
    if (approving) return 'busy';
    // Its answer replaces the candidates, and could take this one off the screen with the refusal.
    if (!draft.manual && scanning) return 'scanning';
    if (!draft.hostName.trim()) return 'hostName';
    if (!draft.manual && !selected) return 'candidate';
    if (!draft.releaseId) return 'release';
    if (draft.manual && !draft.artifactId) return 'build';
    if (draft.hostKind === 'Robot' && !draft.robotInstanceId) return 'robot';
    if (draft.hostKind === 'Equipment' && !draft.equipmentId) return 'equipment';
    if (!draft.manual && selected?.owned_elsewhere && !draft.takeOver) return 'takeOver';
    if (!draft.manual && enrolledBefore && !draft.takeOver) return 'enrollAgain';
    return null;
  })();
  const rebindBlocked: BlockedReason | null = approving ? 'busy' : scanning ? 'scanning' : !rebindTo ? 'rebindTarget' : null;

  // Same frame as the installed list: list card on the left, detail card on the right (empty until a pick).
  return (
    <MasterDetailLayout
      placeholder={{
        title: t('software.discovery.pickTitle'),
      }}
      list={
        <Stack spacing={1} sx={{ flex: 1, minHeight: 0, px: 1, py: 1 }}>
          {head}
            {canScan && (
              <Stack
                component="form"
                noValidate
                sx={{ flex: 'none', pt: 0.5 }}
                onSubmit={(e) => {
                  e.preventDefault();
                  rescan();
                }}
              >
                {/* The label stands outside the field, so the button lines up with the input and not with the label. */}
                <InputLabel htmlFor={targetsId} error={scanRead.badTarget !== null}>
                  <HintLabel
                    label={t('software.discovery.scanTargets')}
                    hint={t('software.discovery.scanTargetsHelp')}
                  />
                </InputLabel>
                <Stack direction="row" spacing={1} sx={{ alignItems: 'flex-start' }}>
                  <TextField
                    fullWidth
                    id={targetsId}
                    placeholder={t('software.discovery.scanTargetsEmpty')}
                    value={scan.targets}
                    onChange={(e) => setScan({ ...scan, targets: e.target.value })}
                    error={scanRead.badTarget !== null}
                    helperText={
                      scanRead.badTarget !== null
                        ? t('software.discovery.scanTargetInvalid', { target: scanRead.badTarget })
                        : undefined
                    }
                  />
                  <Button
                    type="submit"
                    variant="outlined"
                    color="inherit"
                    disabled={scanning || approving || !scanRead.request}
                    sx={{ flex: 'none' }}
                  >
                    {t(scanning ? 'software.discovery.scanning' : 'software.discovery.rescan')}
                  </Button>
                </Stack>
                <Box>
                  {/* Folded, it still says that a setting under it is in force. */}
                  <AdvancedToggle
                    open={scanTuning}
                    label={
                      scanRead.tuned > 0
                        ? t('software.discovery.scanTunedCount', { count: scanRead.tuned })
                        : t('software.discovery.scanTuning')
                    }
                    onToggle={() => setScanTuning((open) => !open)}
                  />
                </Box>
                {(scanTuning || scanRead.badPort || scanRead.badWindow) && (
                  <Stack direction="row" spacing={1} sx={{ alignItems: 'flex-start', pt: 0.5 }}>
                    <TextField
                      fullWidth
                      label={t('software.discovery.scanPort')}
                      placeholder={t('software.discovery.scanServerSetting')}
                      value={scan.port}
                      onChange={(e) => setScan({ ...scan, port: e.target.value })}
                      error={scanRead.badPort}
                      helperText={scanRead.badPort ? t('software.discovery.scanPortInvalid') : undefined}
                      slotProps={{ htmlInput: { inputMode: 'numeric' } }}
                    />
                    <TextField
                      fullWidth
                      {...withUnit(t('software.discovery.scanWindow'), {
                        htmlInput: { inputMode: 'decimal' },
                      })}
                      placeholder={t('software.discovery.scanServerSetting')}
                      value={scan.windowSecs}
                      onChange={(e) => setScan({ ...scan, windowSecs: e.target.value })}
                      error={scanRead.badWindow}
                      helperText={scanRead.badWindow ? t('software.discovery.scanWindowInvalid', WINDOW_SECS) : undefined}
                    />
                    <TextField
                      select
                      fullWidth
                      label={t('software.discovery.scanMdns')}
                      value={scan.mdns}
                      onChange={(e) => setScan({ ...scan, mdns: e.target.value as MdnsChoice })}
                    >
                      <MenuItem value="server">{t('software.discovery.scanServerSetting')}</MenuItem>
                      <MenuItem value="on">{t('software.discovery.scanMdnsOn')}</MenuItem>
                      <MenuItem value="off">{t('software.discovery.scanMdnsOff')}</MenuItem>
                    </TextField>
                  </Stack>
                )}
              </Stack>
            )}
            {/* An approval's answer is about the host on screen, so nothing takes that one away until it comes. */}
            <SearchField
              placeholder={t('software.discovery.searchPlaceholder')}
              onChange={setQuery}
              block
              disabled={approving}
            />

            {listError && (
              <Alert severity="error" variant="outlined" sx={{ flex: 'none', fontSize: fs.body }}>
                {t(`software.discovery.${listError.key}`, { detail: listError.detail })}
              </Alert>
            )}

            {candidates === null ? (
              <Typography variant="body2" color="text.secondary">
                {t('swPackages.detail.familyLoading')}
              </Typography>
            ) : candidates.length === 0 && listError ? null : shown.length === 0 ? (
              <Typography variant="body2" color="text.secondary" sx={{ px: 0.5, py: 1 }}>
                {t('software.discovery.empty')}
              </Typography>
            ) : (
              <Stack sx={{ overflowY: 'auto', minHeight: 0 }}>
                {shown.map((candidate) => (
                  <Box
                    key={candidate.agent_id}
                    component="button"
                    type="button"
                    disabled={approving}
                    onClick={() => pick(candidate)}
                    aria-pressed={candidate.agent_id === selectedId}
                    sx={[ROW_BUTTON_SX, { bgcolor: candidate.agent_id === selectedId ? 'action.selected' : 'transparent' }]}
                  >
                    <Stack direction="row" spacing={1} sx={{ alignItems: 'center', flexWrap: 'wrap' }}>
                      <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 600 }}>
                        {candidate.host_name}
                      </Typography>
                      {/*
                       * One state per row, by precedence. Cloned: the same id answered from several addresses
                       * (machines cloned from one SSD), which blocks approval. Owned elsewhere: approving needs a
                       * take-over. Otherwise whether the ledger already has it.
                       */}
                      {candidate.clone_addresses.length > 0 ? (
                        <Chip
                          color="warning"
                          label={t('software.discovery.clonedChip', {
                            count: candidate.clone_addresses.length + 1,
                          })}
                        />
                      ) : candidate.owned_elsewhere ? (
                        <Chip
                          color="warning"
                          label={t('software.discovery.ownedElsewhereChip', {
                            server: candidate.owner_server_name ?? '',
                          })}
                        />
                      ) : (
                        <Chip
                          variant="outlined"
                          label={t(
                            candidate.already_registered
                              ? 'software.discovery.registered'
                              : 'software.discovery.unregistered',
                          )}
                        />
                      )}
                    </Stack>
                    {/*
                     * The channel that saw it rides on the address line: seen only over mDNS means broadcast is
                     * blocked, and the reverse means multicast is blocked.
                     */}
                    <Typography
                      sx={{
                        fontSize: fs.help,
                        color: 'probe.textFaint',
                        fontFamily: MONO_FONT,
                      }}
                    >
                      {[candidate.host_address, candidate.os, `agent ${candidate.agent_version}`, ...candidate.via].join(' · ')}
                    </Typography>
                  </Box>
                ))}
              </Stack>
            )}

            {/*
             * Broadcast does not cross subnets and some sites block multicast, so hosts with a known
             * address are registered by hand here (ADR-047).
             */}
            {canApprove && (
              <Box
                component="button"
                type="button"
                disabled={approving}
                onClick={openManual}
                aria-pressed={Boolean(draft?.manual)}
                sx={[ROW_BUTTON_SX, { flex: 'none', bgcolor: draft?.manual ? 'action.selected' : 'transparent' }]}
              >
                <Typography sx={{ fontSize: fs.body, fontWeight: 600 }}>
                  + {t('software.discovery.manualTitle')}
                </Typography>
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                  {t('software.discovery.manualDescription')}
                </Typography>
              </Box>
            )}
        </Stack>
      }
      detail={
        draft ? (
          <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', p: 2.5 }}>
            {selected && selected.clone_addresses.length > 0 ? (
              // Cloned candidates never open the approve form. The server rejects them with 409 too, but
              // blocking only at the end would leave the operator unsure what went wrong, so this states the
              // diagnosis and how to fix it.
              <Stack spacing={1.5}>
                <Alert severity="warning" variant="outlined" sx={{ fontSize: fs.body }}>
                  {t('software.discovery.clonedTitle')}
                </Alert>
                <Typography sx={{ fontSize: fs.label, color: 'text.secondary', lineHeight: 1.7 }}>
                  {t('software.discovery.clonedBody')}
                </Typography>
                <Box>
                  <Typography
                    sx={{
                      fontSize: fs.help,
                      fontWeight: 600,
                      color: 'probe.textFaint',
                      mb: 0.5,
                    }}
                  >
                    {t('software.discovery.clonedAddresses')}
                  </Typography>
                  {[selected.host_address, ...selected.clone_addresses].map((address) => (
                    <Typography key={address} sx={{ fontSize: fs.label, fontFamily: MONO_FONT }}>
                      {address}
                    </Typography>
                  ))}
                </Box>
                <Typography sx={{ fontSize: fs.label, color: 'text.secondary', lineHeight: 1.7 }}>
                  {t('software.discovery.clonedFix')}
                </Typography>
              </Stack>
            ) : (
              <Stack spacing={2}>
                {/* A role that cannot approve reads the candidate here; the form below is not shown to it. */}
                {!canApprove && selected && (
                  <Box>
                    <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 600 }}>{selected.host_name}</Typography>
                    <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint', fontFamily: MONO_FONT }}>
                      {selected.host_address} · {selected.os} · agent {selected.agent_version}
                    </Typography>
                  </Box>
                )}

                {error && (
                  <Alert severity="error" variant="outlined" sx={{ fontSize: fs.body }}>
                    {error}
                  </Alert>
                )}

                {/*
                 * Another server holds this host. Said up front rather than as the server's 409: the
                 * person decides whether to take it, knowing that server loses it.
                 */}
                {!draft.manual && selected?.owned_elsewhere && (
                  <Stack spacing={1}>
                    <Alert severity="warning" variant="outlined" sx={{ fontSize: fs.body }}>
                      {t('software.discovery.ownedElsewhereTitle', {
                        server: selected.owner_server_name ?? '',
                      })}
                    </Alert>
                    <Typography sx={{ fontSize: fs.label, color: 'text.secondary', lineHeight: 1.7 }}>
                      {t('software.discovery.ownedElsewhereBody')}
                    </Typography>
                    {canApprove && (
                      <FormControlLabel
                        control={
                          <Checkbox
                            checked={draft.takeOver}
                            onChange={(e) => setDraft({ ...draft, takeOver: e.target.checked })}
                          />
                        }
                        label={t('software.discovery.takeOver')}
                      />
                    )}
                  </Stack>
                )}

                {/* Enrolled here by an approval whose row is gone: enrolling it again is the way through. */}
                {!draft.manual && enrolledBefore && !selected?.owned_elsewhere && (
                  <Stack spacing={1}>
                    <Alert severity="warning" variant="outlined" sx={{ fontSize: fs.body }}>
                      {t('software.discovery.enrolledBeforeTitle')}
                    </Alert>
                    <Typography sx={{ fontSize: fs.label, color: 'text.secondary', lineHeight: 1.7 }}>
                      {t('software.discovery.enrolledBeforeBody')}
                    </Typography>
                    <FormControlLabel
                      control={
                        <Checkbox
                          checked={draft.takeOver}
                          onChange={(e) => setDraft({ ...draft, takeOver: e.target.checked })}
                        />
                      }
                      label={t('software.discovery.enrollAgain')}
                    />
                  </Stack>
                )}

                {/* Hardware facts of this host. Approval does not require them; they inform the decision. */}
                {!draft.manual && (hostInfo || hostInfoError) && (
                  <Box>
                    <Typography sx={{ fontSize: fs.help, fontWeight: 600, color: 'probe.textFaint', mb: 0.75 }}>
                      {t('software.discovery.hostInfoTitle')}
                    </Typography>
                    {hostInfoError ? (
                      <Typography sx={{ fontSize: fs.label, color: 'text.secondary', lineHeight: 1.6 }}>
                        {t('software.discovery.hostInfoUnavailable', { detail: hostInfoError })}
                      </Typography>
                    ) : (
                      hostInfo && (
                        <Box
                          sx={{
                            display: 'grid',
                            gridTemplateColumns: 'repeat(auto-fit, minmax(140px, 1fr))',
                            gap: '10px 16px',
                          }}
                        >
                          {[
                            // Arch first: it is the only value that decides which build installs.
                            [t('software.discovery.arch'), `${hostInfo.os} · ${hostInfo.arch}`],
                            [t('software.discovery.osName'), hostInfo.os_name || hostInfo.os_version],
                            [t('software.discovery.cpu'), hostInfo.cpu_model],
                            [
                              t('software.discovery.cores'),
                              t('software.discovery.coresValue', { count: hostInfo.core_count }),
                            ],
                            [
                              t('software.discovery.memory'),
                              formatFileSize(hostInfo.memory_total_bytes),
                            ],
                            [t('software.discovery.disk'), formatFileSize(hostInfo.disk_total_bytes)],
                          ].map(([label, value]) => (
                            <Box key={label} sx={{ minWidth: 0 }}>
                              <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                                {label}
                              </Typography>
                              <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 500 }}>
                                {value || '—'}
                              </Typography>
                            </Box>
                          ))}
                          {hostInfo.mac_addresses.length > 0 && (
                            <Box sx={{ gridColumn: '1 / -1', minWidth: 0 }}>
                              <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                                {t('software.discovery.macs')}
                              </Typography>
                              <Typography
                                sx={{ fontSize: fs.help, fontFamily: MONO_FONT, wordBreak: 'break-all' }}
                              >
                                {hostInfo.mac_addresses.join(' · ')}
                              </Typography>
                            </Box>
                          )}
                        </Box>
                      )
                    )}
                  </Box>
                )}

                {/*
                 * New row or rebind to an existing one. A host that lost its identity file answers with a new
                 * id although it is the same machine. Approving it as new leaves the old row a dead end (forever
                 * `Unreachable`, its installations stranded, undeletable because of foreign keys).
                 */}
                {canApprove && !draft.manual && (
                  <Box>
                    <Typography
                      sx={{
                        fontSize: fs.label,
                        fontWeight: 600,
                        color: 'text.secondary',
                        mb: 0.75,
                      }}
                    >
                      {t('software.discovery.bindMode')}
                    </Typography>
                    <ToggleButtonGroup
                      exclusive
                      value={rebindTo === null ? 'new' : 'rebind'}
                      onChange={(_, next: 'new' | 'rebind' | null) => {
                        if (!next) return;
                        setError(null);
                        setRebindTo(next === 'new' ? null : '');
                      }}
                    >
                      <ToggleButton value="new" sx={{ px: 2 }}>
                        {t('software.discovery.bindNew')}
                      </ToggleButton>
                      <ToggleButton value="rebind" sx={{ px: 2 }}>
                        {t('software.discovery.bindExisting')}
                      </ToggleButton>
                    </ToggleButtonGroup>
                  </Box>
                )}

                {!canApprove ? null : rebindTo !== null ? (
                  <>
                    {/*
                     * Row the server matched by fingerprint, shown with its reasons: a bare score gives a person
                     * nothing to judge whether to trust it.
                     */}
                    {matches.length > 0 && (
                      <Alert severity="info" variant="outlined" sx={{ fontSize: fs.body }}>
                        {t('software.discovery.matchFound', {
                          name: matches[0].host_name,
                          reasons: matches[0].reasons
                            .map((r) =>
                              r.startsWith('mac:')
                                ? t('software.discovery.reasonMac', { count: Number(r.slice(4)) })
                                : t(`software.discovery.reason.${r}`, { defaultValue: r }),
                            )
                            .join(' · '),
                        })}
                      </Alert>
                    )}
                    <PickField
                      required
                      name={t('software.discovery.rebindTarget')}
                      label={<HintLabel label={t('software.discovery.rebindTarget')} hint={t('software.discovery.rebindHelp')} />}
                      value={rebindTo}
                      onChange={setRebindTo}
                      options={agentRows
                        // A different OS means a different machine, not a lost identity. The server rejects it for the
                        // same reason, so it is not offered.
                        .filter((row) => row.os === selected?.os)
                        // Suggested rows first, so a 200-host site never has to scan the list by eye.
                        .sort((a, b) => {
                          const rank = (id: string) => {
                            const at = matches.findIndex((m) => m.instance_id === id);
                            return at === -1 ? Number.MAX_SAFE_INTEGER : at;
                          };
                          return rank(a.id) - rank(b.id);
                        })
                        .map((row) => ({
                          id: row.id,
                          label: `${matches.some((m) => m.instance_id === row.id) ? '★ ' : ''}${row.host_name}`,
                          hint: `${row.package_name} ${row.release_version}`,
                        }))}
                    />
                    <Stack direction="row" spacing={1.5} sx={{ alignItems: 'center' }}>
                      {/* A disabled button receives no pointer events, so the span carries the tooltip. */}
                      <Tooltip
                        placement="top"
                        title={rebindBlocked ? t(`software.discovery.blocked.${rebindBlocked}`) : ''}
                      >
                        <span>
                          <Button variant="contained" disabled={rebindBlocked !== null} onClick={rebind}>
                            {t(approving ? 'software.discovery.approving' : 'software.discovery.rebind')}
                          </Button>
                        </span>
                      </Tooltip>
                    </Stack>
                    <Typography sx={{ fontSize: fs.caption, color: 'probe.textFaint', lineHeight: 1.7 }}>
                      {t('software.discovery.rebindNote')}
                    </Typography>
                  </>
                ) : (
                  <>
                    <TextField
                      fullWidth
                      required
                      label={<HintLabel label={t('software.discovery.hostName')} hint={t('software.discovery.hostNameHelp')} />}
                      value={draft.hostName}
                      onChange={(e) => setDraft({ ...draft, hostName: e.target.value })}
                    />
                    {draft.manual && (
                      <TextField
                        fullWidth
                        label={<HintLabel label={t('software.discovery.hostAddress')} hint={t('software.discovery.hostAddressHelp')} />}
                        placeholder="10.20.4.11:47412"
                        value={draft.hostAddress}
                        onChange={(e) => setDraft({ ...draft, hostAddress: e.target.value })}
                      />
                    )}
                    <Box>
                      <Typography
                        sx={{
                          fontSize: fs.label,
                          fontWeight: 600,
                          color: 'text.secondary',
                          mb: 0.75,
                        }}
                      >
                        {t('software.instances.columns.kind')}
                      </Typography>
                      <ToggleButtonGroup
                        exclusive
                        value={draft.hostKind}
                        onChange={(_, next: SwHostKind | null) =>
                          next &&
                          setDraft({
                            ...draft,
                            hostKind: next,
                            robotInstanceId: '',
                            equipmentId: '',
                          })
                        }
                      >
                        {SW_HOST_KINDS.map((kind) => (
                          <ToggleButton key={kind} value={kind} sx={{ px: 2 }}>
                            {t(`software.hostKinds.${kind}`)}
                          </ToggleButton>
                        ))}
                      </ToggleButtonGroup>
                    </Box>
                    {draft.hostKind === 'Robot' && (
                      <PickField
                        required
                        name={t('software.discovery.robot')}
                        label={t('software.discovery.robot')}
                        value={draft.robotInstanceId}
                        onChange={(id) => setDraft({ ...draft, robotInstanceId: id })}
                        options={robots.map((robot) => ({ id: robot.id, label: robot.serial_number }))}
                      />
                    )}
                    {draft.hostKind === 'Equipment' && (
                      <PickField
                        required
                        name={t('software.discovery.equipment')}
                        label={t('software.discovery.equipment')}
                        value={draft.equipmentId}
                        onChange={(id) => setDraft({ ...draft, equipmentId: id })}
                        options={equipments.map((equipment) => ({ id: equipment.id, label: equipment.name }))}
                      />
                    )}
                    <PickField
                      required
                      name={t('software.discovery.release')}
                      label={
                        <HintLabel
                          label={t('software.discovery.release')}
                          hint={t(
                            draft.manual
                              ? 'software.discovery.releaseManualHelp'
                              : 'software.discovery.releaseHelp',
                          )}
                        />
                      }
                      value={draft.releaseId}
                      onChange={(id) => setDraft({ ...draft, releaseId: id, artifactId: '' })}
                      options={agentReleases.map((release) => ({
                        id: release.id,
                        label: `${release.package_name} ${release.version}`,
                      }))}
                    />
                    {/*
                     * The discovery path lets the ledger pick the build from the OS the candidate reported; a
                     * manual row has no such report, so the OS is chosen here.
                     */}
                    {draft.manual && (
                      <TextField
                        select
                        fullWidth
                        required
                        disabled={!draft.releaseId}
                        label={t('software.instances.hostOs')}
                        value={draft.artifactId}
                        onChange={(e) => setDraft({ ...draft, artifactId: e.target.value })}
                      >
                        {builds.map((build) => (
                          <MenuItem key={build.id} value={build.id}>
                            {t(`swPackages.os.${build.os}`, {
                              defaultValue: build.os,
                            })}
                          </MenuItem>
                        ))}
                      </TextField>
                    )}
                    <OrganizationSelect
                      organizations={organizations}
                      value={draft.organizationId}
                      onChange={(value) => setDraft({ ...draft, organizationId: value })}
                      hint={t(
                        draft.manual
                          ? 'software.discovery.organizationManualHelp'
                          : 'software.discovery.organizationHelp',
                      )}
                    />
                    <Stack direction="row" spacing={1.5} sx={{ alignItems: 'center' }}>
                      <Tooltip
                        placement="top"
                        title={submitBlocked ? t(`software.discovery.blocked.${submitBlocked}`) : ''}
                      >
                        <span>
                          <Button variant="contained" disabled={submitBlocked !== null} onClick={submit}>
                            {t(
                              approving
                                ? 'software.discovery.approving'
                                : draft.manual
                                  ? 'software.discovery.registerManual'
                                  : 'software.discovery.approve',
                            )}
                          </Button>
                        </span>
                      </Tooltip>
                      <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                        {t('software.discovery.approveHint')}
                      </Typography>
                    </Stack>
                    {draft.manual && (
                      <Typography
                        sx={{
                          fontSize: fs.caption,
                          color: 'probe.textFaint',
                          lineHeight: 1.6,
                        }}
                      >
                        {t('software.discovery.noteManualNoAgent')}
                      </Typography>
                    )}
                  </>
                )}
              </Stack>
            )}
          </Box>
        ) : null
      }
    />
  );
}
