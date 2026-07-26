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
import { SW_TARGET_DEVICE_TYPES, formatFileSize } from './swPackageMeta';

type SwPackage = components['schemas']['SwPackage'];

/**
 * 같은 이름의 패키지 버전 계열 (시안 `SwPackageMasterDetail` 우측 "버전 계열").
 *
 * 계약에는 "패키지 계열"이라는 엔티티가 없다 — `sw_packages` 의 한 행이
 * (이름, 버전) 하나다. 계열은 **이름으로 묶어 파생**한다. 목록에서 클라가
 * 모으지 않고 따로 조회하는 이유는 서버 페이지네이션 때문이다: 같은 이름의
 * 다른 버전이 다음 페이지에 있으면 화면에는 계열이 하나뿐인 것처럼 보인다.
 *
 * `name` 은 서버에서 LIKE 필터라 `nav` 가 `nav-core` 까지 잡는다 — 받아온 뒤
 * **정확 일치로 다시 거른다**. 안 그러면 남의 버전이 계열에 섞인다.
 */
function useVersionFamily(name: string | null) {
  const [fetched, setFetched] = useState<{ name: string; rows: SwPackage[] } | null>(null);
  const [prevName, setPrevName] = useState(name);

  if (name !== prevName) {
    setPrevName(name);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    if (!name) return undefined;
    let cancelled = false;
    void apiClient
      .get<Paged<SwPackage>>(
        `/sw-packages${buildPageQuery({
          page: 0,
          pageSize: 50,
          sort: 'created_at:desc',
          filters: { name },
        })}`,
      )
      .then((paged) => {
        if (!cancelled) {
          setFetched({ name, rows: paged.items.filter((p) => p.name === name) });
        }
      })
      .catch(() => {
        if (!cancelled) setFetched({ name, rows: [] });
      });
    return () => {
      cancelled = true;
    };
  }, [name]);

  return fetched?.name === name ? fetched.rows : null;
}

/**
 * SW 패키지 기준정보 뷰 (TASK-058C, ui_spec §3.1.1).
 *
 * 목록 + 업로드(시안 J4 `SwPackageUploadDialog`) + 삭제. 서버에 update
 * 라우트가 없으므로(재업로드 = 새 등록) 편집은 제공하지 않고, 삭제도
 * ETag 없이 무조건이다. 저장된 패키지는 전부 서명 검증을 통과한 것
 * (BR-SOL-04 — 실패분은 등록 자체가 거부됨)이라 목록의 검증 칩은 상수다.
 * 버전 계보 패널(J2)·배포 인스턴스 2-tier 는 후속(058E·MS-008).
 */
export default function SwPackagesView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<SwPackage>('sw-packages');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  const family = useVersionFamily(selected?.name ?? null);

  const [uploadOpen, setUploadOpen] = useState(false);
  // 열 때마다 key 를 갈아 다이얼로그를 리마운트한다 — 이전 입력/결과 초기화.
  const [uploadKey, setUploadKey] = useState(0);
  const [deleting, setDeleting] = useState<SwPackage | null>(null);
  const [removing, setRemoving] = useState(false);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // 좌 452 px — 이름(+대상 장치) · 버전. 해시·크기·등록일은 상세 속성으로 옮겼다.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('swPackages.columns.name'),
        flex: 1,
        minWidth: 180,
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: 13.5, fontWeight: 600, lineHeight: 1.3 }}>
              {String(params.row.name)}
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
            rows={crud.items as unknown as Array<Record<string, unknown>>}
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
              title={selected.name}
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
                  label: t('swPackages.columns.target'),
                  value: t(`swPackages.targets.${selected.target_device_type}`, {
                    defaultValue: selected.target_device_type,
                  }),
                },
                { label: t('swPackages.columns.version'), value: selected.version },
                {
                  label: t('swPackages.columns.size'),
                  value:
                    selected.file_size_bytes == null
                      ? '—'
                      : formatFileSize(selected.file_size_bytes),
                },
                {
                  label: t('swPackages.columns.createdAt'),
                  value: new Date(selected.created_at).toLocaleDateString(i18n.language),
                },
                {
                  label: t('swPackages.columns.hash'),
                  // 속성 값은 셸이 이미 <Typography>(=<p>) 안에 넣는다 —
                  // 여기서 또 Typography 를 주면 <p> 안에 <p> 가 되어 브라우저가
                  // 태그를 쪼갠다. 스타일만 필요하면 span 으로 얹는다.
                  value: (
                    <Box component="span" sx={{ fontFamily: 'monospace', fontSize: 12.5 }}>
                      {selected.package_hash.slice(0, 16)}…
                    </Box>
                  ),
                },
                // 시안에 있으나 계약에 없는 자리 (#113, 이월 A8).
                { label: t('swPackages.detail.description'), value: null, pending: true },
                { label: t('swPackages.detail.compatibility'), value: null, pending: true },
                { label: t('swPackages.detail.endpoint'), value: null, pending: true },
                { label: t('swPackages.detail.certification'), value: null, pending: true },
              ]}
            >
              <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1.25 }}>
                <Typography variant="subtitle2">{t('swPackages.detail.familyTitle')}</Typography>
                <Chip size="small" variant="outlined" label={t('swPackages.detail.immutable')} />
              </Stack>
              {family === null ? (
                <Typography variant="body2" color="text.secondary">
                  {t('swPackages.detail.familyLoading')}
                </Typography>
              ) : (
                <Stack direction="row" spacing={1.25} sx={{ flexWrap: 'wrap', gap: 1.25 }}>
                  {family.map((pkg) => (
                    <Stack
                      key={pkg.id}
                      spacing={0.4}
                      sx={{
                        width: 150,
                        px: 1.5,
                        py: 1.25,
                        border: '1px solid',
                        borderColor: pkg.id === selected.id ? 'primary.main' : 'divider',
                        borderRadius: 1.25,
                      }}
                    >
                      <Typography sx={{ fontSize: 13, fontWeight: 700 }}>{pkg.version}</Typography>
                      <Typography sx={{ fontSize: 11, color: 'text.secondary' }}>
                        {new Date(pkg.created_at).toLocaleDateString(i18n.language)}
                      </Typography>
                      <Typography
                        noWrap
                        sx={{ fontSize: 10.5, fontFamily: 'monospace', color: 'text.disabled' }}
                      >
                        {pkg.package_hash.slice(0, 8)}…
                      </Typography>
                    </Stack>
                  ))}
                </Stack>
              )}
              {/* 배포 인스턴스(서버·로봇별 설치 현황)는 ui_spec §3.1.1 이 MS-008
                  Agent 연계 시점으로 명시 이월했다 — 계약에 배포 레코드가 없다. */}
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
        targetName={deleting ? `${deleting.name} ${deleting.version}` : ''}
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
