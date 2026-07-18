import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Alert, Box, TextField } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import MissionSkeletonEditor, { type PackOption } from './MissionSkeletonEditor';
import {
  type EditStep,
  isSkeletonValid,
  parseSkeleton,
  serializeSkeleton,
} from './jobTemplateMeta';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { usePermission } from '../auth/usePermission';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';

type JobTemplate = components['schemas']['JobTemplate'];
type UpsertJobTemplate = components['schemas']['UpsertJobTemplate'];
type WorkInstructionPack = components['schemas']['WorkInstructionPack'];

interface TemplateFormValues {
  name: string;
  description: string;
}

const EMPTY_FORM: TemplateFormValues = { name: '', description: '' };

/** Approved 작업지시서 목록 — PackRef 스텝 셀렉트 옵션. */
function useApprovedPacks(): PackOption[] {
  const [packs, setPacks] = useState<PackOption[]>([]);
  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<WorkInstructionPack>>(
        `/work-instruction-packs${buildPageQuery({
          page: 0,
          pageSize: 100,
          sort: 'created_at:desc',
          filters: {},
        })}`,
      )
      .then((paged) => {
        if (cancelled) return;
        setPacks(
          paged.items
            .filter((p) => p.approval_state === 'Approved')
            .map((p) => ({ id: p.id, name: p.name })),
        );
      })
      .catch(() => {
        if (!cancelled) setPacks([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  return packs;
}

/**
 * 작업양식(JobTemplate) 기준정보 뷰 — Pattern A 단일 마스터 + 미션 골격 편집
 * (ui_spec §3.1.1, domain_model §JobTemplate, ADR-021 / TASK-137 후속 잔여).
 *
 * 작업양식 = 저장된 재사용 미션 골격(L3). 인스턴스 tier 없음 — 관제에서
 * 파라미터를 채워 미션을 생성하는 핸드오프다. 골격은 순차 스텝(Primitive 표준
 * action / PackRef=Approved 작업지시서 참조)으로, 폼 다이얼로그 안에서
 * `MissionSkeletonEditor` 로 편집한다.
 *
 * **스코프 = tracer(Master 결정).** 순차 스텝 리스트만. 시각적 DAG(분기·동기·
 * 보상)와 완전 불변 버전 계보는 TASK-146 이월.
 */
export default function JobTemplatesView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<JobTemplate, UpsertJobTemplate>('job-templates');
  const grid = useCrudGridModels(crud);
  const approvedPacks = useApprovedPacks();

  // 미션 골격은 rhf 밖 로컬 상태로 관리한다(#095 WorkInstruction 스텝과 동형) —
  // 배열/재정렬은 rhf 필드보다 로컬 상태가 단순하다.
  const [steps, setSteps] = useState<EditStep[]>([]);
  const [stepsTouched, setStepsTouched] = useState(false);

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('jobTemplates.validation.required')),
        description: z.string(),
      }),
    [t],
  );

  const form = useForm<TemplateFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const resetForm = useCallback(
    (data: JobTemplate | null) => {
      form.reset({ name: data?.name ?? '', description: data?.description ?? '' });
      setSteps(parseSkeleton(data?.mission_skeleton));
      setStepsTouched(false);
    },
    [form],
  );
  const edit = useCrudEditDialog<JobTemplate, UpsertJobTemplate>(crud, resetForm);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('jobTemplates.columns.name'), flex: 1, minWidth: 180 },
      {
        field: 'mission_skeleton',
        headerName: t('jobTemplates.columns.steps'),
        width: 100,
        sortable: false,
        valueGetter: (value: unknown) => (Array.isArray(value) ? value.length : 0),
      },
      { field: 'version', headerName: t('jobTemplates.columns.version'), width: 90 },
      {
        field: 'created_at',
        headerName: t('jobTemplates.columns.createdAt'),
        width: 170,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  const stepsValid = isSkeletonValid(steps);

  const onSubmit = form.handleSubmit(async (values) => {
    setStepsTouched(true);
    if (!stepsValid) return;
    const body: UpsertJobTemplate = {
      name: values.name,
      description: values.description.trim() || null,
      mission_skeleton: serializeSkeleton(steps),
    };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('jobTemplates.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        toolbarSlot={
          <TextField
            size="small"
            placeholder={t('jobTemplates.filterPlaceholder')}
            onChange={(e) => onNameFilterChange(e.target.value.trim())}
          />
        }
        onAdd={canWrite ? edit.openCreate : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
      />

      <CrudFormDialog
        open={edit.dialog !== 'closed'}
        title={
          edit.dialog === 'edit'
            ? t('jobTemplates.form.editTitle')
            : t('jobTemplates.form.createTitle')
        }
        onSubmit={(e) => void onSubmit(e)}
        onClose={edit.closeDialog}
        saving={edit.saving}
        conflict={edit.conflict}
        onReload={() => void edit.reloadConflicted()}
        footerCaption={
          edit.dialog === 'edit' && edit.editing
            ? t('jobTemplates.form.lastEdited', {
                when: new Date(edit.editing.updatedAt).toLocaleString(i18n.language),
              })
            : undefined
        }
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('jobTemplates.form.name')}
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
            <TextField {...field} label={t('jobTemplates.form.description')} multiline minRows={2} />
          )}
        />

        <Box sx={{ mt: 1 }}>
          <MissionSkeletonEditor
            steps={steps}
            onChange={(next) => {
              setSteps(next);
              setStepsTouched(true);
            }}
            approvedPacks={approvedPacks}
          />
          {stepsTouched && !stepsValid && (
            <Alert severity="error" sx={{ mt: 1 }}>
              {t('jobTemplates.steps.invalid')}
            </Alert>
          )}
        </Box>
      </CrudFormDialog>

      <ConfirmDeleteDialog
        open={edit.deleting !== null}
        targetName={edit.deleting?.row.name ?? ''}
        onConfirm={() => void edit.confirmDelete()}
        onClose={edit.closeDelete}
        deleting={edit.removing}
      />
    </Box>
  );
}
