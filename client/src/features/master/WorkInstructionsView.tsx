import { useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, Paper, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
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

type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type UpsertPack = components['schemas']['UpsertPack'];
type PackDetail = components['schemas']['PackDetail'];

interface CreateFormValues {
  name: string;
}

/**
 * 작업지시서 기준정보 뷰 — 마스터(팩 목록) + 디테일(승인 헤더 + 리치 스텝)
 * (TASK-137, ui_spec §3.1.1 / 시안 `WorkInstructionMasterDetail`).
 *
 * 작업지시서 = 로봇이 읽고 해석하는 해석형 리치 가이드(§F). 목록에서 팩을
 * 고르면 하단에 상세가 열리고, Draft 는 그 자리에서 스텝을 편집·저장한다.
 * 생성/상세/승인 액션은 `PackDetail`(중첩) 형태라 `apiClient` 로 직접 다루고,
 * 목록만 공통 CRUD 프레임(`useCrudResource`)에 얹는다.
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
    () => z.object({ name: z.string().trim().min(1, t('workInstructions.validation.required')) }),
    [t],
  );
  const form = useForm<CreateFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: { name: '' },
  });

  const openCreate = () => {
    form.reset({ name: '' });
    setCreateOpen(true);
  };

  const onCreate = form.handleSubmit(async (values) => {
    setSaving(true);
    try {
      const created = await apiClient.post<PackDetail>('/work-instructions', {
        name: values.name.trim(),
        steps: [],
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

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('workInstructions.columns.name'), flex: 1, minWidth: 200 },
      {
        field: 'approval_state',
        headerName: t('workInstructions.columns.status'),
        width: 130,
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
        field: 'pack_hash',
        headerName: t('workInstructions.columns.hash'),
        width: 130,
        sortable: false,
        renderCell: (params) => (
          <Typography variant="caption" sx={{ fontFamily: 'monospace' }}>
            {String(params.value).slice(0, 8)}
          </Typography>
        ),
      },
      {
        field: 'updated_at',
        headerName: t('workInstructions.columns.updatedAt'),
        width: 170,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('workInstructions.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onRowClick={(id) => toggle(id)}
        selectedRowId={selectedId}
        toolbarSlot={
          <TextField
            size="small"
            placeholder={t('workInstructions.filterPlaceholder')}
            onChange={(e) => onNameFilterChange(e.target.value.trim())}
          />
        }
        onAdd={canWrite ? openCreate : undefined}
      />

      {selected && (
        <Paper variant="outlined" sx={{ mt: 2, p: 2 }}>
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
        </Paper>
      )}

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
      </CrudFormDialog>
    </Box>
  );
}
