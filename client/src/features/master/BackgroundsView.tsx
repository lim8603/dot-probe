import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Button,
  Chip,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { UploadFile as UploadIcon } from '@mui/icons-material';
import { useTranslation } from 'react-i18next';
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
import { useWorldPacks } from '../solution/useWorldPacks';
import { useMapVersions, type MapVersionsState } from './useMapVersions';
import BackgroundImportWizard from './BackgroundImportWizard';
import { usePermission } from '../auth/usePermission';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';

type BackgroundMap = components['schemas']['Map'];
type UpsertMap = components['schemas']['UpsertMap'];
type Solution = components['schemas']['Solution'];

interface BackgroundFormValues {
  name: string;
  description: string;
  cad_source_type: string;
  cad_source_filename: string;
  organization_id: string;
}

const EMPTY_FORM: BackgroundFormValues = {
  name: '',
  description: '',
  cad_source_type: '',
  cad_source_filename: '',
  organization_id: '',
};

/**
 * 선택된 배경의 **발행 버전(MapVersion)** 계보 — 임포트가 만들어내는 축
 * (ADR-028). 아래 월드팩 계보와는 다른 층이다: 이건 배경 자체의 발행 단위
 * (원본 + 레이어 매핑 + CRS + 타일)이고, 월드팩은 합성 IR 산출물이다.
 */
function BackgroundMapVersions({ state }: { state: MapVersionsState }) {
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

  return (
    <>
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell width={80}>{t('backgrounds.versions.version')}</TableCell>
            <TableCell>{t('backgrounds.versions.hash')}</TableCell>
            <TableCell width={160}>{t('backgrounds.versions.extent')}</TableCell>
            <TableCell width={120}>{t('backgrounds.versions.tiles')}</TableCell>
            <TableCell width={200}>{t('backgrounds.versions.publishedAt')}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {versions.map((version) => (
            <TableRow key={version.id}>
              <TableCell sx={{ fontFamily: 'monospace' }}>v{version.version_no}</TableCell>
              <TableCell sx={{ fontFamily: 'monospace', fontSize: 13 }}>
                {version.content_hash.slice(0, 16)}…
              </TableCell>
              <TableCell>
                {(version.extent.max_x - version.extent.min_x).toFixed(1)} ×{' '}
                {(version.extent.max_y - version.extent.min_y).toFixed(1)} m
              </TableCell>
              <TableCell>
                {t('backgrounds.versions.tileSummary', {
                  count: version.tile_count,
                  maxZoom: version.tile_max_zoom,
                })}
              </TableCell>
              <TableCell>{new Date(version.created_at).toLocaleString(i18n.language)}</TableCell>
            </TableRow>
          ))}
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

/** 선택된 배경의 발행 버전(월드팩) 계보 — 읽기 전용 서브컴포넌트. */
function BackgroundVersionLineage({ mapId }: { mapId: string }) {
  const { t, i18n } = useTranslation('solution');
  const { packs, loading, error, truncated } = useWorldPacks(mapId);

  if (loading) {
    return (
      <Typography variant="body2" color="text.secondary">
        {t('backgrounds.lineage.loading')}
      </Typography>
    );
  }
  if (error) {
    return (
      <Typography variant="body2" color="error">
        {t('backgrounds.lineage.error')}
      </Typography>
    );
  }
  if (packs.length === 0) {
    return (
      <Typography variant="body2" color="text.disabled">
        {t('backgrounds.lineage.empty')}
      </Typography>
    );
  }

  return (
    <>
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell>{t('backgrounds.lineage.hash')}</TableCell>
            <TableCell width={200}>{t('backgrounds.lineage.publishedAt')}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {packs.map((p) => (
            <TableRow key={p.id}>
              <TableCell sx={{ fontFamily: 'monospace', fontSize: 13 }}>
                {p.world_pack_hash.slice(0, 16)}…
              </TableCell>
              <TableCell>{new Date(p.created_at).toLocaleString(i18n.language)}</TableCell>
            </TableRow>
          ))}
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
 * 이 배경을 핀한 솔루션 (ui_spec §3.1.1 배경 행, 시안 `MapMasterDetail`).
 *
 * 서버 변경 없이 파생된다 — `/solutions` 는 이미 `map_id` 를 exact 필터로 받고
 * (`entities/solutions.rs` `SPEC.filter_exact`), 핀 대상은 솔루션의
 * `world_pack_hash` 다. 그 해시가 이 배경의 **최신 월드팩** 해시와 다르면
 * "업데이트 가능"이다(ADR-020: 재핀은 수동, 자동 전파 없음).
 *
 * 계보를 아직 못 읽었으면 칩을 띄우지 않는다 — 로딩 중 빈 배열을 최신으로
 * 읽으면 **모든 솔루션이 한순간 "업데이트 가능"으로 보인다**(없는 작업을
 * 만들어내는 오보).
 */
function BackgroundPinnedSolutions({ mapId }: { mapId: string }) {
  const { t } = useTranslation('solution');
  // `useWorldPacks`/`useMapVersions` 와 같은 키 전환 규율 — 배경이 바뀌면
  // 이전 결과를 **렌더 중에** 폐기한다. effect 안에서 초기화하면 한 프레임
  // 동안 이전 배경의 솔루션이 새 배경의 것인 척 서빙된다.
  const [fetched, setFetched] = useState<{
    mapId: string;
    rows: Solution[];
    error: string | null;
  } | null>(null);
  const [prevMapId, setPrevMapId] = useState(mapId);
  const { packs, loading: packsLoading } = useWorldPacks(mapId);

  if (mapId !== prevMapId) {
    setPrevMapId(mapId);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<Solution>>(
        `/solutions${buildPageQuery({
          page: 0,
          pageSize: 50,
          sort: 'updated_at:desc',
          filters: { map_id: mapId },
        })}`,
      )
      .then((paged) => {
        if (!cancelled) setFetched({ mapId, rows: paged.items, error: null });
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setFetched({
            mapId,
            rows: [],
            error: err instanceof Error ? err.message : String(err),
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [mapId]);

  const current = fetched?.mapId === mapId ? fetched : null;
  const rows = current?.error ? null : (current?.rows ?? null);
  const error = current?.error ?? null;
  const latestPackHash = packsLoading || packs.length === 0 ? null : packs[0].world_pack_hash;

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
    <Table size="small">
      <TableHead>
        <TableRow>
          <TableCell>{t('backgrounds.pinned.solution')}</TableCell>
          <TableCell width={140}>{t('backgrounds.pinned.pin')}</TableCell>
          <TableCell width={110}>{t('backgrounds.pinned.lifecycle')}</TableCell>
          <TableCell width={110} />
        </TableRow>
      </TableHead>
      <TableBody>
        {rows.map((solution) => (
          <TableRow key={solution.id}>
            <TableCell sx={{ fontWeight: 600 }}>{solution.name}</TableCell>
            <TableCell sx={{ fontFamily: 'monospace', fontSize: 12.5 }}>
              {solution.world_pack_hash.slice(0, 8)}…
            </TableCell>
            <TableCell>
              <Chip
                size="small"
                label={t(`solutions.lifecycle.${solution.lifecycle}`, solution.lifecycle)}
                color={solution.lifecycle === 'live' ? 'success' : 'default'}
                variant={solution.lifecycle === 'live' ? 'filled' : 'outlined'}
              />
            </TableCell>
            <TableCell>
              {latestPackHash && solution.world_pack_hash !== latestPackHash && (
                <Chip size="small" color="warning" label={t('backgrounds.pinned.outdated')} />
              )}
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

/**
 * 배경(Map) 기준정보 뷰 — Pattern A 단일 마스터 + 버전 계보 (ui_spec §3.1.1,
 * domain_model §3.7 Map, TASK-137 후속 잔여).
 *
 * 배경은 전역 기준정보 마스터(원본 CAD/도면/BIM + 파생 타일 + 좌표계의 버전
 * 계열, ADR-020). 물리 현장 1개 = 배경 1개. 여러 솔루션이 버전@해시로 핀
 * 참조한다. 발행된 버전(월드팩)은 불변이라 하단 계보는 읽기 전용.
 *
 * 명명은 ADR-024: UI 라벨 = "배경", 코드·API = `Map`/`maps`. 전역 `Map` 을
 * 가리지 않도록 클라 타입 별칭만 `BackgroundMap` 을 쓴다.
 *
 * **스코프 = 얇은 카탈로그(Master 결정).** 등록정보 CRUD + 발행 버전/해시 계보만.
 * CAD/도면/BIM 임포트·타일 피라미드 미리보기·오버레이 편집기(OpenLayers, ADR-023)는
 * 명시 이연 — TASK-059(편집기), OQ-UI-001/002.
 */
export default function BackgroundsView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<BackgroundMap, UpsertMap>('maps');
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedBackground,
    selectedId,
    toggle: toggleSelected,
  } = useMasterDetailSelection(crud.items);

  const [wizardOpen, setWizardOpen] = useState(false);
  // 위저드를 열 때마다 리마운트해 이전 진행 상태가 새 임포트에 남지 않게 한다.
  const [wizardSeq, setWizardSeq] = useState(0);

  // 발행 버전 계보는 **뷰에서 한 번만** 읽는다 — 계보 표와 상세 속성(좌표계·
  // 원점·축척)이 같은 데이터를 쓰므로 각자 부르면 선택할 때마다 요청이 두 번
  // 나가고 둘이 서로 다른 순간의 계보를 보여줄 수 있다.
  const mapVersions = useMapVersions(selectedId ? String(selectedId) : null);
  const latestVersion = mapVersions.versions[0] ?? null;

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('backgrounds.validation.required')),
        description: z.string(),
        cad_source_type: z.string(),
        cad_source_filename: z.string(),
        organization_id: z.string(),
      }),
    [t],
  );

  const form = useForm<BackgroundFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // created_by 는 #101(B2)부터 서버가 토큰에서 유래·불변 관리한다 — 클라가
  // 원본을 되돌려 보내던 보존 우회(#096 originalCreatedBy)는 불필요해져 제거.
  const resetForm = useCallback(
    (data: BackgroundMap | null) => {
      form.reset({
        name: data?.name ?? '',
        description: data?.description ?? '',
        cad_source_type: data?.cad_source_type ?? '',
        cad_source_filename: data?.cad_source_filename ?? '',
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
              {/* 서브라인은 셀의 **접근성 이름에서 제외**한다. 넣으면 이 셀의
                  이름이 "1층 피킹장 DXF · site-plan.dxf" 한 덩어리가 되어,
                  스크린리더가 그렇게 읽고 이름으로 행을 찾는 코드(E2E 포함)가
                  전부 어긋난다. 보조 정보는 눈으로만 읽는다. */}
              <Typography aria-hidden noWrap sx={{ fontSize: 11.5, color: 'text.disabled' }}>
                {sub || '—'}
              </Typography>
            </Stack>
          );
        },
      },
      // 시안 좌측 3열은 "최신 버전"이지만 그건 **발행 버전**(`MapVersion.
      // version_no`)이고, 목록 행이 들고 있는 `Map.version` 은 낙관적 잠금
      // 카운터다(서버 `entities/maps.rs` — 편집할 때마다 +1). 그걸 "v2" 로
      // 띄우면 발행 계보가 v1 뿐인 배경이 v2 인 것처럼 읽힌다. 계약이 행마다
      // 최신 발행 번호를 주지 않으므로 목록에서는 빼고 상세에서만 밝힌다.
      {
        field: 'created_at',
        headerName: t('backgrounds.columns.createdAt'),
        width: 110,
        valueFormatter: (value: string) => new Date(value).toLocaleDateString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertMap = {
      name: values.name,
      description: values.description.trim() || null,
      cad_source_type: values.cad_source_type.trim() || null,
      cad_source_filename: values.cad_source_filename.trim() || null,
      organization_id: values.organization_id || null,
    };
    await edit.submit(body);
  });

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
      {/* 임포트가 무엇을 받는지에 대한 안내라 **선택 전에** 보여야 한다 —
          상세 패널로 옮겼더니 배경을 하나 고르기 전에는 보이지 않았고, 정작
          임포트하려는 사람은 아직 아무것도 고르지 않은 상태다. */}
      <Alert severity="info" icon={false} sx={{ py: 0.25, flex: 'none' }}>
        <Typography variant="caption">{t('backgrounds.deferredNotice')}</Typography>
      </Alert>

      {wizardOpen && (
        <BackgroundImportWizard
          // 열 때마다 새로 시작한다 — 리셋 effect 대신 리마운트(J4 선례).
          key={`import-${wizardSeq}`}
          open
          maps={crud.items}
          initialMapId={selectedId ? String(selectedId) : null}
          onClose={() => setWizardOpen(false)}
          onBrowseList={() => {
            setWizardOpen(false);
            crud.refresh();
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
            rows={crud.items as unknown as Array<Record<string, unknown>>}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={toggleSelected}
            selectedRowId={selectedId}
            toolbarSlot={
              // 다른 여덟 뷰와 같이 **감싸지 않고** 그대로 넘긴다. `<Stack>` 으로
              // 한 겹 싸면 `fillHeight` 의 `> .MuiTextField-root:first-of-type`
              // 규칙이 Stack 에 막혀 검색 필드가 남는 폭을 못 먹고, 452 px 패널
              // 안에서 임포트 버튼이 글자 단위로 세로로 쪼개졌다(#113 육안).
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
                {canWrite && (
                  <Button
                    size="small"
                    variant="outlined"
                    startIcon={<UploadIcon />}
                    onClick={() => {
                      setWizardSeq((seq) => seq + 1);
                      setWizardOpen(true);
                    }}
                  >
                    {t('backgrounds.import.action')}
                  </Button>
                )}
              </>
            }
            onAdd={canWrite ? edit.openCreate : undefined}
            onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
          />
        }
        detail={
          selectedBackground ? (
            <MasterDetailShell
              title={selectedBackground.name}
              // 제목 옆 배지는 **발행 버전**이다 — 계보에서 직접 온 값이라
              // 아래 버전 표와 절대 어긋나지 않는다. 미발행이면 그렇게 말한다.
              titleAdornment={
                <Chip
                  size="small"
                  color={latestVersion ? 'primary' : 'default'}
                  variant={latestVersion ? 'filled' : 'outlined'}
                  label={
                    latestVersion
                      ? `v${latestVersion.version_no}`
                      : t('backgrounds.detail.notPublished')
                  }
                />
              }
              subtitle={selectedBackground.description ?? undefined}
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
                // 좌표계·원점·축척은 배경이 아니라 **발행 버전**이 소유한다
                // (ADR-028: CRS 는 배경 버전에 고정). 미발행이면 값이 없는 게
                // 정상이라 빈칸 대신 "미발행"으로 이유를 밝힌다.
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
                  label: t('backgrounds.detail.createdAt'),
                  value: new Date(selectedBackground.created_at).toLocaleDateString(i18n.language),
                },
                // 시안에 있으나 계약에 없는 자리 (#113, 이월 A8). 미리보기
                // 캔버스·버전 비교는 필드가 아니라 화면 기능이라 이 격자가
                // 아니라 기존 사유 문구 관용구가 맡는다.
                { label: t('backgrounds.detail.floor'), value: null, pending: true },
              ]}
            >
              <Stack spacing={3}>
                <Box>
                  <Typography variant="subtitle2" sx={{ mb: 1 }}>
                    {t('backgrounds.versions.title')}
                  </Typography>
                  <BackgroundMapVersions state={mapVersions} />
                </Box>

                <Box>
                  <Typography variant="subtitle2" sx={{ mb: 1 }}>
                    {t('backgrounds.pinned.title')}
                  </Typography>
                  <BackgroundPinnedSolutions
                    key={selectedBackground.id}
                    mapId={selectedBackground.id}
                  />
                </Box>

                <Box>
                  <Typography variant="subtitle2" sx={{ mb: 1 }}>
                    {t('backgrounds.lineage.title')}
                  </Typography>
                  <BackgroundVersionLineage
                    key={selectedBackground.id}
                    mapId={selectedBackground.id}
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
            <TextField {...field} label={t('backgrounds.form.description')} multiline minRows={2} />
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
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="cad_source_type"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                label={t('backgrounds.form.sourceType')}
                helperText={t('backgrounds.form.sourceTypeHelper')}
                fullWidth
              />
            )}
          />
          <Controller
            name="cad_source_filename"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                label={t('backgrounds.form.sourceFile')}
                fullWidth
                slotProps={{ input: { sx: { fontFamily: 'monospace' } } }}
              />
            )}
          />
        </Box>
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
