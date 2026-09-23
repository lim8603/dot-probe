import { useCallback, useEffect, useMemo, useState } from 'react';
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
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import { HelpOutline, Layers, PlayCircle, PowerOff, StopCircle, WarningAmber } from '../../components/icons';
import { SwDrillCard } from './swParts';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import AgentDiscoveryPanel from './AgentDiscoveryPanel';
import {
  SW_INSTANCE_STATES,
  SW_STATE_COLOR,
  asInstanceState,
  opsGate,
  opsReason,
  type SwControlVerb,
  type SwInstanceState,
  type SwOpsGate,
} from './swPackageMeta';
import type { SwPanelProps } from './softwareScope';
import { FilterSelect, SearchField } from '../../components/master/FilterField';
import { fs } from '../../theme/tokens';

/**
 * 목록 「상태」는 도형으로 말한다(🧭 6차 23 · icon-map §19) — 원 · 사각 · 삼각 · 플러그 · 물음표가
 * 서로 다른 실루엣이고 낱말은 툴팁이 든다. 글자 칩이 열 폭을 먹어 호스트 이름이 잘렸다.
 */
const SW_STATE_ICON: Record<SwInstanceState, typeof PlayCircle> = {
  Running: PlayCircle,
  Stopped: StopCircle,
  Unresponsive: WarningAmber,
  Unreachable: PowerOff,
  Unknown: HelpOutline,
};

type SwInstance = components['schemas']['SwInstance'];
type SwPackage = components['schemas']['SwPackage'];
type SwRelease = components['schemas']['SwRelease'];
type UpsertSwInstance = components['schemas']['UpsertSwInstance'];

/** 설치 폼 — 「패키지 설치」와 「업데이트」가 같은 폼을 다르게 연다. */
interface InstallDraft {
  /** 계열이 고정됐는가. 업데이트는 *"이것의 새 판"* 이라 계열을 못 바꾼다. */
  lockedPackage: boolean;
  packageId: string;
  version: string;
}

/**
 * ③ 인스턴스 탭 — **설치본 층** (ADR-046 3층).
 *
 * 이 화면에서만 원장이 *"지금 무엇이 도는가"* 를 말한다. 위 두 탭은 카탈로그이고
 * 여기가 현장이다.
 *
 * # 상태는 요청이 아니라 관측이다
 *
 * 조작이 성공해도 화면이 낙관적으로 `Running` 을 그리지 않는다. 서버가 **조작 →
 * 재관측 → 그 결과**를 한 응답으로 주므로(슬라이스 1) 화면은 받은 행을 그대로
 * 쓴다. `Control` 은 아래 축이 안전을 이유로 **거부할 수 있고**(#143), 낙관적
 * 갱신은 그 거부를 화면에서 지운다.
 *
 * # 조직은 대개 읽기 전용이다 (F-3)
 *
 * 조직은 **호스트 하나에 한 번** 붙고 같은 호스트의 다른 설치본은 그 agent 에서
 * 상속받는다(ADR-030 Amendment 1). 뷰가 `organization_inherited` 를 실어 주므로
 * 화면은 그 값으로 편집을 연다 — 상속분에 자기 조직을 쓰면 같은 사실이 두 곳이
 * 되고, 갈린 뒤에는 어느 쪽이 참인지 정할 방법이 없다. 서버도 거절한다.
 */
export default function SwInstancesPanel({ scope, onDrill }: SwPanelProps) {
  const { t, i18n } = useTranslation(['solution', 'common']);
  // 설치·기동·정지는 호스트를 바꾼다 — Administrator 이상 (서버 `require_sw_install`).
  const canOperate = usePermission('solution:write');
  // 강제 종료만 한 칸 위다 — 안전 질의를 건너뛰는 유일한 조작이다 (Master #147).
  const canForceStop = usePermission('solution:forceStop');
  const crud = useCrudResource<SwInstance, UpsertSwInstance>('sw-instances');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  const { organizations } = useOrganizations();

  const [view, setView] = useState<'registered' | 'discovery'>('registered');
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<{ tone: 'success' | 'error'; text: string } | null>(null);
  const [install, setInstall] = useState<InstallDraft | null>(null);
  const [orgEdit, setOrgEdit] = useState<string | null>(null);
  // 강제 종료는 되돌릴 수 없다 — 누르기 전에 한 번 더 묻는다 (B46-B).
  const [confirmKill, setConfirmKill] = useState(false);

  /** 설치 폼이 고를 것들. 계열은 전부, 버전은 **이 호스트 OS 빌드가 있는 것만**. */
  const [packages, setPackages] = useState<SwPackage[]>([]);
  const [releases, setReleases] = useState<SwRelease[]>([]);

  const { patchFilter, refresh } = crud;
  const onSearchChange = useDebouncedCallback((value: string) => {
    patchFilter('host_name', value);
  });

  // 셸이 든 좁힘을 서버 필터로 옮긴다.
  const { packageId, releaseId } = scope;
  useEffect(() => {
    patchFilter('package_id', packageId ?? '');
  }, [packageId, patchFilter]);
  useEffect(() => {
    patchFilter('release_id', releaseId ?? '');
  }, [releaseId, patchFilter]);

  useEffect(() => {
    void apiClient
      .get<Paged<SwPackage>>(
        `/sw-packages${buildPageQuery({ page: 0, pageSize: 100, sort: 'name:asc', filters: {} })}`,
      )
      .then((paged) => setPackages(paged.items))
      .catch(() => setPackages([]));
  }, []);

  // 계열이 정해지면 그 계열의 버전만 받는다. 옛 값은 **렌더 중에** 버린다 —
  // effect 안에서 setState 를 부르면 연쇄 렌더가 되고, 그 한 프레임 동안
  // **다른 계열의 버전 목록**이 열려 있다(`useArtifacts` 와 같은 관용구).
  const draftPackageId = install?.packageId ?? '';
  const [releasesOf, setReleasesOf] = useState(draftPackageId);
  if (releasesOf !== draftPackageId) {
    setReleasesOf(draftPackageId);
    if (releases.length > 0) setReleases([]);
  }
  useEffect(() => {
    if (!draftPackageId) return undefined;
    let cancelled = false;
    void apiClient
      .get<Paged<SwRelease>>(
        `/sw-releases${buildPageQuery({
          page: 0,
          pageSize: 100,
          sort: 'created_at:desc',
          filters: { package_id: draftPackageId },
        })}`,
      )
      .then((paged) => {
        if (!cancelled) setReleases(paged.items);
      })
      .catch(() => {
        if (!cancelled) setReleases([]);
      });
    return () => {
      cancelled = true;
    };
  }, [draftPackageId]);

  /**
   * 조작 하나 — 끝나면 **목록을 다시 받는다.**
   *
   * 응답에 갱신된 행이 들어 있지만 낙관적으로 그 한 줄만 갈아 끼우지 않는다:
   * `observe` 는 **그 호스트의 다른 설치본까지** 함께 움직이고(닿지 않으면 전부
   * `Unreachable`), 설치는 아예 새 행을 만든다. 한 줄만 고치면 화면의 나머지가
   * 조용히 옛 사실을 말한다.
   *
   * 성공 문구는 **번역된 문자열로 받는다** — 키로 받으면 타입이 붙은 i18n 키
   * 검사를 통과하지 못하고, 오타가 런타임까지 살아남는다.
   */
  const run = useCallback(
    (path: string, body: unknown, successText: string) => {
      setBusy(true);
      setNotice(null);
      void apiClient
        .post<SwInstance>(path, body)
        .then(() => {
          setNotice({ tone: 'success', text: successText });
          refresh();
        })
        .catch((e: Error) => setNotice({ tone: 'error', text: e.message }))
        .finally(() => setBusy(false));
    },
    [refresh],
  );

  const state = asInstanceState(selected?.state);
  const gate: SwOpsGate = opsGate(state);
  // 감독자 행만 *"새 패키지를 깐다"* 를 연다 — 다른 행에서는 「업데이트」가 그 자리다.
  const isAgentRow = !!selected?.agent_id;
  // 강제 종료는 세 가름을 통과해야 열린다 (B46-B): ① 무응답 상태에서만(도는데
  // 답하지 않는 것을 죽이는 조작이다) · ② 개체(로봇·설비)에 매이지 않은 호스트
  // 프로세스만(결속분은 관제-안전 질의가 먼저다) — `canForceStop`(등급)은 버튼을
  // 아예 그릴지를 위에서 이미 가른다. 닫힌 이유는 툴팁이 각각 편다.
  const machineBound = !!(selected?.robot_instance_id ?? selected?.equipment_id);
  const forceStopOpen = state === 'Unresponsive' && !machineBound;
  const forceStopReason = machineBound
    ? 'machineBound'
    : state === 'Unresponsive'
      ? 'unavailable'
      : 'forceStopState';
  /** 이 호스트 OS 로 빌드된 버전만 — 설치를 가르는 것은 OS 하나다 (§D3). */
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
        minWidth: 180,
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3 }}>
              {String(params.row.organization_name ?? t('organizations.field.unassigned'))}
            </Typography>
            <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'text.disabled' }}>
              {String(params.row.host_name)}
              {params.row.host_address ? ` · ${String(params.row.host_address)}` : ''}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'host_kind',
        headerName: t('software.instances.columns.kind'),
        width: 130,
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
              {/* 분류가 서버면 개체가 없어 이 자리가 비어 있다 — 부정문 대신 `—`. */}
              <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'text.disabled' }}>
                {entity ?? '—'}
              </Typography>
            </Stack>
          );
        },
      },
      {
        field: 'package_name',
        headerName: t('software.instances.columns.package'),
        width: 170,
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: fs.label }}>
              {String(params.value)}
            </Typography>
            <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'text.disabled' }}>
              {String(params.row.release_version)} · {String(params.row.os)}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'state',
        headerName: t('software.instances.columns.state'),
        width: 72,
        align: 'center',
        headerAlign: 'center',
        renderCell: (params) => {
          const value = asInstanceState(String(params.value));
          const Icon = SW_STATE_ICON[value];
          const label = t(`software.states.${value}`);
          const tone = SW_STATE_COLOR[value];
          return (
            <Tooltip title={label}>
              <Icon fontSize="small" color={tone === 'default' ? 'action' : tone} role="img" aria-label={label} />
            </Tooltip>
          );
        },
      },
    ],
    [t],
  );

  function runVerb(verb: SwControlVerb) {
    if (!selected) return;
    const accepted = {
      Start: t('software.ops.requested.Start'),
      Stop: t('software.ops.requested.Stop'),
      Restart: t('software.ops.requested.Restart'),
    }[verb];
    run(`/sw-instances/${selected.id}/control`, { verb }, accepted);
  }

  /**
   * 원격 조작 버튼 하나 — 닫혀 있어도 **감추지 않는다**. 버튼 자리가 흔들리면
   * 「정지」를 손이 기억하지 못한다(시안 판단 그대로).
   *
   * `op` 가 `null` 이면 **계약 자체가 없는 자리**다(강제 종료 · 제거). 그때는
   * 사유가 상태에 달려 있지 않으므로 툴팁도 다른 문장을 쓴다.
   */
  function opButton(
    op: keyof SwOpsGate | null,
    label: string,
    open: boolean,
    onClick: () => void,
    tone: 'primary' | 'error' | 'inherit' = 'inherit',
  ) {
    const key = op ?? label;
    const button = (
      <span>
        <Button
          variant={tone === 'primary' ? 'contained' : 'outlined'}
          color={tone === 'inherit' ? 'inherit' : tone}
          disabled={!open || busy || !canOperate}
          onClick={onClick}
        >
          {label}
          {op === null && (
            // 장식이다 — 뜻은 아래 범례가 진다 (#113 관용구).
            <Box component="span" aria-hidden sx={{ ml: 0.4, color: 'warning.main' }}>
              *
            </Box>
          )}
        </Button>
      </span>
    );
    if (open) return <span key={key}>{button}</span>;
    return (
      <Tooltip
        key={key}
        title={
          op
            ? t(`software.opsReason.${opsReason(state, op)}`, { defaultValue: '' })
            : t('software.opsReason.noContract')
        }
      >
        {button}
      </Tooltip>
    );
  }

  // 목록 카드 머리 = 제목 + 건수 · 오른쪽 세그먼트(등록본 | 발견) — 시안 `instHead`. 두 보기가 같은 머리를 든다.
  const head = (
    <Stack direction="row" sx={{ alignItems: 'center', gap: 1, minWidth: 0 }}>
      <Typography variant="h6" noWrap>
        {t('software.instances.title')}
      </Typography>
      {view === 'registered' && (
        <Chip label={crud.total} color="primary" variant="outlined" sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }} />
      )}
      <ToggleButtonGroup
        exclusive
        size="small"
        value={view}
        onChange={(_, next: 'registered' | 'discovery' | null) => next && setView(next)}
        sx={{ ml: 'auto', flex: 'none' }}
      >
        <ToggleButton value="registered" sx={{ px: 1.5, textTransform: 'none' }}>
          {t('software.instances.viewRegistered')}
        </ToggleButton>
        <ToggleButton value="discovery" sx={{ px: 1.5, textTransform: 'none' }}>
          {t('software.instances.viewDiscovery')}
        </ToggleButton>
      </ToggleButtonGroup>
    </Stack>
  );

  return (
    <Stack sx={{ height: '100%', minHeight: 0 }}>
      <Box sx={{ flex: 1, minHeight: 0 }}>
        {view === 'discovery' ? (
          <AgentDiscoveryPanel
            head={head}
            onApproved={() => {
              refresh();
              setView('registered');
            }}
          />
        ) : (
          <MasterDetailLayout
            placeholder={{
              title: t('software.instances.placeholderTitle'),
              description: t('software.instances.placeholderDescription'),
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
                  onEdit={
                    // 상속분은 편집이 열리지 않는다 — 서버도 거절한다 (F-3).
                    canOperate && !selected.organization_inherited
                      ? () => setOrgEdit(selected.organization_id ?? '')
                      : undefined
                  }
                  attributes={[
                    {
                      label: t('organizations.field.label'),
                      // ⚠ 값 자리는 `MasterDetailShell` 안에서 **`<p>` 안**이다 —
                      // `Stack`(div)이나 `Typography`(p)를 넣으면 DOM 중첩이 깨진다
                      // (#147 실행 확인에서 콘솔이 잡았다). 두 줄이 필요하면
                      // `display:block` 을 준 `<span>` 으로 쌓는다.
                      value: selected.organization_inherited ? (
                        <Box component="span" sx={{ display: 'block' }}>
                          {selected.organization_name ?? '—'}
                          <Box
                            component="span"
                            sx={{ display: 'block', fontSize: fs.help, color: 'text.disabled' }}
                          >
                            {t('software.instances.orgInherited')}
                          </Box>
                        </Box>
                      ) : (
                        selected.organization_name ?? null
                      ),
                    },
                    { label: t('software.instances.columns.package'), value: selected.package_name },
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
                    { label: t('software.instances.hostOs'), value: selected.os },
                    {
                      label: t('software.instances.installedAt'),
                      value: selected.installed_at
                        ? new Date(selected.installed_at).toLocaleString(i18n.language)
                        : null,
                    },
                    // agent 가 마지막으로 답한 시각·판 — 헬스 프레임이 채우는 자리이고
                    // 아직 뷰가 싣지 않는다 (`*` 관용구, #113).
                    { label: t('software.instances.lastSeen'), value: null, pending: true },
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
                    </Alert>
                  )}

                  {orgEdit !== null && (
                    <Stack direction="row" spacing={1} sx={{ alignItems: 'flex-start', mb: 2 }}>
                      <Box sx={{ flex: 1 }}>
                        <OrganizationSelect
                          organizations={organizations}
                          value={orgEdit || null}
                          onChange={(value) => setOrgEdit(value ?? '')}
                        />
                      </Box>
                      <Button
                        variant="contained"
                        onClick={() => {
                          setBusy(true);
                          void crud
                            .update(selected.id, {
                              artifact_id: selected.artifact_id,
                              host_name: selected.host_name,
                              host_address: selected.host_address,
                              organization_id: orgEdit || null,
                            })
                            .then(() => setOrgEdit(null))
                            .catch((e: Error) => setNotice({ tone: 'error', text: e.message }))
                            .finally(() => setBusy(false));
                        }}
                      >
                        {t('common:action.save')}
                      </Button>
                      <Button variant="outlined" color="inherit" onClick={() => setOrgEdit(null)}>
                        {t('common:action.cancel')}
                      </Button>
                    </Stack>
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
                        run(
                          `/sw-instances/${selected.id}/observe`,
                          undefined,
                          t('software.ops.observed'),
                        ),
                      // 아무도 안 본 행에서는 *"물어보는 것"* 이 첫 걸음이다.
                      state === 'Unknown' ? 'primary' : 'inherit',
                    )}
                    {isAgentRow &&
                      opButton('install', t('software.ops.install'), gate.install, () =>
                        setInstall({ lockedPackage: false, packageId: '', version: '' }),
                      )}
                    {opButton('start', t('software.ops.start'), gate.start, () => runVerb('Start'))}
                    {opButton(
                      'stop',
                      t('software.ops.stop'),
                      gate.stop,
                      () => runVerb('Stop'),
                      'error',
                    )}
                    {opButton('update', t('software.ops.update'), gate.update, () =>
                      setInstall({
                        lockedPackage: true,
                        packageId: selected.package_id,
                        version: '',
                      }),
                    )}
                    {/* 강제 종료는 **developer 에게만 보인다**(Master #147) — 정상
                        정지가 안전을 묻고 거부를 존중하는 데 반해 이것은 그 질의를
                        건너뛴다. 급할 때 손이 가는 자리에 둘 조작이 아니다.
                        아래 등급에게는 **아예 그리지 않는다**: 못 쓰는 버튼을
                        흐리게 보여 주는 것은 *"권한만 있으면 눌러도 되는 것"* 이라고
                        가르치는 일이고, 이 조작은 그렇지 않다. `opButton` 을 안 쓰는
                        것은 이것이 상태-게이트(`SwOpsGate`)가 아니라 세 가름을 따로
                        펴는 조작이기 때문이다(B46-B). */}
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
                    {/* 제거는 원장 삭제일 뿐 agent 에 아무것도 안 묻는다 — 등급이
                        아니라 계약이 없어서 닫혀 있다. */}
                    {opButton(null, t('software.ops.remove'), false, () => {}, 'error')}
                  </Stack>
                  <Typography sx={{ fontSize: fs.caption, color: 'text.disabled', mt: 1, lineHeight: 1.6 }}>
                    {t('software.instances.opsLegend')}
                  </Typography>

                  {/* 강제 종료 확인 — 되돌릴 수 없고 안전 질의를 건너뛰므로, 무엇을
                      죽이는지 한 번 더 보여 준 뒤에만 보낸다. */}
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
                          run(
                            `/sw-instances/${selected.id}/force-stop`,
                            {},
                            t('software.ops.killed'),
                          );
                        }}
                      >
                        {t('software.ops.killConfirmGo')}
                      </Button>
                    </DialogActions>
                  </Dialog>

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
                      <Stack direction="row" spacing={1.25} sx={{ flexWrap: 'wrap', gap: 1.25 }}>
                        <TextField
                          select
                          label={t('software.packages.title')}
                          sx={{ minWidth: 190 }}
                          disabled={install.lockedPackage}
                          value={install.packageId}
                          onChange={(e) =>
                            setInstall({ ...install, packageId: e.target.value, version: '' })
                          }
                        >
                          {packages.map((pkg) => (
                            <MenuItem key={pkg.id} value={pkg.id}>
                              {pkg.name}
                            </MenuItem>
                          ))}
                        </TextField>
                        <TextField
                          select
                          label={t('swPackages.columns.version')}
                          sx={{ minWidth: 150 }}
                          value={install.version}
                          onChange={(e) => setInstall({ ...install, version: e.target.value })}
                        >
                          {installableVersions.map((release) => (
                            <MenuItem key={release.id} value={release.version}>
                              {release.version}
                            </MenuItem>
                          ))}
                        </TextField>
                        <Button
                          variant="contained"
                          disabled={!install.packageId || !install.version || busy}
                          onClick={() => {
                            run(
                              `/sw-instances/${selected.id}/install`,
                              { package_id: install.packageId, version: install.version },
                              t('software.ops.installed'),
                            );
                            setInstall(null);
                          }}
                        >
                          {t('software.ops.installGo')}
                        </Button>
                        <Button variant="outlined" color="inherit" onClick={() => setInstall(null)}>
                          {t('common:action.cancel')}
                        </Button>
                      </Stack>
                      <Typography sx={{ fontSize: fs.caption, color: 'text.disabled', lineHeight: 1.6 }}>
                        {t('software.instances.installOsNote')}
                      </Typography>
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
                  <Stack spacing={0.75} sx={{ mt: 2.5 }}>
                    <Typography sx={{ fontSize: fs.caption, color: 'text.disabled', lineHeight: 1.6 }}>
                      {t('software.instances.noteOrgPerHost')}
                    </Typography>
                    <Typography sx={{ fontSize: fs.caption, color: 'text.disabled', lineHeight: 1.6 }}>
                      {t('software.instances.noteKindAtApproval')}
                    </Typography>
                  </Stack>
                </MasterDetailShell>
              ) : null
            }
          />
        )}
      </Box>
    </Stack>
  );
}
