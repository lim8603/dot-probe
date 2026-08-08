import { useEffect, useMemo, useState } from 'react';
import { Box, Chip, Stack, TextField, MenuItem, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import SwPackageUploadDialog from './SwPackageUploadDialog';
import { SW_TARGET_DEVICE_TYPES, formatFileSize, parseOsList } from './swPackageMeta';

type SwRelease = components['schemas']['SwRelease'];
type SwReleaseDetail = components['schemas']['SwReleaseDetail'];

/**
 * 같은 계열의 버전들 (시안 `SwPackageMasterDetail` 우측 "버전 계열").
 *
 * 0031 전에는 계열이 **파생 개념**이라 이름을 LIKE 로 조회한 뒤 클라가 정확
 * 일치로 다시 걸러야 했다(`nav` 가 `nav-core` 까지 잡았다). 이제 계열이 실제
 * 행이므로 **`package_id` 로 정확히** 좁힌다 — 다시 거를 것이 없다.
 *
 * 목록에서 클라가 모으지 않고 따로 조회하는 이유는 그대로다: 서버 페이지네이션
 * 때문에 같은 계열의 다른 버전이 다음 페이지에 있을 수 있다.
 */
function useVersionFamily(packageId: string | null) {
  const [fetched, setFetched] = useState<{ packageId: string; rows: SwRelease[] } | null>(null);
  const [prevId, setPrevId] = useState(packageId);

  if (packageId !== prevId) {
    setPrevId(packageId);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    if (!packageId) return undefined;
    let cancelled = false;
    void apiClient
      .get<Paged<SwRelease>>(
        `/sw-releases${buildPageQuery({
          page: 0,
          pageSize: 50,
          sort: 'created_at:desc',
          filters: { package_id: packageId },
        })}`,
      )
      .then((paged) => {
        if (!cancelled) setFetched({ packageId, rows: paged.items });
      })
      .catch(() => {
        if (!cancelled) setFetched({ packageId, rows: [] });
      });
    return () => {
      cancelled = true;
    };
  }, [packageId]);

  return fetched?.packageId === packageId ? fetched.rows : null;
}

/**
 * 한 릴리즈가 들고 있는 **OS별 빌드**. 목록 행은 `os_list` 로 접어 오므로
 * 해시·서명·크기는 상세를 열 때 따로 받는다(0031 — 파일이 아티팩트로 내려갔다).
 */
function useArtifacts(releaseId: string | null) {
  const [fetched, setFetched] = useState<SwReleaseDetail | null>(null);
  const [prevId, setPrevId] = useState(releaseId);

  // 선택이 바뀌면 **렌더 중에** 옛 값을 버린다 — effect 안에서 setState 를 부르면
  // 연쇄 렌더가 된다(`useVersionFamily` 와 같은 관용구).
  if (releaseId !== prevId) {
    setPrevId(releaseId);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    if (!releaseId) return undefined;
    let cancelled = false;
    void apiClient
      .get<SwReleaseDetail>(`/sw-releases/${releaseId}`)
      .then((detail) => {
        if (!cancelled) setFetched(detail);
      })
      .catch(() => {
        if (!cancelled) setFetched(null);
      });
    return () => {
      cancelled = true;
    };
  }, [releaseId]);

  return fetched?.id === releaseId ? fetched.artifacts : null;
}

/**
 * 소프트웨어 릴리즈 뷰 (TASK-058C → TASK-160 슬라이스 0, ui_spec §3.1.1).
 *
 * **이 화면은 릴리즈다.** 0031 전까지 `sw_packages` 한 행이 곧 `(이름, 버전)`
 * 이었고, ADR-046 이 3층을 세우며 *"이름만 패키지고 내용은 릴리즈"* 임을 확인했다.
 * 계열(1층)과 설치본(3층) 화면, 그리고 셋을 탭으로 가르는 시안 구조는
 * **슬라이스 2** 소관이다.
 *
 * 목록 + 등록(시안 J4) + 삭제. 릴리즈는 **발행 후 불변**이라 update 라우트가 없고
 * (고치려면 새 버전), 저장된 빌드는 전부 서명 검증을 통과한 것(BR-SOL-04)이라
 * 검증 칩은 상수다.
 */
export default function SwPackagesView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<SwRelease>('sw-releases');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  const family = useVersionFamily(selected?.package_id ?? null);
  const artifacts = useArtifacts(selected?.id ?? null);

  const [uploadOpen, setUploadOpen] = useState(false);
  // 열 때마다 key 를 갈아 다이얼로그를 리마운트한다 — 이전 입력/결과 초기화.
  const [uploadKey, setUploadKey] = useState(0);
  const [deleting, setDeleting] = useState<SwRelease | null>(null);
  const [removing, setRemoving] = useState(false);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('package_name', value);
  });

  // 좌 452 px — 계열(+대상 장치) · 버전 · OS. 해시·크기는 상세로 옮겼다.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'package_name',
        headerName: t('swPackages.columns.name'),
        flex: 1,
        minWidth: 180,
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: 13.5, fontWeight: 600, lineHeight: 1.3 }}>
              {String(params.row.package_name)}
            </Typography>
            {/* 서브라인은 셀 접근성 이름에서 제외 (BackgroundsView 와 동일 규율). */}
            <Typography aria-hidden noWrap sx={{ fontSize: 11.5, color: 'text.disabled' }}>
              {t(`swPackages.targets.${String(params.row.target_device_type)}`, {
                defaultValue: String(params.row.target_device_type),
              })}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'version',
        headerName: t('swPackages.columns.version'),
        width: 110,
        renderCell: (params) => (
          <Chip size="small" color="primary" variant="outlined" label={String(params.value)} />
        ),
      },
      {
        field: 'os_list',
        headerName: t('swPackages.columns.os'),
        width: 150,
        sortable: false,
        renderCell: (params) => (
          <Stack direction="row" spacing={0.5} sx={{ alignItems: 'center', height: '100%' }}>
            {parseOsList(String(params.value ?? '')).map((os) => (
              <Chip
                key={os}
                size="small"
                variant="outlined"
                label={t(`swPackages.os.${os}`, { defaultValue: os })}
              />
            ))}
          </Stack>
        ),
      },
    ],
    [t],
  );

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('swPackages.detail.placeholderTitle'),
          description: t('swPackages.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('swPackages.title')}
            titleBadge={crud.total}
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
                <TextField
                  size="small"
                  placeholder={t('swPackages.filterPlaceholder')}
                  onChange={(e) => onNameFilterChange(e.target.value.trim())}
                />
                <TextField
                  size="small"
                  select
                  value={crud.query.filters.target_device_type ?? ''}
                  label={t('swPackages.columns.target')}
                  sx={{ minWidth: 150 }}
                  onChange={(e) => patchFilter('target_device_type', e.target.value)}
                >
                  <MenuItem value="">{t('swPackages.filter.all')}</MenuItem>
                  {SW_TARGET_DEVICE_TYPES.map((target) => (
                    <MenuItem key={target} value={target}>
                      {t(`swPackages.targets.${target}`)}
                    </MenuItem>
                  ))}
                </TextField>
              </>
            }
            onAdd={
              canWrite
                ? () => {
                    setUploadKey((k) => k + 1);
                    setUploadOpen(true);
                  }
                : undefined
            }
            onDelete={
              canWrite
                ? (id) => setDeleting(crud.items.find((p) => p.id === id) ?? null)
                : undefined
            }
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.package_name}
              titleAdornment={
                <>
                  <Chip size="small" color="primary" label={selected.version} />
                  <Chip
                    size="small"
                    color="success"
                    variant="outlined"
                    label={t('swPackages.verified')}
                  />
                </>
              }
              subtitle={t(`swPackages.targets.${selected.target_device_type}`, {
                defaultValue: selected.target_device_type,
              })}
              attributes={[
                {
                  // 계열에서 상속된다 — 릴리즈가 따로 들지 않는다 (TASK-160 §D3).
                  label: t('swPackages.columns.target'),
                  value: t(`swPackages.targets.${selected.target_device_type}`, {
                    defaultValue: selected.target_device_type,
                  }),
                },
                { label: t('swPackages.columns.version'), value: selected.version },
                {
                  label: t('swPackages.columns.os'),
                  value: parseOsList(selected.os_list)
                    .map((os) => t(`swPackages.os.${os}`, { defaultValue: os }))
                    .join(' · '),
                },
                {
                  label: t('swPackages.columns.size'),
                  value:
                    selected.total_size_bytes === 0
                      ? '—'
                      : formatFileSize(selected.total_size_bytes),
                },
                {
                  label: t('swPackages.columns.createdAt'),
                  value: new Date(selected.created_at).toLocaleDateString(i18n.language),
                },
                // 시안에 있으나 계약에 없는 자리 (#113, 이월 A8).
                { label: t('swPackages.detail.description'), value: null, pending: true },
                { label: t('swPackages.detail.compatibility'), value: null, pending: true },
                { label: t('swPackages.detail.endpoint'), value: null, pending: true },
                { label: t('swPackages.detail.certification'), value: null, pending: true },
              ]}
            >
              <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1.25 }}>
                <Typography variant="subtitle2">{t('swPackages.detail.artifactsTitle')}</Typography>
                <Chip size="small" variant="outlined" label={t('swPackages.detail.immutable')} />
              </Stack>
              {artifacts === null ? (
                <Typography variant="body2" color="text.secondary">
                  {t('swPackages.detail.familyLoading')}
                </Typography>
              ) : (
                <Stack spacing={0.75}>
                  {artifacts.map((artifact) => (
                    <Stack
                      key={artifact.id}
                      direction="row"
                      spacing={1.5}
                      sx={{
                        alignItems: 'center',
                        px: 1.5,
                        py: 1,
                        border: '1px solid',
                        borderColor: 'divider',
                        borderRadius: 1.25,
                      }}
                    >
                      <Typography sx={{ fontSize: 12.5, fontWeight: 700, width: 72 }}>
                        {t(`swPackages.os.${artifact.os}`, { defaultValue: artifact.os })}
                      </Typography>
                      <Typography sx={{ fontSize: 11.5, color: 'text.secondary', width: 72 }}>
                        {artifact.file_size_bytes == null
                          ? '—'
                          : formatFileSize(artifact.file_size_bytes)}
                      </Typography>
                      <Typography
                        noWrap
                        sx={{ fontSize: 11, fontFamily: 'monospace', color: 'text.disabled' }}
                      >
                        {artifact.package_hash.slice(0, 16)}…
                      </Typography>
                    </Stack>
                  ))}
                </Stack>
              )}

              <Stack direction="row" alignItems="center" spacing={1} sx={{ mt: 2.5, mb: 1.25 }}>
                <Typography variant="subtitle2">{t('swPackages.detail.familyTitle')}</Typography>
              </Stack>
              {family === null ? (
                <Typography variant="body2" color="text.secondary">
                  {t('swPackages.detail.familyLoading')}
                </Typography>
              ) : (
                <Stack direction="row" spacing={1.25} sx={{ flexWrap: 'wrap', gap: 1.25 }}>
                  {family.map((release) => (
                    <Stack
                      key={release.id}
                      spacing={0.4}
                      sx={{
                        width: 150,
                        px: 1.5,
                        py: 1.25,
                        border: '1px solid',
                        borderColor: release.id === selected.id ? 'primary.main' : 'divider',
                        borderRadius: 1.25,
                      }}
                    >
                      <Typography sx={{ fontSize: 13, fontWeight: 700 }}>
                        {release.version}
                      </Typography>
                      <Typography sx={{ fontSize: 11, color: 'text.secondary' }}>
                        {new Date(release.created_at).toLocaleDateString(i18n.language)}
                      </Typography>
                      <Typography noWrap sx={{ fontSize: 10.5, color: 'text.disabled' }}>
                        {parseOsList(release.os_list)
                          .map((os) => t(`swPackages.os.${os}`, { defaultValue: os }))
                          .join(' · ')}
                      </Typography>
                    </Stack>
                  ))}
                </Stack>
              )}
              {/* 설치본(3층) 화면은 TASK-160 슬라이스 2 소관이다 — 계약은 0029/0031
                  에 이미 서 있고, 여기서는 아직 읽지 않는다. */}
              <Typography variant="caption" color="text.disabled" sx={{ display: 'block', mt: 2.5 }}>
                {t('swPackages.detail.deploymentsDeferred')}
              </Typography>
            </MasterDetailShell>
          ) : null
        }
      />

      <SwPackageUploadDialog
        key={uploadKey}
        open={uploadOpen}
        onClose={() => setUploadOpen(false)}
        onUploaded={crud.refresh}
      />

      <ConfirmDeleteDialog
        open={deleting !== null}
        targetName={deleting ? `${deleting.package_name} ${deleting.version}` : ''}
        onConfirm={() => {
          if (!deleting) return;
          setRemoving(true);
          crud
            .remove(deleting.id)
            .then(() => setDeleting(null))
            .catch(() => {
              /* 실패 토스트는 useCrudResource 가 처리 — 다이얼로그 유지 */
            })
            .finally(() => setRemoving(false));
        }}
        onClose={() => setDeleting(null)}
        deleting={removing}
      />
    </Box>
  );
}
