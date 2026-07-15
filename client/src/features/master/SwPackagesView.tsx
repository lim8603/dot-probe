import { useMemo, useState } from 'react';
import { Box, Chip, TextField, MenuItem, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';
import SwPackageUploadDialog from './SwPackageUploadDialog';
import { SW_TARGET_DEVICE_TYPES, formatFileSize } from './swPackageMeta';

type SwPackage = components['schemas']['SwPackage'];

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

  const [uploadOpen, setUploadOpen] = useState(false);
  // 열 때마다 key 를 갈아 다이얼로그를 리마운트한다 — 이전 입력/결과 초기화.
  const [uploadKey, setUploadKey] = useState(0);
  const [deleting, setDeleting] = useState<SwPackage | null>(null);
  const [removing, setRemoving] = useState(false);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('swPackages.columns.name'), flex: 1, minWidth: 160 },
      { field: 'version', headerName: t('swPackages.columns.version'), width: 110 },
      {
        field: 'target_device_type',
        headerName: t('swPackages.columns.target'),
        width: 160,
        valueFormatter: (value: string) =>
          t(`swPackages.targets.${value}`, { defaultValue: value }),
      },
      {
        field: 'package_hash',
        headerName: t('swPackages.columns.hash'),
        width: 170,
        sortable: false,
        renderCell: (params) => (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75, height: '100%' }}>
            <Typography variant="body2" sx={{ fontFamily: 'monospace' }}>
              {String(params.value).slice(0, 8)}
            </Typography>
            <Chip size="small" color="success" variant="outlined" label={t('swPackages.verified')} />
          </Box>
        ),
      },
      {
        field: 'file_size_bytes',
        headerName: t('swPackages.columns.size'),
        width: 110,
        sortable: false,
        valueFormatter: (value: number | null) => (value == null ? '—' : formatFileSize(value)),
      },
      {
        field: 'created_at',
        headerName: t('swPackages.columns.createdAt'),
        width: 180,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('swPackages.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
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
              sx={{ minWidth: 160 }}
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
