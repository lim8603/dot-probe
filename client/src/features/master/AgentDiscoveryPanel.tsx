import { useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  MenuItem,
  Stack,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import { useTranslation } from 'react-i18next';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import { SW_HOST_KINDS, formatFileSize, type SwHostKind } from './swPackageMeta';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';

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

/** 승인 폼이 든 것. 분류·개체·조직은 **호스트당 한 번** 정해진다. */
interface ApproveDraft {
  hostName: string;
  hostKind: SwHostKind;
  robotInstanceId: string;
  equipmentId: string;
  organizationId: string | null;
  releaseId: string;
  /**
   * 손으로 넣는 경로다 — 발견 응답이 없으니 **주소와 OS 를 사람이 준다.**
   *
   * 발견 승인과 폼이 거의 같아 한 벌로 두었다. 다른 것은 둘뿐이고(주소 · OS),
   * 둘로 갈라 두면 *"이름은 프리필이고 고칠 수 있다"* 같은 규칙이 두 곳에서
   * 따로 늙는다.
   */
  manual: boolean;
  hostAddress: string;
  /** 수동 등록에서만 — 발견 경로는 후보가 알린 OS 로 원장이 집는다. */
  artifactId: string;
}

interface Props {
  /** 목록 카드 머리 — 등록본 목록과 같은 제목 · 세그먼트 줄(부모가 한 벌로 만든다). */
  head: ReactNode;
  /** 승인이 끝나 원장이 늘었다 — 등록본 목록을 다시 받는다. */
  onApproved: () => void;
}

/**
 * agent 발견 · 승인 (TASK-160 슬라이스 2 · ADR-047).
 *
 * 인스턴스 목록을 **손으로 만들지 않는다.** Solution 이 브로드캐스트·mDNS 로
 * 묻고, 각 호스트의 `probe-agent` 가 답한다. 목록에 없는 응답자가 여기 뜬다.
 *
 * # 승인이 정하는 셋
 *
 * **이름** — agent 가 알린 OS 호스트명을 **프리필**로 채우고 사람이 고칠 수 있다.
 * 현장은 OS 세팅을 마친 SSD 를 통째로 복제해 여러 대를 만들기 때문에 **알려 오는
 * 이름이 전부 같을 수 있고**(Master #146), 갈라 줄 자리가 여기뿐이다 — agent 는
 * 백그라운드 서비스라 설치 시점에 물을 창이 없다. 고쳐도 원장은 안 깨진다:
 * 대조 열쇠는 이름이 아니라 `agent_id` 다(0032).
 *
 * **분류와 개체** — 호스트의 성질이라 한 번만 묻는다. 설치할 때마다 되묻지 않는다.
 *
 * **조직** — 소유자다. 호스트 하나에 한 번 붙고 같은 호스트의 다른 설치본이
 * 상속한다(ADR-030 Amendment 1).
 */
export default function AgentDiscoveryPanel({ head, onApproved }: Props) {
  const { t } = useTranslation('solution');
  const { organizations } = useOrganizations();

  const [candidates, setCandidates] = useState<AgentCandidate[] | null>(null);
  const [scanning, setScanning] = useState(false);
  const [query, setQuery] = useState('');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState<ApproveDraft | null>(null);
  const [approving, setApproving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  /** `probe-agent` 계열의 릴리즈 — 승인이 *"이 호스트에 깔린 판"* 을 고른다. */
  const [agentReleases, setAgentReleases] = useState<SwRelease[]>([]);
  const [robots, setRobots] = useState<RobotInstance[]>([]);
  const [equipments, setEquipments] = useState<Equipment[]>([]);
  /** 수동 등록에서만 — 고른 버전이 든 OS 빌드들. 원장은 아티팩트를 가리킨다(§D2). */
  const [builds, setBuilds] = useState<SwReleaseDetail['artifacts']>([]);
  /**
   * 원장의 **감독자 행들** — 재바인딩이 고를 후보다 (TASK-167 ②).
   *
   * 서버 목록에 *"감독자만"* 필터가 없어 받아서 거른다. `agent_id` 를 든 행이
   * 감독자이고, 그것이 재바인딩이 정체를 옮겨 붙일 수 있는 유일한 자리다(0032).
   */
  const [agentRows, setAgentRows] = useState<SwInstance[]>([]);
  /** 재바인딩 모드에서 고른 행. `null` 이면 새로 등록하는 중이다. */
  const [rebindTo, setRebindTo] = useState<string | null>(null);
  /**
   * 고른 후보가 **무슨 기계인가** (TASK-167 ③, B44).
   *
   * 스캔이 아니라 여기서 당기는 이유 둘 — 발견 응답은 **인증 전 브로드캐스트**라
   * hw 사양을 실으면 정찰 정보를 방송하는 것이 되고, 200대 현장에서 스캔 한 번이
   * 200 왕복이 된다. 사람이 하나를 고른 순간이 물어볼 순간이다.
   */
  const [hostInfo, setHostInfo] = useState<CandidateHostInfo | null>(null);
  /**
   * *"이 후보가 저 행일 수 있다"* — 서버가 지문을 대조해 준 제안 (TASK-167 ③-b).
   *
   * **비어 있는 것이 정상이다** — 처음 보는 기계이거나, 원장에 아직 지문이 적힌
   * 호스트가 없거나. 제안은 순위를 정할 뿐 **잇는 것은 사람**이다.
   */
  const [matches, setMatches] = useState<HostMatch[]>([]);
  const [hostInfoError, setHostInfoError] = useState<string | null>(null);

  const loadCandidates = useCallback(() => {
    void apiClient
      .get<AgentCandidate[]>('/agent-discovery/candidates')
      .then(setCandidates)
      .catch(() => setCandidates([]));
  }, []);

  useEffect(() => {
    loadCandidates();
    // 승인 폼이 고를 것들. 목록이 길어질 화면이 아니라 한 번에 받는다.
    void apiClient
      .get<Paged<SwRelease>>(
        `/sw-releases${buildPageQuery({ page: 0, pageSize: 100, sort: 'created_at:desc', filters: {} })}`,
      )
      .then((paged) => setAgentReleases(paged.items))
      .catch(() => setAgentReleases([]));
    void apiClient
      .get<Paged<RobotInstance>>(
        `/robot-instances${buildPageQuery({ page: 0, pageSize: 200, sort: 'serial_number:asc', filters: {} })}`,
      )
      .then((paged) => setRobots(paged.items))
      .catch(() => setRobots([]));
    void apiClient
      .get<Paged<Equipment>>(
        `/equipments${buildPageQuery({ page: 0, pageSize: 200, sort: 'name:asc', filters: {} })}`,
      )
      .then((paged) => setEquipments(paged.items))
      .catch(() => setEquipments([]));
    void apiClient
      .get<Paged<SwInstance>>(
        `/sw-instances${buildPageQuery({ page: 0, pageSize: 200, sort: 'host_name:asc', filters: {} })}`,
      )
      .then((paged) => setAgentRows(paged.items.filter((row) => row.agent_id)))
      .catch(() => setAgentRows([]));
  }, [loadCandidates]);

  function rescan() {
    setScanning(true);
    setError(null);
    void apiClient
      .post<AgentCandidate[]>('/agent-discovery/scan', {})
      .then(setCandidates)
      .catch((e: Error) => setError(e.message))
      .finally(() => setScanning(false));
  }

  // 버전이 바뀌면 옛 빌드 목록은 **렌더 중에** 버린다 — effect 안에서 비우면
  // 한 프레임 동안 다른 버전의 OS 가 열려 있다.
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

  // 고른 후보에게 *"무슨 기계인가"* 를 묻는다. 복제분은 묻지 않는다 — 어느
  // 기계가 답한 것인지 알 수 없어 그 답이 지문 구실을 못 한다.
  const askedOf = selected && selected.clone_addresses.length === 0 ? selected.agent_id : '';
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
        // 닮은 행이 있으면 **재바인딩 쪽을 미리 열어 준다.** 새로 세우는 것이
        // 기본이지만, 서버가 짚어 준 순간에는 그 판단이 먼저 보여야 한다.
        if (report.matches.length > 0) setRebindTo(report.matches[0].instance_id);
      })
      .catch((e: Error) => {
        // 못 물어본 것은 **결함이 아니다** — 스캔 뒤 꺼졌을 수 있다. 그래도
        // 승인은 막지 않는다: 사양은 판단을 돕는 값이지 관문이 아니다.
        if (!cancelled) setHostInfoError(e.message);
      });
    return () => {
      cancelled = true;
    };
  }, [askedOf]);

  const emptyDraft = (hostName: string, manual: boolean): ApproveDraft => ({
    hostName,
    // 이름이 `r-12` 꼴이면 로봇으로 짐작해 준다. 짐작일 뿐이라 사람이 바꾼다.
    hostKind: /^r-?\d/i.test(hostName) ? 'Robot' : 'Server',
    robotInstanceId: '',
    equipmentId: '',
    organizationId: null,
    releaseId: '',
    manual,
    hostAddress: '',
    artifactId: '',
  });

  function pick(candidate: AgentCandidate) {
    setSelectedId(candidate.agent_id);
    setError(null);
    setRebindTo(null);
    // 프리필 — 복제 이미지로 만든 기계들은 이 값이 같을 수 있다(Master #146).
    setDraft(emptyDraft(candidate.host_name, false));
  }

  function openManual() {
    setSelectedId(null);
    setError(null);
    setRebindTo(null);
    setDraft(emptyDraft('', true));
  }

  /** `POST …/rebind` — *"이 후보는 원장의 저 행이다"* (TASK-167 ②). */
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

    // 수동 등록은 승인 경로를 못 탄다 — **승인할 후보가 없다.** 원장에 행을
    // 직접 세우고, `agent_id` 가 비어 있으므로 그 행은 원격 조작이 열리지
    // 않는다(서버가 409 로 말한다). 그것이 이 행의 사실이지 결함이 아니다.
    const request = draft.manual
      ? apiClient.post('/sw-instances', {
          artifact_id: draft.artifactId,
          host_name: draft.hostName.trim(),
          host_address: draft.hostAddress.trim() || null,
          host_kind: draft.hostKind,
          // 가리킬 agent 가 없으니 **조직을 직접 든다** (ADR-030 Amendment 1 예외).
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
          } satisfies ApproveCandidate,
        );

    void request
      .then(finish)
      .catch((e: Error) => setError(e.message))
      .finally(() => setApproving(false));
  }

  const needsEntity = draft ? draft.hostKind !== 'Server' : false;
  const canSubmit =
    !!draft &&
    !!draft.hostName.trim() &&
    (draft.manual ? !!draft.artifactId : !!draft.releaseId && !!selected) &&
    (!needsEntity || (draft.hostKind === 'Robot' ? !!draft.robotInstanceId : !!draft.equipmentId));

  // 등록본과 같은 틀 — 왼쪽 목록 카드(머리 = 세그먼트) · 오른쪽 상세 카드(고르기 전엔 빈 상태).
  return (
    <MasterDetailLayout
      placeholder={{
        title: t('software.discovery.pickTitle'),
        description: t('software.discovery.pickDescription'),
      }}
      list={
        <Stack spacing={1} sx={{ flex: 1, minHeight: 0, px: 1, py: 1 }}>
          {head}
            <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
              <TextField
                fullWidth
                placeholder={t('software.discovery.searchPlaceholder')}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
              <Button variant="outlined" color="inherit" onClick={rescan} disabled={scanning}>
                {t(scanning ? 'software.discovery.scanning' : 'software.discovery.rescan')}
              </Button>
            </Stack>

            {candidates === null ? (
              <Typography variant="body2" color="text.secondary">
                {t('swPackages.detail.familyLoading')}
              </Typography>
            ) : shown.length === 0 ? (
              <Typography variant="body2" color="text.secondary" sx={{ px: 0.5, py: 1 }}>
                {t('software.discovery.empty')}
              </Typography>
            ) : (
              <Stack spacing={0.75} sx={{ overflowY: 'auto', minHeight: 0 }}>
                {shown.map((candidate) => (
                  <Box
                    key={candidate.agent_id}
                    component="button"
                    type="button"
                    onClick={() => pick(candidate)}
                    sx={{
                      textAlign: 'left',
                      font: 'inherit',
                      cursor: 'pointer',
                      px: 1.5,
                      py: 1,
                      border: '1px solid',
                      borderColor: candidate.agent_id === selectedId ? 'primary.main' : 'divider',
                      bgcolor: candidate.agent_id === selectedId ? 'action.selected' : 'transparent',
                      borderRadius: 1.25,
                    }}
                  >
                    <Stack direction="row" spacing={1} sx={{ alignItems: 'center', flexWrap: 'wrap' }}>
                      <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 600 }}>
                        {candidate.host_name}
                      </Typography>
                      <Chip
                        variant="outlined"
                        color={candidate.already_registered ? 'default' : 'primary'}
                        label={t(
                          candidate.already_registered
                            ? 'software.discovery.registered'
                            : 'software.discovery.unregistered',
                        )}
                      />
                      {/* 어느 갈래로 보였는가 — *"mDNS 로만 보인다"* 는 브로드캐스트가
                          막혔다는 뜻이고, 그 반대는 멀티캐스트가 막혔다는 뜻이다. */}
                      {candidate.via.map((via) => (
                        <Chip key={via} variant="outlined" label={via} />
                      ))}
                      {/* 같은 id 가 여러 주소에서 답했다 — SSD 를 복제해 만든 기계들이다. */}
                      {candidate.clone_addresses.length > 0 && (
                        <Chip
                          color="warning"
                          label={t('software.discovery.clonedChip', {
                            count: candidate.clone_addresses.length + 1,
                          })}
                        />
                      )}
                    </Stack>
                    <Typography
                      sx={{
                        fontSize: fs.help,
                        color: 'text.disabled',
                        fontFamily: MONO_FONT,
                      }}
                    >
                      {candidate.host_address} · {candidate.os} · agent {candidate.agent_version}
                    </Typography>
                  </Box>
                ))}
              </Stack>
            )}

            {/* 브로드캐스트는 서브넷을 못 넘고 멀티캐스트가 막힌 현장도 있다 —
                주소를 아는 호스트는 여기서 손으로 세운다 (ADR-047 §1). */}
            <Box
              component="button"
              type="button"
              onClick={openManual}
              sx={{
                textAlign: 'left',
                font: 'inherit',
                cursor: 'pointer',
                px: 1.5,
                py: 1.25,
                border: '1px dashed',
                borderColor: draft?.manual ? 'primary.main' : 'divider',
                bgcolor: draft?.manual ? 'action.selected' : 'transparent',
                borderRadius: 1.25,
                flex: 'none',
              }}
            >
              <Typography sx={{ fontSize: fs.body, fontWeight: 600 }}>
                + {t('software.discovery.manualTitle')}
              </Typography>
              <Typography sx={{ fontSize: fs.help, color: 'text.disabled' }}>
                {t('software.discovery.manualDescription')}
              </Typography>
            </Box>
        </Stack>
      }
      detail={
        draft ? (
          <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', p: 2.5 }}>
            {selected && selected.clone_addresses.length > 0 ? (
              // **복제분은 승인 폼을 열지 않는다.** 서버도 409 로 거절하지만, 폼을 채우게
              // 두었다가 마지막에 막으면 운영자는 자기가 뭘 잘못했는지 모른다. 여기서
              // 말하는 것은 진단과 **고치는 법**이다 — 새 코드가 필요 없는 일이다.
              <Stack spacing={1.5}>
                <Alert severity="warning" variant="outlined" sx={{ fontSize: fs.body }}>
                  {t('software.discovery.clonedTitle')}
                </Alert>
                <Typography sx={{ fontSize: fs.label, color: 'text.secondary', lineHeight: 1.7 }}>
                  {t('software.discovery.clonedBody')}
                </Typography>
                <Box
                  sx={{
                    px: 1.5,
                    py: 1,
                    border: '1px solid',
                    borderColor: 'divider',
                    borderRadius: 1,
                  }}
                >
                  <Typography
                    sx={{
                      fontSize: fs.help,
                      fontWeight: 600,
                      color: 'text.disabled',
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
                {error && (
                  <Alert severity="error" variant="outlined" sx={{ fontSize: fs.body }}>
                    {error}
                  </Alert>
                )}

                {/* **이 호스트가 무슨 기계인가** (TASK-167 ③). 승인은 이 값을
                    요구하지 않는다 — 사람의 판단을 돕는 값이지 관문이 아니다. */}
                {!draft.manual && (hostInfo || hostInfoError) && (
                  <Box
                    sx={{
                      px: 1.5,
                      py: 1.25,
                      border: '1px solid',
                      borderColor: 'divider',
                      borderRadius: 1,
                      bgcolor: 'action.hover',
                    }}
                  >
                    <Typography sx={{ fontSize: fs.help, fontWeight: 600, color: 'text.disabled', mb: 0.75 }}>
                      {t('software.discovery.hostInfoTitle')}
                    </Typography>
                    {hostInfoError ? (
                      <Typography sx={{ fontSize: fs.label, color: 'text.secondary', lineHeight: 1.6 }}>
                        {t('software.discovery.hostInfoUnavailable')}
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
                            // arch 를 맨 앞에 둔다 — 유일하게 **설치를 가르는** 값이다.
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
                              <Typography sx={{ fontSize: fs.help, color: 'text.disabled' }}>
                                {label}
                              </Typography>
                              <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 500 }}>
                                {value || '—'}
                              </Typography>
                            </Box>
                          ))}
                          {hostInfo.mac_addresses.length > 0 && (
                            <Box sx={{ gridColumn: '1 / -1', minWidth: 0 }}>
                              <Typography sx={{ fontSize: fs.help, color: 'text.disabled' }}>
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

                {/* **새로 세울 것인가, 옛 행에 이을 것인가.** 정체 파일을 잃은 호스트는
                    같은 기계인데 새 id 로 답한다 — 새로 승인하면 옛 행은 막다른 길로
                    남고(영영 `Unreachable` · 딸린 설치본이 죽고 · FK 로 못 지운다),
                    딸린 설치본도 안 옮겨진다 (TASK-167 ②). */}
                {!draft.manual && (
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
                      <ToggleButton value="new" sx={{ px: 2, textTransform: 'none' }}>
                        {t('software.discovery.bindNew')}
                      </ToggleButton>
                      <ToggleButton value="rebind" sx={{ px: 2, textTransform: 'none' }}>
                        {t('software.discovery.bindExisting')}
                      </ToggleButton>
                    </ToggleButtonGroup>
                  </Box>
                )}

                {rebindTo !== null ? (
                  <>
                    {/* **서버가 지문으로 짚어 준 행.** 근거를 함께 보여 준다 — 점수만
                        보이면 사람은 그것을 믿을지 말지 판단할 재료가 없다. */}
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
                    <TextField
                      select
                      fullWidth
                      required
                      label={t('software.discovery.rebindTarget')}
                      helperText={t('software.discovery.rebindHelp')}
                      value={rebindTo}
                      onChange={(e) => setRebindTo(e.target.value)}
                    >
                      {agentRows
                        // OS 가 다르면 정체를 잃은 것이 아니라 **다른 기계**다 — 서버도
                        // 같은 이유로 거절하므로 고를 수 있게 두지 않는다.
                        .filter((row) => row.os === selected?.os)
                        // 제안된 행을 **위로**. 200대 현장에서 목록을 눈으로 훑게 하지
                        // 않는 것이 ③ 전체의 요점이다.
                        .sort((a, b) => {
                          const rank = (id: string) => {
                            const at = matches.findIndex((m) => m.instance_id === id);
                            return at === -1 ? Number.MAX_SAFE_INTEGER : at;
                          };
                          return rank(a.id) - rank(b.id);
                        })
                        .map((row) => {
                          const match = matches.find((m) => m.instance_id === row.id);
                          return (
                            <MenuItem key={row.id} value={row.id}>
                              {match ? '★ ' : ''}
                              {row.host_name} · {row.package_name} {row.release_version}
                            </MenuItem>
                          );
                        })}
                    </TextField>
                    <Stack direction="row" spacing={1.5} sx={{ alignItems: 'center' }}>
                      <Button variant="contained" disabled={!rebindTo || approving} onClick={rebind}>
                        {t(approving ? 'software.discovery.approving' : 'software.discovery.rebind')}
                      </Button>
                    </Stack>
                    <Typography sx={{ fontSize: fs.caption, color: 'text.disabled', lineHeight: 1.7 }}>
                      {t('software.discovery.rebindNote')}
                    </Typography>
                  </>
                ) : (
                  <>
                    <TextField
                      fullWidth
                      required
                      label={t('software.discovery.hostName')}
                      helperText={t('software.discovery.hostNameHelp')}
                      value={draft.hostName}
                      onChange={(e) => setDraft({ ...draft, hostName: e.target.value })}
                    />
                    {draft.manual && (
                      <TextField
                        fullWidth
                        label={t('software.discovery.hostAddress')}
                        helperText={t('software.discovery.hostAddressHelp')}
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
                          <ToggleButton key={kind} value={kind} sx={{ px: 2, textTransform: 'none' }}>
                            {t(`software.hostKinds.${kind}`)}
                          </ToggleButton>
                        ))}
                      </ToggleButtonGroup>
                    </Box>
                    {draft.hostKind === 'Robot' && (
                      <TextField
                        select
                        fullWidth
                        required
                        label={t('software.discovery.robot')}
                        value={draft.robotInstanceId}
                        onChange={(e) => setDraft({ ...draft, robotInstanceId: e.target.value })}
                      >
                        {robots.map((robot) => (
                          <MenuItem key={robot.id} value={robot.id}>
                            {robot.serial_number}
                          </MenuItem>
                        ))}
                      </TextField>
                    )}
                    {draft.hostKind === 'Equipment' && (
                      <TextField
                        select
                        fullWidth
                        required
                        label={t('software.discovery.equipment')}
                        value={draft.equipmentId}
                        onChange={(e) => setDraft({ ...draft, equipmentId: e.target.value })}
                      >
                        {equipments.map((equipment) => (
                          <MenuItem key={equipment.id} value={equipment.id}>
                            {equipment.name}
                          </MenuItem>
                        ))}
                      </TextField>
                    )}
                    <TextField
                      select
                      fullWidth
                      required
                      label={t('software.discovery.release')}
                      helperText={t(
                        draft.manual
                          ? 'software.discovery.releaseManualHelp'
                          : 'software.discovery.releaseHelp',
                      )}
                      value={draft.releaseId}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          releaseId: e.target.value,
                          artifactId: '',
                        })
                      }
                    >
                      {agentReleases.map((release) => (
                        <MenuItem key={release.id} value={release.id}>
                          {release.package_name} {release.version}
                        </MenuItem>
                      ))}
                    </TextField>
                    {/* 발견 경로는 후보가 알린 OS 로 원장이 빌드를 집는다 — 손으로 세우는
                    행에는 그 신고가 없으므로 여기서 OS 를 고른다. */}
                    {draft.manual && (
                      <TextField
                        select
                        fullWidth
                        required
                        disabled={!draft.releaseId}
                        label={t('software.instances.hostOs')}
                        helperText={t('software.discovery.osHelp')}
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
                      helperText={t(
                        draft.manual
                          ? 'software.discovery.organizationManualHelp'
                          : 'software.discovery.organizationHelp',
                      )}
                    />
                    <Stack direction="row" spacing={1.5} sx={{ alignItems: 'center' }}>
                      <Button variant="contained" disabled={!canSubmit || approving} onClick={submit}>
                        {t(
                          approving
                            ? 'software.discovery.approving'
                            : draft.manual
                              ? 'software.discovery.registerManual'
                              : 'software.discovery.approve',
                        )}
                      </Button>
                      <Typography sx={{ fontSize: fs.help, color: 'text.disabled' }}>
                        {t('software.discovery.approveHint')}
                      </Typography>
                    </Stack>
                    <Typography sx={{ fontSize: fs.caption, color: 'text.disabled', lineHeight: 1.6 }}>
                      {t('software.discovery.noteKindOnce')}
                    </Typography>
                    {draft.manual && (
                      <Typography
                        sx={{
                          fontSize: fs.caption,
                          color: 'text.disabled',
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
