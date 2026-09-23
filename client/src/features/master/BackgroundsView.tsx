import { useCallback, useEffect, useMemo, useState } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Button, Chip, Stack, TextField, Tooltip, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { UploadFile as UploadIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import VersionTab from '../../components/master/VersionTab';
import ReferenceTable from '../../components/master/ReferenceTable';
import type { VersionRow } from '../../components/master/versionRows';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { useMapVersions } from './useMapVersions';
import BackgroundImportWizard from './BackgroundImportWizard';
import BackgroundAddDialog, { type StagedBackground } from './BackgroundAddDialog';
import { originOf } from './mapVersionJobs';
import type { BackgroundEditorReturn } from '../background/BackgroundEditorView';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { ApiError, type components } from '../../api/types';
import EditToggleBar from '../../components/master/EditToggleBar';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';
import { SearchField } from '../../components/master/FilterField';
import { formatDate } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';

type BackgroundMap = components['schemas']['Map'];
type UpsertMap = components['schemas']['UpsertMap'];
type MapVersion = components['schemas']['MapVersion'];
type Solution = components['schemas']['Solution'];

interface BackgroundFormValues {
  name: string;
  /** 배경 자체의 설명 — 버전과 무관(ADR-065 Amendment 1 결정 8). */
  description: string;
  organization_id: string;
}

const EMPTY_FORM: BackgroundFormValues = {
  name: '',
  description: '',
  organization_id: '',
};

/**
 * 이 배경을 핀한 솔루션 — 「참조 솔루션」 표와 버전 행의 「참조 n」이 **같은 목록**을 읽는다
 * (숫자 ≠ 목록 모순을 만들지 않는다). 서버 변경 없이 파생된다: `/solutions` 가 `map_id`
 * exact 필터를 받고, 핀은 `map_version_id`(0045)다.
 *
 * 배경이 바뀌면 이전 결과를 **렌더 중에** 폐기한다 — effect 안에서 초기화하면 한 프레임
 * 동안 이전 배경의 솔루션이 새 배경의 것인 척 서빙된다(`useMapVersions` 와 같은 규율).
 */
function useMapSolutions(mapId: string | null): { rows: Solution[] | null; error: string | null } {
  const [fetched, setFetched] = useState<{ mapId: string; rows: Solution[]; error: string | null } | null>(null);
  const [prevMapId, setPrevMapId] = useState(mapId);
  if (mapId !== prevMapId) {
    setPrevMapId(mapId);
    if (fetched) setFetched(null);
  }
  useEffect(() => {
    if (!mapId) return undefined;
    let cancelled = false;
    void apiClient
      .get<Paged<Solution>>(
        `/solutions${buildPageQuery({ page: 0, pageSize: 50, sort: 'updated_at:desc', filters: { map_id: mapId } })}`,
      )
      .then((paged) => {
        if (!cancelled) setFetched({ mapId, rows: paged.items, error: null });
      })
      .catch((err: unknown) => {
        if (!cancelled) setFetched({ mapId, rows: [], error: err instanceof Error ? err.message : String(err) });
      });
    return () => {
      cancelled = true;
    };
  }, [mapId]);
  const current = mapId && fetched?.mapId === mapId ? fetched : null;
  return { rows: current && !current.error ? current.rows : null, error: current?.error ?? null };
}

/**
 * 배경(Map) 기준정보 뷰 — Pattern A 단일 마스터 + 버전 계보 (ui_spec §3.1.1,
 * domain_model §3.7 Map, 디자인 2차 A · #191 판 `MapMasterDetail`).
 *
 * 배경은 전역 기준정보 마스터(원본 CAD/도면/BIM + 파생 타일 + 좌표계의 버전
 * 계열, ADR-020). 물리 현장 1개 = 배경 1개. 여러 솔루션이 발행 버전을 핀 참조한다
 * (0045 `map_version_id`). 발행된 버전은 불변이라 버전 표는 읽기 전용이고, 옛 버전은
 * **되돌리기**(재발행 · ADR-065 결정 5)로만 최신이 된다.
 *
 * 「+ 추가」가 임포트를 흡수했다(원본 = 파일 | 빈 배경 · `BackgroundAddDialog`). 기존 배경의
 * 새 버전은 상세 머리 「새 버전 발행」이 위저드를 연다. 월드팩은 승격 산출물(ADR-067)이라
 * 이 화면에 계보를 두지 않는다.
 *
 * 카드는 넷 공통 버전 UX(TASK-177 S2)다: 탭 둘(구성 · 버전) · 「버전」 탭 = `VersionTab`(출처는
 * 잡 원천 `originOf` · 참조 n 은 핀한 솔루션 목록에서 센다) · 참조 솔루션 = `ReferenceTable`.
 * 배경만 「편집」이 「편집기 열기」다 — 페이지가 편집기로 교체되고(TASK-175 S1), 돌아오면 같은 행을 다시 고른다.
 *
 * 명명은 ADR-024: UI 라벨 = "배경", 코드·API = `Map`/`maps`. 전역 `Map` 을
 * 가리지 않도록 클라 타입 별칭만 `BackgroundMap` 을 쓴다.
 */
export default function BackgroundsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const navigate = useNavigate();
  const location = useLocation();
  // 편집기에서 돌아오면 같은 행을 다시 고른다(저장했으면 「버전」 탭) — 초기 상태로만 읽는다.
  // 목록은 페이지로 오므로 이름 필터를 함께 세운다: 그 행이 첫 페이지에 없으면 고를 것이 없다.
  const returned = location.state as BackgroundEditorReturn | null;
  const crud = useCrudResource<BackgroundMap, UpsertMap>(
    'maps',
    returned?.name ? { filters: { name: returned.name } } : undefined,
  );
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedBackground,
    selectedId,
    toggle: toggleSelected,
    select: selectBackground,
  } = useMasterDetailSelection(crud.items, returned?.selectId ?? null);

  const [addOpen, setAddOpen] = useState(false);
  /** 위저드 = 새 버전 전용 전면 화면(규칙 10) — 열려 있으면 목록 · 상세 대신 선다. */
  const [wizard, setWizard] = useState<{
    seq: number;
    mapId: string;
    mapName: string;
    nextVersionNo: number;
    staged: StagedBackground | null;
  } | null>(null);
  // 탭은 선택 행에 묶인다 — 다른 행을 고르면 「구성」으로 돌아간다.
  const [tabFor, setTabFor] = useState<{ id: string; tab: string } | null>(
    returned?.tab ? { id: returned.selectId, tab: returned.tab } : null,
  );
  // 한 번 쓰고 지운다 — 새로 고침이 되풀이하지 않게.
  useEffect(() => {
    if (returned) navigate(location.pathname, { replace: true, state: null });
  }, [returned, navigate, location.pathname]);
  const tab = selectedId && tabFor?.id === selectedId ? tabFor.tab : 'compose';

  // 발행 버전 계보와 참조 솔루션은 **뷰에서 한 번만** 읽는다 — 버전 표 · 상세 속성 ·
  // 참조 표 · 「참조 n」이 같은 순간의 데이터를 본다.
  const mapVersions = useMapVersions(selectedId ? String(selectedId) : null);
  const latestVersion = mapVersions.versions[0] ?? null;
  // 편집기는 버전을 연다 — 없으면 열 것이 없다. 래스터(PNG)도 열린다(보정만 · B68).
  const editorBlocked = latestVersion ? null : t('backgrounds.detail.openEditorNoVersion');
  // 되돌리기 뒤에도 참조 표는 그대로다 — 핀은 움직이지 않는다(ADR-065 결정 5).
  const mapSolutions = useMapSolutions(selectedId ? String(selectedId) : null);
  // 「참조 솔루션」 표와 버전 행의 「참조 n」이 **같은 목록**을 읽는다(숫자 ≠ 목록 모순 없음).
  const versionRows: VersionRow[] | null = useMemo(() => {
    if (mapVersions.loading) return null;
    return mapVersions.versions.map((version) => {
      const origin = originOf(version);
      return {
        version: version.version_no,
        publishedAt: version.created_at,
        publishedBy: version.created_by_name ?? null,
        origin:
          origin.kind === 'restored'
            ? { kind: 'restored', from: origin.from }
            : origin.kind === 'import'
              ? { kind: 'import', format: origin.format }
              : origin.kind === 'blank'
                ? { kind: 'blank' }
                : { kind: 'editor' },
        references: mapSolutions.rows ? mapSolutions.rows.filter((s) => s.map_version_id === version.id).length : null,
      };
    });
  }, [mapVersions.loading, mapVersions.versions, mapSolutions.rows]);
  const referenceRows = useMemo(
    () =>
      mapSolutions.rows
        ? mapSolutions.rows.map((solution) => ({
            solutionId: solution.id,
            solutionName: solution.name,
            lifecycle: solution.lifecycle,
            version: mapVersions.versions.find((v) => v.id === solution.map_version_id)?.version_no ?? null,
          }))
        : null,
    [mapSolutions.rows, mapVersions.versions],
  );

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('backgrounds.validation.required')),
        description: z.string(),
        organization_id: z.string(),
      }),
    [t],
  );

  const form = useForm<BackgroundFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // 편집은 이름 · 배경 설명 · 조직뿐이다 — 소스 종류 · 파일명은 발행이 채우는 카탈로그
  // 값이라(서버 `run_publish`) 폼이 손대지 않고 저장 시 그대로 되돌려 보낸다.
  const [editingRow, setEditingRow] = useState<BackgroundMap | null>(null);
  const resetForm = useCallback(
    (data: BackgroundMap | null) => {
      setEditingRow(data);
      form.reset({
        name: data?.name ?? '',
        description: data?.description ?? '',
        organization_id: data?.organization_id ?? '',
      });
    },
    [form],
  );
  // 다이얼로그는 삭제 확인만 — 편집(이름 · 설명 · 조직)은 카드 안이다(규칙 13 · TASK-189 A7).
  const edit = useCrudEditDialog<BackgroundMap, UpsertMap>(crud, resetForm);
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selectedBackground && editingFor === selectedBackground.id;
  const startEdit = () => {
    if (!selectedBackground || !canWrite) return;
    resetForm(selectedBackground);
    setEditingFor(selectedBackground.id);
  };
  const cancelEdit = () => setEditingFor(null);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // 좌 452 px — 고르기 위한 정보만. 소스 종류·파일명은 이름 아래 서브라인으로
  // 합치고(둘 다 "어느 도면인가"를 말한다), 등록일은 상세 속성으로 옮겼다.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('backgrounds.columns.name'),
        flex: 1,
        minWidth: 200,
        renderCell: (params) => {
          const sub = [params.row.cad_source_type, params.row.cad_source_filename]
            .filter(Boolean)
            .join(' · ');
          return (
            <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
              <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3 }}>
                {String(params.row.name)}
              </Typography>
              {/* 서브라인은 셀의 **접근성 이름에서 제외**한다 — 이름으로 행을 찾는
                  코드(E2E 포함)와 낭독기가 「이름」 하나로 셀을 부르게. */}
              <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                {sub || '—'}
              </Typography>
            </Stack>
          );
        },
      },
      {
        field: 'organization_id',
        headerName: t('organizations.field.label'),
        width: 120,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
    ],
    [t, orgLabel],
  );

  const bodyOf = (values: BackgroundFormValues): UpsertMap => ({
    name: values.name,
    description: values.description.trim() || null,
    cad_source_type: editingRow?.cad_source_type ?? null,
    cad_source_filename: editingRow?.cad_source_filename ?? null,
    organization_id: values.organization_id || null,
  });
  const saveInline = form.handleSubmit(async (values) => {
    if (!selectedBackground) return;
    setInlineSaving(true);
    try {
      // 낙관적 잠금: 카드가 보여 준 행과 서버 행이 같을 때만 그 ETag 로 쓴다(운반물 카드와 같은 뜻).
      const { data, etag } = await crud.getForEdit(selectedBackground.id);
      if (data.updated_at !== selectedBackground.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      await crud.update(selectedBackground.id, bodyOf(values), etag);
      setEditingFor(null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
      }
    } finally {
      setInlineSaving(false);
    }
  });

  const openWizard = (target: Omit<NonNullable<typeof wizard>, 'seq'>) =>
    setWizard((prev) => ({ seq: (prev?.seq ?? 0) + 1, ...target }));

  /** 되돌리기 — 배경은 늘 새 버전으로 재발행된다(자산 폴더 공유 · ADR-065 결정 5). */
  const restore = async (row: VersionRow) => {
    const target = mapVersions.versions.find((v) => v.version_no === row.version);
    if (!target || !selectedBackground) return;
    try {
      const published = await apiClient.post<MapVersion>(`/maps/${selectedBackground.id}/versions/${target.id}/restore`, {});
      dispatch(notificationEnqueued(tc('versions.restored', { from: row.version, to: published.version_no }), 'success'));
      mapVersions.refresh();
      crud.refresh();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      throw error;
    }
  };

  return (
    <Box
      sx={{
        px: 3.5,
        py: 2,
        height: '100%',
        boxSizing: 'border-box',
        display: 'flex',
        flexDirection: 'column',
        gap: 1.5,
      }}
    >
      {addOpen && (
        <BackgroundAddDialog
          open
          onClose={() => setAddOpen(false)}
          onStaged={(staged) => {
            setAddOpen(false);
            crud.refresh();
            // 방금 만든 배경 — 첫 발행이 v1 이다.
            openWizard({ mapId: staged.map.id, mapName: staged.map.name, nextVersionNo: 1, staged });
          }}
          onBlankCreated={() => {
            setAddOpen(false);
            crud.refresh();
          }}
        />
      )}

      {wizard ? (
        <BackgroundImportWizard
          // 열 때마다 새로 시작한다 — 리셋 effect 대신 리마운트(J4 선례).
          key={`import-${wizard.seq}`}
          mapId={wizard.mapId}
          mapName={wizard.mapName}
          nextVersionNo={wizard.nextVersionNo}
          initialStaged={wizard.staged ? { file: wizard.staged.file, analysis: wizard.staged.analysis } : null}
          onClose={() => setWizard(null)}
          onBrowseList={() => {
            const mapId = wizard.mapId;
            setWizard(null);
            crud.refresh();
            selectBackground(mapId);
          }}
          onPublished={() => {
            // 카탈로그 행(소스 종류·파일명·version)이 발행으로 갱신된다.
            crud.refresh();
            mapVersions.refresh();
          }}
        />
      ) : (
      <MasterDetailLayout
        placeholder={{
          title: t('backgrounds.detail.placeholderTitle'),
          description: t('backgrounds.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('backgrounds.title')}
            titleAdornment={<PageGuide page="backgrounds" />}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={toggleSelected}
            selectedRowId={selectedId}
            toolbarSlot={
              // 다른 여덟 뷰와 같이 **감싸지 않고** 그대로 넘긴다(#113 — `fillHeight` 규칙).
              <>
                <SearchField placeholder={t('backgrounds.filterPlaceholder')} defaultValue={returned?.name ?? ''} onChange={onNameFilterChange} />
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canWrite ? () => setAddOpen(true) : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            // 핀한 솔루션이 있으면 서버가 409 로 막는다 — 누르기 전에 잠그고 사유를 말한다(규칙 18).
            deleteBlockedReason={(row) =>
              row.solution_count > 0 ? t('backgrounds.deleteBlocked', { count: row.solution_count }) : null
            }
          />
        }
        detail={
          selectedBackground ? (
            <MasterDetailShell
              title={selectedBackground.name}
              // 제목 옆 배지는 **발행 버전**이다 — 계보에서 직접 온 값이라 아래 버전 표와
              // 절대 어긋나지 않는다. 미발행이면 그렇게 말한다.
              titleAdornment={
                <Chip
                  color={latestVersion ? 'primary' : 'default'}
                  variant="outlined"
                  label={
                    latestVersion
                      ? t('backgrounds.detail.currentVersion', { version: latestVersion.version_no })
                      : t('backgrounds.detail.notPublished')
                  }
                />
              }
              subtitle={selectedBackground.description ?? undefined}
              headerEditor={
                editing ? (
                  <Controller
                    name="name"
                    control={form.control}
                    render={({ field, fieldState }) => (
                      <TextField
                        {...field}
                        fullWidth
                        label={t('backgrounds.form.name')}
                        error={!!fieldState.error}
                        helperText={fieldState.error?.message}
                      />
                    )}
                  />
                ) : undefined
              }
              editing={editing}
              footer={
                editing ? (
                  <EditToggleBar onCancel={cancelEdit} onSave={() => void saveInline()} saving={inlineSaving} />
                ) : undefined
              }
              tabs={{
                value: tab,
                onChange: (key) => setTabFor({ id: selectedBackground.id, tab: key }),
                items: [
                  { key: 'compose', label: tc('detail.compose') },
                  { key: 'versions', label: tc('versions.tab'), count: versionRows?.length },
                  // 참조 = 셋째 탭(디자인 답 3 · 규약 · 작업양식 · 작업지시서와 같은 자리). 구성 = 속성 격자만.
                  { key: 'references', label: t('references.tab'), count: referenceRows?.length },
                ],
              }}
              actions={
                canWrite ? (
                  <>
                    {/* 배경만 「편집」 = 「편집기 열기」(시안 C 답) — 최신 버전에서 출발한다. 못 열면 사유를 그 자리에서 말한다. */}
                    <Tooltip title={editorBlocked ?? ''}>
                      <span>
                        <Button
                          variant="outlined"
                          color="inherit"
                          disabled={mapVersions.loading || editorBlocked !== null}
                          data-testid="background-open-editor"
                          onClick={() => navigate(`/master/backgrounds/${selectedBackground.id}/editor`)}
                        >
                          {t('backgrounds.detail.openEditor')}
                        </Button>
                      </span>
                    </Tooltip>
                    {/* 기존 배경의 새 버전 = 파일 임포트(위저드) 전용(디자인 D-B3) — 칸의 주 액션이라 채운 primary(색 규칙). */}
                    <Button
                      variant="contained"
                      startIcon={<UploadIcon />}
                      onClick={() =>
                        openWizard({
                          mapId: selectedBackground.id,
                          mapName: selectedBackground.name,
                          nextVersionNo: (latestVersion?.version_no ?? 0) + 1,
                          staged: null,
                        })
                      }
                    >
                      {t('backgrounds.detail.newVersion')}
                    </Button>
                  </>
                ) : undefined
              }
              onEdit={canWrite ? startEdit : undefined}
              attributes={tab !== 'compose' ? undefined : [
                {
                  label: t('organizations.field.label'),
                  value: orgLabel(selectedBackground.organization_id),
                  editor: editing ? (
                    <Controller
                      name="organization_id"
                      control={form.control}
                      render={({ field }) => (
                        <OrganizationSelect
                          organizations={orgs.organizations}
                          value={field.value}
                          onChange={(value) => field.onChange(value ?? '')}
                        />
                      )}
                    />
                  ) : undefined,
                },
                {
                  label: t('backgrounds.detail.sourceFile'),
                  value: latestVersion?.source_filename ?? selectedBackground.cad_source_filename,
                },
                {
                  label: t('backgrounds.detail.sourceType'),
                  value: latestVersion?.source_format ?? selectedBackground.cad_source_type,
                },
                // 좌표계·원점·축척은 배경이 아니라 **발행 버전**이 소유한다(ADR-028).
                {
                  label: t('backgrounds.detail.crs'),
                  value: latestVersion
                    ? `${latestVersion.crs.y_axis_down ? 'Y↓' : 'Y↑'} · m`
                    : t('backgrounds.detail.notPublished'),
                },
                {
                  label: t('backgrounds.detail.origin'),
                  value: latestVersion
                    ? `(${latestVersion.crs.origin_x.toFixed(1)}, ${latestVersion.crs.origin_y.toFixed(1)})`
                    : t('backgrounds.detail.notPublished'),
                },
                {
                  label: t('backgrounds.detail.scale'),
                  value: latestVersion
                    ? t('backgrounds.detail.scaleValue', { metres: latestVersion.crs.unit_scale })
                    : t('backgrounds.detail.notPublished'),
                },
                {
                  label: t('backgrounds.detail.extent'),
                  value: latestVersion
                    ? t('backgrounds.import.crs.extentValue', {
                        width: (latestVersion.extent.max_x - latestVersion.extent.min_x).toFixed(1),
                        height: (latestVersion.extent.max_y - latestVersion.extent.min_y).toFixed(1),
                      })
                    : t('backgrounds.detail.notPublished'),
                },
                {
                  label: t('backgrounds.detail.createdAt'),
                  value: formatDate(selectedBackground.created_at),
                },
              ]}
              // 설명은 읽기에서 부제가 들고, 편집 중에는 격자 뒤 전폭 칸으로 선다(규칙 28 — 늘어나는 칸은 마지막에 넓게).
              extra={
                editing ? (
                  <Controller
                    name="description"
                    control={form.control}
                    render={({ field }) => (
                      <TextField
                        {...field}
                        fullWidth
                        multiline
                        minRows={2}
                        label={t('backgrounds.form.description')}
                        placeholder={t('backgrounds.form.descriptionPlaceholder')}
                      />
                    )}
                  />
                ) : undefined
              }
            >
              {tab === 'versions' ? (
                <VersionTab
                  rows={versionRows}
                  error={mapVersions.error}
                  label={t('backgrounds.versions.title')}
                  canRestore={canWrite}
                  restoreOutcome={{ bump: true, next: (latestVersion?.version_no ?? 0) + 1 }}
                  onRestore={restore}
                  rowEdit={
                    canWrite
                      ? {
                          onEdit: (row) => {
                            const target = mapVersions.versions.find((v) => v.version_no === row.version);
                            if (target) navigate(`/master/backgrounds/${selectedBackground.id}/editor?from=${target.id}`);
                          },
                        }
                      : undefined
                  }
                  truncated={mapVersions.truncated}
                />
              ) : tab === 'references' ? (
                <Box data-testid="background-references">
                  <ReferenceTable rows={referenceRows} error={mapSolutions.error} latest={latestVersion?.version_no ?? null} />
                </Box>
              ) : null}
            </MasterDetailShell>
          ) : null
        }
      />
      )}

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
