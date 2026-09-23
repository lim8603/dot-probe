import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, MenuItem, Stack, TextField, Tooltip, Typography } from '@mui/material';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { ContentCopy as CopyIcon, DeleteOutline as DeleteIcon } from '../../components/icons';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import { useNavigate, useParams } from 'react-router-dom';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { usePermission } from '../auth/usePermission';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from '../master/OrganizationField';
import { useOrganizationLabel, useOrganizations } from '../master/useOrganizations';
import { useOrganizationFilter } from '../master/useOrganizationFilter';
import { narrowByOrganization } from '../master/organizationScope';
import { isRunning, lifecycleChip, robotCountOf, updateAvailable } from './solutionMeta';
import { formatDate } from '../../lib/dateFormat';
import { SimulatorSelect } from './RunModeFields';
import { useSimulatorCandidates } from './runMode';
import { useMapVersions } from './useMapVersions';
import SolutionDetailView from './SolutionDetailView';
import { SearchField } from '../../components/master/FilterField';
import PageGuide from '../../components/layout/PageGuide';
import { fs } from '../../theme/tokens';

type Solution = components['schemas']['Solution'];
type SolutionRow = components['schemas']['SolutionRow'];
type CreateSolution = components['schemas']['CreateSolution'];
type BackgroundMap = components['schemas']['Map'];

/** 상태 필터 칩 — 빈 값 = 전체. 라이프사이클 축만 거른다(실행 축은 상세가 말한다). */
const LIFECYCLE_FILTERS = ['', 'draft', 'live', 'retired'] as const;

interface FormValues {
  name: string;
  map_id: string;
  /** 핀할 배경 버전(0045) — 발행 버전이 없는 배경이면 빈 값(서버 = 핀 없음). 월드팩은 승격 산출물이라 고르지 않는다(ADR-067). */
  map_version_id: string;
  organization_id: string;
  /**
   * 시뮬레이터 둘 — 둘 다 있어야 솔루션을 **시작**할 수 있다(없어도 만들어지긴 한다).
   *
   * 실행 모드는 폼에 없다: 새 솔루션은 초안이고 초안은 시뮬레이션이다. 라이브로 올리는
   * 것은 승격 게이트 하나다(ADR-070 · ADR-022).
   */
  sim_order_sw_instance_id: string;
  sim_robot_sw_instance_id: string;
}

const EMPTY_FORM: FormValues = {
  name: '',
  map_id: '',
  map_version_id: '',
  organization_id: '',
  sim_order_sw_instance_id: '',
  sim_robot_sw_instance_id: '',
};

/**
 * 솔루션 관리 — 목록과 상세가 한 페이지다 (TASK-178 S1 · 시안 `SolutionListView`).
 *
 * 좌 452 목록은 고르기 위한 정보만 싣는다: 이름 · 상태 칩(+「업데이트 가능」) · 조직 ·
 * 배경 @ 버전 · 로봇 수. 우 칸이 상세다. **고른 솔루션은 주소가 든다** — 참조표 · 로봇
 * 개체가 거는 `/solutions/:id` 링크와 복사 뒤 이동이 모두 이 화면의 선택이 된다.
 * 행 액션은 복사와 삭제다(라이브 · 실행 중은 삭제 잠김 = 서버 409 대응).
 */
export default function SolutionsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const navigate = useNavigate();
  const dispatch = useAppDispatch();
  const { id: selectedId = null } = useParams();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<SolutionRow, CreateSolution>('solutions');
  const grid = useCrudGridModels(crud);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);

  // 생성 폼의 배경 고르기 — 목록 행은 서버가 배경 이름을 싣는다(0065).
  const [maps, setMaps] = useState<BackgroundMap[]>([]);
  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<BackgroundMap>>(`/maps${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setMaps(paged.items);
      })
      .catch(() => {
        /* 폼이 「등록된 배경이 없습니다」로 말한다 — 목록 자체는 영향 없음 */
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('solutions.validation.required')),
        map_id: z.string().min(1, t('solutions.validation.required')),
        map_version_id: z.string(),
        // 조직은 화면 규칙으로 필수다(마스터 1차 수정 시안) — 서버는 라벨이라 선택(ADR-030).
        organization_id: z.string().min(1, t('solutions.validation.required')),
        sim_order_sw_instance_id: z.string(),
        sim_robot_sw_instance_id: z.string(),
      }),
    [t],
  );
  const form = useForm<FormValues>({ resolver: zodResolver(formSchema), defaultValues: EMPTY_FORM });

  const simulators = useSimulatorCandidates();
  const mapIdValue = useWatch({ control: form.control, name: 'map_id' });

  // 고른 조직이 아래 후보를 좁힌다 — 폼이 조직을 필수로 받으면서도 배경 · 설치본은
  // 전부를 싣고 있었다(TASK-162 ⓐ). 좁히는 자리가 폼인 이유와 무엇을 남기는지는
  // `narrowByOrganization` 이 든다.
  const orgIdValue = useWatch({ control: form.control, name: 'organization_id' });
  const simOrderValue = useWatch({ control: form.control, name: 'sim_order_sw_instance_id' });
  const simRobotValue = useWatch({ control: form.control, name: 'sim_robot_sw_instance_id' });
  const mapCandidates = useMemo(
    () => narrowByOrganization(maps, orgIdValue, [mapIdValue]),
    [maps, orgIdValue, mapIdValue],
  );
  const orderSimCandidates = useMemo(
    () => narrowByOrganization(simulators.items, orgIdValue, [simOrderValue]),
    [simulators.items, orgIdValue, simOrderValue],
  );
  const robotSimCandidates = useMemo(
    () => narrowByOrganization(simulators.items, orgIdValue, [simRobotValue]),
    [simulators.items, orgIdValue, simRobotValue],
  );
  /** 목록에서 빠진 것이 몇인지 말한다 — 후보가 적은 이유를 사람이 찾아다니지 않게. */
  const narrowedOut = useMemo(() => {
    if (!orgIdValue) return 0;
    const elsewhere = (rows: { organization_id?: string | null }[]) =>
      rows.filter((row) => row.organization_id && row.organization_id !== orgIdValue).length;
    return elsewhere(maps) + elsewhere(simulators.items);
  }, [maps, simulators.items, orgIdValue]);
  // 핀할 배경 버전 — 목록이 오면 최신을 기본으로 채운다(ADR-020 §4: 초안부터 핀).
  const { versions, loading: versionsLoading } = useMapVersions(mapIdValue);
  const mapVersionValue = useWatch({ control: form.control, name: 'map_version_id' });
  useEffect(() => {
    if (!mapVersionValue && versions.length > 0) form.setValue('map_version_id', versions[0].id);
  }, [form, mapVersionValue, versions]);

  const resetForm = useCallback(() => form.reset(EMPTY_FORM), [form]);
  // 편집(openEdit)은 의도적으로 미배선 — 정의 수정은 상세의 lifecycle 게이트가
  // 담당하고, 이 폼의 CreateSolution 바디는 서버 UpdateSolution 계약과 다르다.
  const edit = useCrudEditDialog<SolutionRow, CreateSolution>(crud, resetForm);

  const { patchFilter, refresh } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });
  const lifecycleFilter = crud.query.filters.lifecycle ?? '';

  const [cloning, setCloning] = useState(false);
  /** 행의 복사 — 머리 버튼과 같은 서버 동작이고, 새 초안이 곧바로 선택된다. */
  const cloneRow = useCallback(
    async (row: SolutionRow) => {
      setCloning(true);
      try {
        const copy = await apiClient.post<Solution>(`/solutions/${row.id}/clone`, {
          name: t('detail.cloneName', { name: row.name }),
        });
        dispatch(notificationEnqueued(t('detail.cloned'), 'success'));
        refresh();
        void navigate(`/solutions/${copy.id}`);
      } catch (error) {
        dispatch(notificationEnqueued(error instanceof Error ? error.message : String(error), 'error'));
      } finally {
        setCloning(false);
      }
    },
    [dispatch, navigate, refresh, t],
  );

  const { openDelete } = edit;
  const deleteRow = useCallback(
    (rowId: string) => {
      // 보고 있는 것을 지우면 오른쪽 칸이 설 자리를 잃는다 — 확인을 여는 순간 선택을
      // 푼다(확인 창이 이름을 든다).
      if (rowId === selectedId) void navigate('/solutions');
      void openDelete(rowId);
    },
    [navigate, openDelete, selectedId],
  );

  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('solutions.columns.name'),
        flex: 1,
        minWidth: 150,
        renderCell: (params) => {
          const row = params.row as SolutionRow;
          const version =
            row.map_version_no != null ? `@ v${row.map_version_no}` : t('solutions.unpinned');
          const chip = lifecycleChip(row.lifecycle);
          return (
            <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
              {/* 상태는 이름 옆 인라인(시안) — 칩과 서브라인은 셀의 접근성 이름에서 뺀다: 이름으로 행을
                  찾는 코드(E2E)와 낭독기가 「이름」 하나로 셀을 부르게(배경 목록과 같은 관용구). 상태는 상세 머리가 읽는다. */}
              <Stack direction="row" alignItems="center" spacing={0.75} sx={{ minWidth: 0 }}>
                <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3, minWidth: 0 }}>
                  {row.name}
                </Typography>
                <Chip
                  aria-hidden
                  label={t(`solutions.lifecycle.${row.lifecycle}`, { defaultValue: row.lifecycle })}
                  color={chip.color}
                  variant={chip.variant}
                  sx={{ height: 20, fontSize: fs.tag, flex: 'none' }}
                />
                {updateAvailable(row) && (
                  <Tooltip
                    title={t('solutions.updateAvailableHint', {
                      latest: row.map_latest_version_no,
                      pinned: row.map_version_no,
                    })}
                  >
                    <Chip
                      aria-hidden
                      color="warning"
                      variant="outlined"
                      label={t('solutions.updateAvailable')}
                      sx={{ height: 20, fontSize: fs.tag, flex: 'none' }}
                      data-testid="solution-update-available"
                    />
                  </Tooltip>
                )}
              </Stack>
              <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                {t('solutions.rowMeta', {
                  org: orgLabel(row.organization_id),
                  map: row.map_name,
                  version,
                  count: robotCountOf(row.robot_assignments),
                })}
              </Typography>
            </Stack>
          );
        },
      },
      {
        // 행 액션 = 복사 · 삭제 한 칸. CrudTable 의 아이콘 칸은 편집 자리까지 100px 을
        // 잡아 452 목록에서 이름 줄을 먹었다 — 이 목록의 편집은 상세 소관이라 둘만 선다.
        field: '_actions',
        // 마지막 열에는 이름이 선다(🧭 6차 규칙 1) — 다른 원장 목록과 같다.
        headerName: tc('action.actions'),
        align: 'center',
        headerAlign: 'center',
        width: 92,
        sortable: false,
        filterable: false,
        disableColumnMenu: true,
        renderCell: (params) => {
          if (!canWrite) return null;
          const row = params.row as SolutionRow;
          // 라이브 · 실행 중은 서버가 409 로 막는다 — 누르기 전에 잠그고 사유를 툴팁에 세운다(규칙 18).
          const deleteReason =
            row.lifecycle === 'live'
              ? t('solutions.deleteBlocked.live')
              : isRunning(row.state)
                ? t('solutions.deleteBlocked.running')
                : null;
          return (
            // 행 액션 = `RowIconButton`(규칙 38 · icon-map §18 `copy`) — 다른 원장 행과 같은 벌. 클릭은 행 선택까지 번지지 않는다.
            <Stack direction="row" alignItems="center" spacing={0.5} sx={{ height: '100%' }}>
              <RowIconButton
                title={t('detail.clone')}
                disabled={cloning}
                onClick={(event) => {
                  event.stopPropagation();
                  void cloneRow(row);
                }}
              >
                <CopyIcon />
              </RowIconButton>
              <RowIconButton
                title={tc('action.delete')}
                tooltip={deleteReason ?? undefined}
                color="error"
                disabled={deleteReason !== null}
                onClick={(event) => {
                  event.stopPropagation();
                  deleteRow(row.id);
                }}
              >
                <DeleteIcon />
              </RowIconButton>
            </Stack>
          );
        },
      },
    ],
    [t, tc, orgLabel, canWrite, cloning, cloneRow, deleteRow],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    // `environment_profile` 은 보내지 않는다 — 화면이 정하는 값이 아니라서 서버 기본값
    // (SIMULATION)을 그대로 둔다. 라이브는 승격이 세운다.
    await edit.submit({
      name: values.name,
      map_id: values.map_id,
      map_version_id: values.map_version_id || null,
      organization_id: values.organization_id || null,
      sim_order_sw_instance_id: values.sim_order_sw_instance_id || null,
      sim_robot_sw_instance_id: values.sim_robot_sw_instance_id || null,
    });
  });

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('solutions.detailPlaceholderTitle'),
          description: t('solutions.detailPlaceholderDescription'),
        }}
        list={
          <CrudTable
            title={t('solutions.title')}
            titleAdornment={<PageGuide page="solutions" />}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={(rowId) =>
              void navigate(String(rowId) === selectedId ? '/solutions' : `/solutions/${String(rowId)}`)
            }
            selectedRowId={selectedId}
            toolbarSlot={
              // 시안대로 두 줄 — 상태 칩 줄 · 컨트롤 줄(각 줄은 꺾지 않는다).
              <Stack spacing={1} sx={{ flex: 1, minWidth: 0 }}>
                <Stack direction="row" spacing={0.75} data-testid="solution-lifecycle-filter">
                  {LIFECYCLE_FILTERS.map((value) => (
                    <Chip
                      key={value || 'all'}
                      clickable
                      label={value ? t(`solutions.lifecycle.${value}`) : t('solutions.filterAll')}
                      color={lifecycleFilter === value ? 'primary' : 'default'}
                      variant="outlined"
                      onClick={() => patchFilter('lifecycle', value)}
                    />
                  ))}
                </Stack>
                {/* 검색 → 조직 — 다른 목록과 같은 순서(규칙 9). */}
                <Stack direction="row" spacing={1} sx={{ minWidth: 0 }}>
                  <SearchField placeholder={t('solutions.filterPlaceholder')} onChange={onNameFilterChange} />
                  <OrganizationFilter
                    organizations={orgs.organizations}
                    value={orgFilter.value}
                    onChange={orgFilter.onChange}
                  />
                </Stack>
              </Stack>
            }
            onAdd={canWrite ? edit.openCreate : undefined}
          />
        }
        detail={
          selectedId ? (
            // 상세가 제 안에서 스크롤한다 — 머리 · 탭은 서 있고 저장 막대는 바닥에 붙는다.
            <Box sx={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column' }} data-testid="solution-detail">
              <SolutionDetailView onChanged={refresh} />
            </Box>
          ) : null
        }
      />

      {/* 생성 전용(편집은 상세 소관) — edit 상태에 도달하지 않아 두 제목이 같다. */}
      <CrudEditFormDialog
        narrow
        edit={edit}
        createTitle={t('solutions.form.createTitle')}
        editTitle={t('solutions.form.createTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('solutions.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        <Controller
          name="organization_id"
          control={form.control}
          render={({ field, fieldState }) => (
            <OrganizationSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(value) => field.onChange(value ?? '')}
              required
              error={!!fieldState.error}
              helperText={
                fieldState.error?.message ??
                (narrowedOut > 0 ? t('solutions.form.orgNarrowed', { n: narrowedOut }) : undefined)
              }
            />
          )}
        />
        {/* 시뮬레이터 둘 — 새 솔루션은 **초안이고 초안은 시뮬레이션**이라 모드를 묻지 않는다
            (라이브는 승격 게이트가 올린다 · ADR-070 · ADR-022).
            비어 있어도 저장은 된다: 서버가 막는 것은 **시작**이다(둘 중 하나라도 비면 422).
            설치본이 아직 없는 현장에서 솔루션을 못 만들게 하는 것은 화면이 서버보다
            엄해지는 일이라, 칸은 필수 표시만 세우고 길은 열어 둔다. */}
        <Stack spacing={0.75}>
          <Typography variant="caption" color="probe.textFaint">
            {t('solutions.form.runModeHelp')}
          </Typography>
          <Stack direction="row" spacing={1} flexWrap="wrap" useFlexGap>
            <Controller
              name="sim_order_sw_instance_id"
              control={form.control}
              render={({ field }) => (
                <SimulatorSelect
                  which="order"
                  value={field.value}
                  onChange={field.onChange}
                  items={orderSimCandidates}
                  loading={simulators.loading}
                />
              )}
            />
            <Controller
              name="sim_robot_sw_instance_id"
              control={form.control}
              render={({ field }) => (
                <SimulatorSelect
                  which="robot"
                  value={field.value}
                  onChange={field.onChange}
                  items={robotSimCandidates}
                  loading={simulators.loading}
                />
              )}
            />
          </Stack>
        </Stack>
        {/* 배경 + 버전 = 한 줄(시안). 버전 고정의 뜻은 페이지 안내 「추가」 절이 든다(규칙 3). */}
        <Stack direction="row" spacing={1.5} alignItems="flex-start">
        <Controller
          name="map_id"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              select
              label={t('solutions.form.background')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              sx={{ flex: '2 1 0' }}
              onChange={(e) => {
                field.onChange(e);
                form.setValue('map_version_id', '');
              }}
            >
              {mapCandidates.length === 0 && (
                <MenuItem value="" disabled>
                  {t('solutions.form.noBackgrounds')}
                </MenuItem>
              )}
              {mapCandidates.map((l) => (
                <MenuItem key={l.id} value={l.id}>
                  {l.name}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="map_version_id"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              select
              label={t('solutions.form.mapVersion')}
              disabled={!mapIdValue || versionsLoading || versions.length === 0}
              sx={{ flex: '1 1 0' }}
              inputProps={{ 'data-testid': 'solution-map-version' }}
            >
              {versions.length === 0 && (
                <MenuItem value="" disabled>
                  {versionsLoading ? t('solutions.form.mapVersionLoading') : t('solutions.form.noMapVersions')}
                </MenuItem>
              )}
              {versions.map((v) => (
                <MenuItem key={v.id} value={v.id}>
                  v{v.version_no} · {formatDate(v.created_at)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        </Stack>
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
