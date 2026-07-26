import { useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import WorkInstructionDetailPanel from './WorkInstructionDetailPanel';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { apiClient } from '../../api/client';
import { statusChipColor } from './workInstructionMeta';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';

type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type UpsertPack = components['schemas']['UpsertPack'];
type PackDetail = components['schemas']['PackDetail'];

interface CreateFormValues {
  name: string;
  organization_id: string;
}

/**
 * 작업지시서 기준정보 뷰 — 마스터(팩 목록) + 디테일(승인 헤더 + 리치 스텝)
 * (TASK-137, ui_spec §3.1.1 / 시안 `WorkInstructionMasterDetail`).
 *
 * 작업지시서 = 로봇이 읽고 해석하는 해석형 리치 가이드(§F). 목록에서 팩을
 * 고르면 **오른쪽**에 상세가 열리고, Draft 는 그 자리에서 스텝을 편집·저장한다.
 * 생성/상세/승인 액션은 `PackDetail`(중첩) 형태라 `apiClient` 로 직접 다루고,
 * 목록만 공통 CRUD 프레임(`useCrudResource`)에 얹는다.
 *
 * #111 시안 정합: 상세를 목록 아래가 아니라 옆에 둔다(`MasterDetailLayout`).
 * 이 뷰는 상세 패널이 **자체 헤더**(`ApprovalWorkflowHeader` = 이름·상태·해시·
 * 승인 액션)를 이미 갖고 있어 `MasterDetailShell` 로 감싸지 않는다 — 감싸면
 * 제목이 두 번 나온다. 시안도 이 화면만 속성 격자 없이 헤더 → 스크롤 본문이다.
 *
 * 필수 역량·승인 이력 UI, 첨부 블롭, 버전 계보 패널은 이월(§F B/C, 스코프 A).
 */
export default function WorkInstructionsView() {
  const { t, i18n } = useTranslation('solution');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  // 수정일 내림차순 기본 정렬 — 방금 만든/편집한 팩이 첫 페이지 최상단에 와
  // 생성·clone 직후 자동 선택(디테일 열림)이 페이지 경계에 걸리지 않는다.
  const crud = useCrudResource<WorkInstructionPack, UpsertPack>('work-instructions', {
    sort: 'updated_at:desc',
  });
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  const [createOpen, setCreateOpen] = useState(false);
  const [saving, setSaving] = useState(false);

  const select = (id: string) => {
    if (selectedId !== id) toggle(id);
  };

  // 생성/clone 직후 새 Draft 를 열기 — 사용자가 목록을 다른 컬럼으로 재정렬한
  // 상태라도 최신순으로 스냅해(setSort 는 page 0 리셋 포함) 새 팩이 첫 페이지
  // 최상단에 오게 한 뒤 선택한다. 그렇지 않으면 새 팩이 현재 페이지 밖이라
  // 디테일이 조용히 안 열릴 수 있다.
  const revealNewest = (id: string) => {
    crud.setSort('updated_at:desc');
    select(id);
  };

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('workInstructions.validation.required')),
        organization_id: z.string(),
      }),
    [t],
  );
  const form = useForm<CreateFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: { name: '', organization_id: '' },
  });
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);

  const openCreate = () => {
    form.reset({ name: '', organization_id: '' });
    setCreateOpen(true);
  };

  const onCreate = form.handleSubmit(async (values) => {
    setSaving(true);
    try {
      const created = await apiClient.post<PackDetail>('/work-instructions', {
        name: values.name.trim(),
        steps: [],
        organization_id: values.organization_id || null,
      });
      setCreateOpen(false);
      revealNewest(created.pack.id);
    } catch (e) {
      dispatch(notificationEnqueued(e instanceof Error ? e.message : String(e), 'error'));
    } finally {
      setSaving(false);
    }
  });

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // 좌측 452 px 에 맞춰 **고르기 위한 정보**만 남긴다(시안 좌측). 해시는 독립
  // 컬럼이 아니라 이름 아래 서브라인으로 — 팩을 고를 때 읽는 것은 이름이고,
  // 해시는 "같은 이름의 어느 버전인가"를 가르는 보조값이다.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('workInstructions.columns.name'),
        flex: 1,
        minWidth: 180,
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: 13.5, fontWeight: 600, lineHeight: 1.3 }}>
              {String(params.row.name)}
            </Typography>
            {/* 서브라인은 셀 접근성 이름에서 제외 — 이름으로 행을 찾는 코드가
                "명칭 + 해시" 덩어리에 걸리지 않게 한다. */}
            <Typography
              aria-hidden
              noWrap
              sx={{ fontSize: 11.5, fontFamily: 'monospace', color: 'text.disabled' }}
            >
              {String(params.row.pack_hash).slice(0, 8)}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'approval_state',
        headerName: t('workInstructions.columns.status'),
        width: 110,
        renderCell: (params) => (
          <Chip
            size="small"
            color={statusChipColor(String(params.value))}
            variant={params.value === 'Superseded' ? 'outlined' : 'filled'}
            label={t(`workInstructions.status.${String(params.value)}`, String(params.value))}
          />
        ),
      },
      {
        field: 'updated_at',
        headerName: t('workInstructions.columns.updatedAt'),
        width: 120,
        valueFormatter: (value: string) => new Date(value).toLocaleDateString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('workInstructions.detail.placeholderTitle'),
          description: t('workInstructions.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('workInstructions.title')}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items as unknown as Array<Record<string, unknown>>}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={(id) => toggle(id)}
            selectedRowId={selectedId}
            toolbarSlot={
              <>
                <TextField
                  size="small"
                  placeholder={t('workInstructions.filterPlaceholder')}
                  onChange={(e) => onNameFilterChange(e.target.value.trim())}
                />
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canWrite ? openCreate : undefined}
          />
        }
        detail={
          selected ? (
            <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', p: 2.5 }}>
              <WorkInstructionDetailPanel
                key={selected.id}
                pack={selected}
                canWrite={canWrite}
                onChanged={() => crud.refresh()}
                onCloned={(newId) => revealNewest(newId)}
                onDeleted={() => {
                  if (selectedId) toggle(selectedId);
                  crud.refresh();
                }}
              />
            </Box>
          ) : null
        }
      />

      <CrudFormDialog
        open={createOpen}
        title={t('workInstructions.create.title')}
        onSubmit={(e) => void onCreate(e)}
        onClose={() => setCreateOpen(false)}
        saving={saving}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('workInstructions.create.name')}
              helperText={fieldState.error?.message ?? t('workInstructions.create.nameHelper')}
              error={!!fieldState.error}
              required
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
      </CrudFormDialog>
    </Box>
  );
}
