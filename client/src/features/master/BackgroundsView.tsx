import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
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
import type { GridColDef } from '@mui/x-data-grid';
import { UploadFile as UploadIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink } from 'react-router-dom';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { useMapVersions, type MapVersionsState } from './useMapVersions';
import BackgroundImportWizard from './BackgroundImportWizard';
import BackgroundAddDialog, { type StagedBackground } from './BackgroundAddDialog';
import { originOf } from './mapVersionJobs';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';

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
 * 「버전」 표 — 버전 · 발행 시각 · 발행자 · 출처 · 참조 n(ADR-065 Amendment 1 결정 7 ·
 * 시안 `MapMasterDetail` ④). 사람이 적는 설명 칸은 없다. 최신 행은 「현재」 칩, 옛 행은
 * 「되돌리기」(확인만 · 결정 9) — 되돌리면 v{n+1} 이 서고 출처에 「v{n} 에서 복원」이 선다.
 */
function BackgroundMapVersions({
  state,
  solutions,
  canWrite,
  onRestore,
}: {
  state: MapVersionsState;
  solutions: Solution[] | null;
  canWrite: boolean;
  onRestore: (version: MapVersion) => void;
}) {
  const { t, i18n } = useTranslation('solution');
  const { versions, loading, error, truncated } = state;

  if (loading) {
    return (
      <Typography variant="body2" color="text.secondary">
        {t('backgrounds.versions.loading')}
      </Typography>
    );
  }
  if (error) {
    return (
      <Typography variant="body2" color="error">
        {t('backgrounds.versions.error')}
      </Typography>
    );
  }
  if (versions.length === 0) {
    return (
      <Typography variant="body2" color="text.disabled">
        {t('backgrounds.versions.empty')}
      </Typography>
    );
  }
  const newestId = versions[0]?.id;
  const originText = (version: MapVersion) => {
    const origin = originOf(version);
    switch (origin.kind) {
      case 'restored':
        return t('backgrounds.versions.origin.restored', { from: origin.from });
      case 'import':
        return t('backgrounds.versions.origin.import', { format: origin.format });
      case 'blank':
        return t('backgrounds.versions.origin.blank');
      default:
        return t('backgrounds.versions.origin.editor');
    }
  };

  return (
    <>
      <Table size="small" aria-label={t('backgrounds.versions.title')}>
        <TableHead>
          <TableRow>
            <TableCell width={110}>{t('backgrounds.versions.version')}</TableCell>
            <TableCell width={170}>{t('backgrounds.versions.publishedAt')}</TableCell>
            <TableCell width={120}>{t('backgrounds.versions.publishedBy')}</TableCell>
            <TableCell>{t('backgrounds.versions.origin.label')}</TableCell>
            <TableCell width={70} align="right">
              {t('backgrounds.versions.refs')}
            </TableCell>
            <TableCell width={110} />
          </TableRow>
        </TableHead>
        <TableBody>
          {versions.map((version) => {
            const current = version.id === newestId;
            const refs = solutions ? solutions.filter((s) => s.map_version_id === version.id).length : null;
            return (
              <TableRow key={version.id} selected={current}>
                <TableCell sx={{ fontFamily: 'monospace' }}>
                  <Stack direction="row" spacing={0.75} alignItems="center">
                    <span>v{version.version_no}</span>
                    {current && (
                      <Chip size="small" color="primary" label={t('backgrounds.versions.current')} sx={{ height: 20, fontSize: 11 }} />
                    )}
                  </Stack>
                </TableCell>
                <TableCell>{new Date(version.created_at).toLocaleString(i18n.language)}</TableCell>
                <TableCell>{version.created_by_name ?? '—'}</TableCell>
                <TableCell>
                  <Tooltip title={`${version.source_filename} · ${version.content_hash.slice(0, 8)}`}>
                    <span>{originText(version)}</span>
                  </Tooltip>
                </TableCell>
                <TableCell align="right">{refs == null ? '…' : refs}</TableCell>
                <TableCell align="right">
                  {canWrite && !current && (
                    <Button size="small" onClick={() => onRestore(version)}>
                      {t('backgrounds.versions.restore')}
                    </Button>
                  )}
                </TableCell>
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
      {truncated && (
        <Typography variant="caption" color="text.secondary" sx={{ mt: 1, display: 'block' }}>
          {t('backgrounds.lineage.truncated')}
        </Typography>
      )}
    </>
  );
}

/**
 * 「참조 솔루션」 (디자인 A 답 — 넷 같은 이름 · 같은 표: 솔루션 · 상태 · 핀 버전). 배경만
 * 핀이 최신보다 낮으면 핀 버전에 ↑(경고색)가 붙는다 — 재핀은 솔루션 상세에서 한다.
 */
function BackgroundReferencingSolutions({
  rows,
  error,
  versions,
}: {
  rows: Solution[] | null;
  error: string | null;
  versions: MapVersion[];
}) {
  const { t } = useTranslation('solution');
  const latest = versions[0] ?? null;
  const numberOf = (id: string | null | undefined) => versions.find((v) => v.id === id)?.version_no ?? null;

  if (error) {
    return (
      <Typography variant="body2" color="error">
        {error}
      </Typography>
    );
  }
  if (rows === null) {
    return (
      <Typography variant="body2" color="text.secondary">
        {t('backgrounds.pinned.loading')}
      </Typography>
    );
  }
  if (rows.length === 0) {
    return (
      <Typography variant="body2" color="text.disabled">
        {t('backgrounds.pinned.empty')}
      </Typography>
    );
  }

  return (
    <Table size="small" aria-label={t('backgrounds.pinned.title')}>
      <TableHead>
        <TableRow>
          <TableCell>{t('backgrounds.pinned.solution')}</TableCell>
          <TableCell width={110}>{t('backgrounds.pinned.lifecycle')}</TableCell>
          <TableCell width={130} align="right">
            {t('backgrounds.pinned.pin')}
          </TableCell>
        </TableRow>
      </TableHead>
      <TableBody>
        {rows.map((solution) => {
          const pinned = numberOf(solution.map_version_id);
          const outdated = pinned != null && latest != null && pinned < latest.version_no;
          return (
            <TableRow key={solution.id}>
              <TableCell sx={{ fontWeight: 600 }}>
                <Typography
                  variant="body2"
                  component={RouterLink}
                  to={`/solutions/${solution.id}`}
                  sx={{ color: 'primary.main', textDecoration: 'none', fontWeight: 600 }}
                >
                  {solution.name}
                </Typography>
              </TableCell>
              <TableCell>
                <Chip
                  size="small"
                  label={t(`solutions.lifecycle.${solution.lifecycle}`, solution.lifecycle)}
                  color={solution.lifecycle === 'live' ? 'success' : 'default'}
                  variant={solution.lifecycle === 'live' ? 'filled' : 'outlined'}
                />
              </TableCell>
              <TableCell align="right" sx={{ fontFamily: 'monospace' }}>
                {pinned == null ? (
                  <Typography variant="caption" color="text.disabled">
                    {t('backgrounds.pinned.unpinned')}
                  </Typography>
                ) : outdated ? (
                  // ↑ = 최신보다 낮은 핀 — 글자로도 말한다(색만으로 뜻을 싣지 않는다).
                  <Tooltip title={t('backgrounds.pinned.outdatedHint', { latest: latest?.version_no })}>
                    <Box component="span" sx={{ color: 'warning.main', fontWeight: 700 }}>
                      v{pinned} ↑
                      <Box component="span" sx={{ position: 'absolute', width: 1, height: 1, overflow: 'hidden', clip: 'rect(0 0 0 0)' }}>
                        {t('backgrounds.pinned.outdated')}
                      </Box>
                    </Box>
                  </Tooltip>
                ) : (
                  `v${pinned}`
                )}
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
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
 * 명명은 ADR-024: UI 라벨 = "배경", 코드·API = `Map`/`maps`. 전역 `Map` 을
 * 가리지 않도록 클라 타입 별칭만 `BackgroundMap` 을 쓴다.
 */
export default function BackgroundsView() {
  const { t, i18n } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<BackgroundMap, UpsertMap>('maps');
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedBackground,
    selectedId,
    toggle: toggleSelected,
    select: selectBackground,
  } = useMasterDetailSelection(crud.items);

  const [addOpen, setAddOpen] = useState(false);
  const [wizard, setWizard] = useState<{ seq: number; mapId: string | null; staged: StagedBackground | null } | null>(null);
  const [restoreTarget, setRestoreTarget] = useState<MapVersion | null>(null);
  const [restoring, setRestoring] = useState(false);

  // 발행 버전 계보와 참조 솔루션은 **뷰에서 한 번만** 읽는다 — 버전 표 · 상세 속성 ·
  // 참조 표 · 「참조 n」이 같은 순간의 데이터를 본다.
  const mapVersions = useMapVersions(selectedId ? String(selectedId) : null);
  const latestVersion = mapVersions.versions[0] ?? null;
  // 되돌리기 뒤에도 참조 표는 그대로다 — 핀은 움직이지 않는다(ADR-065 결정 5).
  const mapSolutions = useMapSolutions(selectedId ? String(selectedId) : null);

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
  const edit = useCrudEditDialog<BackgroundMap, UpsertMap>(crud, resetForm);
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
              <Typography noWrap sx={{ fontSize: 13.5, fontWeight: 600, lineHeight: 1.3 }}>
                {String(params.row.name)}
              </Typography>
              {/* 서브라인은 셀의 **접근성 이름에서 제외**한다 — 이름으로 행을 찾는
                  코드(E2E 포함)와 낭독기가 「이름」 하나로 셀을 부르게. */}
              <Typography aria-hidden noWrap sx={{ fontSize: 11.5, color: 'text.disabled' }}>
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

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertMap = {
      name: values.name,
      description: values.description.trim() || null,
      cad_source_type: editingRow?.cad_source_type ?? null,
      cad_source_filename: editingRow?.cad_source_filename ?? null,
      organization_id: values.organization_id || null,
    };
    await edit.submit(body);
  });

  const openWizard = (mapId: string | null, staged: StagedBackground | null) =>
    setWizard((prev) => ({ seq: (prev?.seq ?? 0) + 1, mapId, staged }));

  const restore = async () => {
    if (!restoreTarget || !selectedBackground) return;
    setRestoring(true);
    try {
      const row = await apiClient.post<MapVersion>(
        `/maps/${selectedBackground.id}/versions/${restoreTarget.id}/restore`,
        {},
      );
      dispatch(notificationEnqueued(t('backgrounds.versions.restored', { from: restoreTarget.version_no, to: row.version_no }), 'success'));
      setRestoreTarget(null);
      mapVersions.refresh();
      crud.refresh();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
    } finally {
      setRestoring(false);
    }
  };

  return (
    <Box
      sx={{
        p: 2,
        height: '100%',
        boxSizing: 'border-box',
        display: 'flex',
        flexDirection: 'column',
        gap: 1.5,
      }}
    >
      {/* 임포트가 무엇을 받는지에 대한 안내라 **선택 전에** 보여야 한다. */}
      <Alert severity="info" icon={false} sx={{ py: 0.25, flex: 'none' }}>
        <Typography variant="caption">{t('backgrounds.deferredNotice')}</Typography>
      </Alert>

      {addOpen && (
        <BackgroundAddDialog
          open
          onClose={() => setAddOpen(false)}
          onStaged={(staged) => {
            setAddOpen(false);
            crud.refresh();
            openWizard(staged.map.id, staged);
          }}
          onBlankCreated={() => {
            setAddOpen(false);
            crud.refresh();
          }}
        />
      )}

      {wizard && (
        <BackgroundImportWizard
          // 열 때마다 새로 시작한다 — 리셋 effect 대신 리마운트(J4 선례).
          key={`import-${wizard.seq}`}
          open
          maps={crud.items}
          initialMapId={wizard.mapId}
          initialStaged={wizard.staged ? { mapId: wizard.staged.map.id, file: wizard.staged.file, analysis: wizard.staged.analysis } : null}
          onClose={() => setWizard(null)}
          onBrowseList={() => {
            const mapId = wizard.mapId;
            setWizard(null);
            crud.refresh();
            if (mapId) selectBackground(mapId);
          }}
          onPublished={() => {
            // 카탈로그 행(소스 종류·파일명·version)이 발행으로 갱신된다.
            crud.refresh();
            mapVersions.refresh();
          }}
        />
      )}

      <MasterDetailLayout
        placeholder={{
          title: t('backgrounds.detail.placeholderTitle'),
          description: t('backgrounds.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('backgrounds.title')}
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
                <TextField
                  size="small"
                  placeholder={t('backgrounds.filterPlaceholder')}
                  onChange={(e) => onNameFilterChange(e.target.value.trim())}
                />
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canWrite ? () => setAddOpen(true) : undefined}
            onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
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
                  size="small"
                  color={latestVersion ? 'primary' : 'default'}
                  variant={latestVersion ? 'filled' : 'outlined'}
                  label={
                    latestVersion
                      ? t('backgrounds.detail.currentVersion', { version: latestVersion.version_no })
                      : t('backgrounds.detail.notPublished')
                  }
                />
              }
              subtitle={selectedBackground.description ?? undefined}
              actions={
                canWrite ? (
                  // 기존 배경의 새 버전 = 파일 임포트(위저드). 편집기 발행은 TASK-175 S1.
                  <Button
                    size="small"
                    variant="outlined"
                    startIcon={<UploadIcon />}
                    onClick={() => openWizard(selectedBackground.id, null)}
                  >
                    {t('backgrounds.detail.newVersion')}
                  </Button>
                ) : undefined
              }
              onEdit={canWrite ? () => void edit.openEdit(selectedBackground.id) : undefined}
              attributes={[
                {
                  label: t('organizations.field.label'),
                  value: orgLabel(selectedBackground.organization_id),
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
                  value: new Date(selectedBackground.created_at).toLocaleDateString(i18n.language),
                },
                // 시안에 있으나 계약에 없는 자리 (#113, 이월 A8).
                { label: t('backgrounds.detail.floor'), value: null, pending: true },
              ]}
            >
              <Stack spacing={3}>
                <Box>
                  <Typography variant="subtitle2" sx={{ mb: 1 }}>
                    {t('backgrounds.pinned.title')}
                  </Typography>
                  <BackgroundReferencingSolutions
                    rows={mapSolutions.rows}
                    error={mapSolutions.error}
                    versions={mapVersions.versions}
                  />
                </Box>

                <Box>
                  <Typography variant="subtitle2" sx={{ mb: 1 }}>
                    {t('backgrounds.versions.title')}
                  </Typography>
                  <BackgroundMapVersions
                    state={mapVersions}
                    solutions={mapSolutions.rows}
                    canWrite={canWrite}
                    onRestore={setRestoreTarget}
                  />
                </Box>
              </Stack>
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('backgrounds.form.createTitle')}
        editTitle={t('backgrounds.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('backgrounds.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        <Controller
          name="description"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              label={t('backgrounds.form.description')}
              placeholder={t('backgrounds.form.descriptionPlaceholder')}
              helperText={t('backgrounds.form.descriptionHelp')}
              multiline
              minRows={2}
            />
          )}
        />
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
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />

      {/* 되돌리기 = 확인만(ADR-065 Amendment 1 결정 9) — 입력 칸 없이 한 줄. */}
      <Dialog open={!!restoreTarget} onClose={restoring ? undefined : () => setRestoreTarget(null)} maxWidth="xs" fullWidth>
        <DialogTitle>{t('backgrounds.versions.restoreTitle', { version: restoreTarget?.version_no })}</DialogTitle>
        <DialogContent>
          <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
            {t('backgrounds.versions.restoreSub')}
          </Typography>
          <Typography variant="body2">
            {t('backgrounds.versions.restoreConfirm', {
              next: (latestVersion?.version_no ?? 0) + 1,
              from: restoreTarget?.version_no,
            })}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRestoreTarget(null)} disabled={restoring}>
            {tc('action.cancel')}
          </Button>
          <Button variant="contained" onClick={() => void restore()} disabled={restoring}>
            {t('backgrounds.versions.restore')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
}
