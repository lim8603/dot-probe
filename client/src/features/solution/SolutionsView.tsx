import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, MenuItem, Stack, TextField, Typography } from '@mui/material';
import PushPinOutlinedIcon from '@mui/icons-material/PushPinOutlined';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import { useNavigate } from 'react-router-dom';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { usePermission } from '../auth/usePermission';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from '../master/OrganizationField';
import { useOrganizations } from '../master/useOrganizations';
import { useOrganizationFilter } from '../master/useOrganizationFilter';
import { formatWorldPackOption, isRunning, lifecycleChip, shortHash } from './solutionMeta';
import { useWorldPacks } from './useWorldPacks';

type Solution = components['schemas']['Solution'];
type CreateSolution = components['schemas']['CreateSolution'];
type BackgroundMap = components['schemas']['Map'];

interface FormValues {
  name: string;
  map_id: string;
  world_pack_hash: string;
  organization_id: string;
}

const EMPTY_FORM: FormValues = { name: '', map_id: '', world_pack_hash: '', organization_id: '' };

/**
 * 솔루션 목록 (TASK-058E, ui_spec §3.1.2 목록 행).
 *
 * 상태 Chip(승격 축) + 배경 핀(배경명@해시) 컬럼. 행 클릭 = 상세(J5 탭 레이아웃)
 * 이동 — 편집·승격·복사는 전부 상세 소관이라 목록 액션은 생성/삭제만 둔다.
 * 라이브(단일 라이브 불변식)와 실행 중 행은 삭제가 비활성화된다(서버 409 대응).
 */
export default function SolutionsView() {
  const { t, i18n } = useTranslation('solution');
  const navigate = useNavigate();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Solution, CreateSolution>('solutions');
  const grid = useCrudGridModels(crud);

  // 배경 핀 표기용 배경(레이아웃) 이름 사전 — 목록 화면에서 1회 로드.
  const [maps, setMaps] = useState<BackgroundMap[]>([]);
  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<BackgroundMap>>(`/maps${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setMaps(paged.items);
      })
      .catch(() => {
        /* 이름 사전 실패 시 해시만 표기 — 목록 자체는 영향 없음 */
      });
    return () => {
      cancelled = true;
    };
  }, []);
  const mapName = useCallback(
    (id: string) => maps.find((l) => l.id === id)?.name ?? '',
    [maps],
  );

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('solutions.validation.required')),
        map_id: z.string().min(1, t('solutions.validation.required')),
        world_pack_hash: z.string().min(1, t('solutions.validation.required')),
        organization_id: z.string(),
      }),
    [t],
  );
  const form = useForm<FormValues>({ resolver: zodResolver(formSchema), defaultValues: EMPTY_FORM });

  // 생성 폼에서 선택한 배경의 월드팩(버전) 목록이 따라온다 — 배경 미선택이면 빈 목록.
  const mapIdValue = form.watch('map_id');
  const { packs, loading: packsLoading } = useWorldPacks(mapIdValue);

  const resetForm = useCallback(
    (data: Solution | null) => {
      form.reset(
        data
          ? {
              name: data.name,
              map_id: data.map_id,
              world_pack_hash: data.world_pack_hash,
              organization_id: data.organization_id ?? '',
            }
          : EMPTY_FORM,
      );
    },
    [form],
  );
  // 편집(openEdit)은 의도적으로 미배선 — 정의 수정은 상세(J5)의 lifecycle 게이트가
  // 담당하고, 이 폼의 CreateSolution 바디는 서버 UpdateSolution 계약과 다르다.
  const edit = useCrudEditDialog<Solution, CreateSolution>(crud, resetForm);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('solutions.columns.name'), flex: 1, minWidth: 160 },
      {
        field: 'lifecycle',
        headerName: t('solutions.columns.lifecycle'),
        width: 110,
        renderCell: (params) => {
          const value = String(params.value);
          const chip = lifecycleChip(value);
          return (
            <Chip
              label={t(`solutions.lifecycle.${value}`, { defaultValue: value })}
              size="small"
              color={chip.color}
              variant={chip.variant}
            />
          );
        },
      },
      { field: 'state', headerName: t('solutions.columns.state'), width: 150 },
      {
        field: 'map_id',
        headerName: t('solutions.columns.background'),
        flex: 1,
        minWidth: 200,
        sortable: false,
        renderCell: (params) => {
          const row = params.row as Solution;
          const name = mapName(row.map_id);
          return (
            <Stack direction="row" spacing={0.5} alignItems="center" sx={{ overflow: 'hidden' }}>
              <PushPinOutlinedIcon sx={{ fontSize: 14, color: 'text.secondary' }} />
              <Typography variant="body2" noWrap>
                {name ? `${name} ` : ''}
                <Box component="span" sx={{ fontFamily: 'monospace', color: 'text.secondary' }}>
                  @{shortHash(row.world_pack_hash)}
                </Box>
              </Typography>
            </Stack>
          );
        },
      },
      {
        field: 'created_at',
        headerName: t('solutions.columns.createdAt'),
        width: 170,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language, mapName],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    await edit.submit({
      name: values.name,
      map_id: values.map_id,
      world_pack_hash: values.world_pack_hash,
      organization_id: values.organization_id || null,
    });
  });

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('solutions.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onRowClick={(id) => void navigate(`/solutions/${String(id)}`)}
        toolbarSlot={
          <>
            <TextField
              size="small"
              placeholder={t('solutions.filterPlaceholder')}
              onChange={(e) => onNameFilterChange(e.target.value.trim())}
            />
            <OrganizationFilter
              organizations={orgs.organizations}
              value={orgFilter.value}
              onChange={orgFilter.onChange}
            />
          </>
        }
        onAdd={canWrite ? edit.openCreate : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
        deletableRow={(row) => row.lifecycle !== 'live' && !isRunning(String(row.state))}
      />

      <CrudFormDialog
        open={edit.dialog !== 'closed'}
        title={t('solutions.form.createTitle')}
        onSubmit={(e) => void onSubmit(e)}
        onClose={edit.closeDialog}
        saving={edit.saving}
        conflict={edit.conflict}
        onReload={() => void edit.reloadConflicted()}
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
          render={({ field }) => (
            <OrganizationSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(value) => field.onChange(value ?? '')}
            />
          )}
        />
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
              helperText={fieldState.error?.message ?? t('solutions.form.backgroundHelp')}
              onChange={(e) => {
                field.onChange(e);
                form.setValue('world_pack_hash', '');
              }}
            >
              {maps.length === 0 && (
                <MenuItem value="" disabled>
                  {t('solutions.form.noBackgrounds')}
                </MenuItem>
              )}
              {maps.map((l) => (
                <MenuItem key={l.id} value={l.id}>
                  {l.name}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="world_pack_hash"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              select
              label={t('solutions.form.worldPack')}
              required
              disabled={!mapIdValue || packsLoading}
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('solutions.form.worldPackHelp')}
            >
              {packs.length === 0 && (
                <MenuItem value="" disabled>
                  {packsLoading
                    ? t('solutions.form.worldPackLoading')
                    : t('solutions.form.noWorldPacks')}
                </MenuItem>
              )}
              {packs.map((p) => (
                <MenuItem key={p.world_pack_hash} value={p.world_pack_hash}>
                  {formatWorldPackOption(p.created_at, p.world_pack_hash, i18n.language)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
      </CrudFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
