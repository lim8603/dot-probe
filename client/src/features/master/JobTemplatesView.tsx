import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Alert, Box, Chip, Stack, TextField, Typography } from '@mui/material';
import { ArrowDownward as ArrowDownIcon } from '../../components/icons';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import JobTemplateAddDialog from './JobTemplateAddDialog';
import MissionSkeletonEditor, { type PackOption } from './MissionSkeletonEditor';
import {
  type SkeletonStep,
  isSkeletonValid,
  parseSkeleton,
  serializeSkeleton,
} from './jobTemplateMeta';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';

type JobTemplate = components['schemas']['JobTemplate'];
type UpsertJobTemplate = components['schemas']['UpsertJobTemplate'];
type WorkInstructionPack = components['schemas']['WorkInstructionPack'];

interface TemplateFormValues {
  name: string;
  description: string;
  organization_id: string;
}

const EMPTY_FORM: TemplateFormValues = { name: '', description: '', organization_id: '' };

/** Approved 작업지시서 목록 — PackRef 스텝 셀렉트 옵션. */
function useApprovedPacks(): PackOption[] {
  const [packs, setPacks] = useState<PackOption[]>([]);
  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<WorkInstructionPack>>(
        `/work-instructions${buildPageQuery({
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
 * 임무 골격 읽기 뷰 — 시안 `JobTemplateMasterDetail` 중단의 스텝 체인.
 *
 * 서버가 주는 `mission_skeleton` 그대로다(파생, 계약 변경 0). 시안이 그린
 * **분기·동기 있는 DAG** 와 파라미터 슬롯/임무 프리뷰는 여기 없다 — 지금 계약의
 * 골격은 정의상 순차 배열이고, 분기 표현은 TASK-146(이월 B5)이 모델을 넓힌
 * 뒤에야 그릴 것이 생긴다. 없는 분기를 그려 두면 화면이 계약보다 앞서 보인다.
 */
function MissionSkeletonChain({
  steps,
  packNameById,
}: {
  steps: SkeletonStep[];
  packNameById: Map<string, string>;
}) {
  const { t } = useTranslation('solution');
  if (steps.length === 0) {
    return (
      <Typography variant="body2" color="text.disabled">
        {t('jobTemplates.detail.noSteps')}
      </Typography>
    );
  }
  return (
    <Stack alignItems="flex-start">
      {steps.map((step, index) => (
        <Box key={step.key} sx={{ width: '100%', maxWidth: 420 }}>
          <Stack
            spacing={0.75}
            sx={{ px: 1.75, py: 1.25, border: '1px solid', borderColor: 'divider', borderRadius: 1.25 }}
          >
            <Stack direction="row" alignItems="center" spacing={1}>
              <Chip
                size="small"
                label={index + 1}
                sx={{ height: 20, minWidth: 20, fontWeight: 700 }}
              />
              <Typography
                sx={{
                  fontSize: 10.5,
                  fontWeight: 700,
                  letterSpacing: '.03em',
                  textTransform: 'uppercase',
                  color: step.kind === 'PackRef' ? 'secondary.main' : 'text.secondary',
                }}
              >
                {step.kind === 'PackRef'
                  ? t('jobTemplates.detail.kindPackRef')
                  : t('jobTemplates.detail.kindPrimitive')}
              </Typography>
            </Stack>
            <Typography sx={{ fontSize: 13, fontWeight: 600 }}>
              {step.kind === 'PackRef'
                ? // 참조가 끊긴(삭제·미승인) 팩은 id 를 그대로 보여준다 —
                  // 빈칸이면 "스텝이 비었다"로 읽히지만 실제로는 참조 문제다.
                  (packNameById.get(step.pack_id) ??
                    t('jobTemplates.detail.unknownPack', { id: step.pack_id.slice(0, 8) }))
                : step.action || '—'}
            </Typography>
            {step.target && (
              // 노드 = 리터럴 id 또는 `{자리}`. 자리는 오더가 채운다(작업 탭).
              <Typography sx={{ fontSize: 11.5, color: 'text.secondary', fontFamily: 'monospace' }}>
                @ {step.target}
              </Typography>
            )}
          </Stack>
          {index < steps.length - 1 && (
            <ArrowDownIcon sx={{ fontSize: 18, color: 'text.disabled', ml: 2, my: 0.25 }} />
          )}
        </Box>
      ))}
    </Stack>
  );
}

/**
 * 작업양식(JobTemplate) 기준정보 뷰 — Pattern A 단일 마스터 + 임무 골격 편집
 * (ui_spec §3.1.1, domain_model §JobTemplate, ADR-021 / TASK-137 후속 잔여).
 *
 * 작업양식 = 저장된 재사용 임무 골격(L3). 인스턴스 tier 없음 — 관제에서
 * 파라미터를 채워 임무를 생성하는 핸드오프다. 골격은 순차 스텝(Primitive 표준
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
  const { selected, selectedId, toggle, select } = useMasterDetailSelection(crud.items);
  const [addOpen, setAddOpen] = useState(false);

  const packNameById = useMemo(
    () => new Map(approvedPacks.map((p) => [p.id, p.name])),
    [approvedPacks],
  );
  // 상세는 목록 행이 이미 들고 있는 `mission_skeleton` 을 읽는다 — 별도 조회가
  // 필요 없다(폼 편집 상태 `steps` 와는 다른 값이다: 저것은 다이얼로그 소유).
  const selectedSteps = useMemo(
    () => parseSkeleton(selected?.mission_skeleton),
    [selected],
  );

  // 임무 골격은 rhf 밖 로컬 상태로 관리한다(#095 WorkInstruction 스텝과 동형) —
  // 배열/재정렬은 rhf 필드보다 로컬 상태가 단순하다.
  const [steps, setSteps] = useState<SkeletonStep[]>([]);
  const [stepsTouched, setStepsTouched] = useState(false);

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('jobTemplates.validation.required')),
        description: z.string(),
        organization_id: z.string(),
      }),
    [t],
  );

  const form = useForm<TemplateFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const resetForm = useCallback(
    (data: JobTemplate | null) => {
      form.reset({
        name: data?.name ?? '',
        description: data?.description ?? '',
        organization_id: data?.organization_id ?? '',
      });
      setSteps(parseSkeleton(data?.mission_skeleton));
      setStepsTouched(false);
    },
    [form],
  );
  const edit = useCrudEditDialog<JobTemplate, UpsertJobTemplate>(crud, resetForm);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // 좌 452 px — 이름(+설명)·스텝 수·버전. 등록일은 상세 속성으로 옮겼다.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('jobTemplates.columns.name'),
        flex: 1,
        minWidth: 170,
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: 13.5, fontWeight: 600, lineHeight: 1.3 }}>
              {String(params.row.name)}
            </Typography>
            {/* 서브라인은 셀 접근성 이름에서 제외 (BackgroundsView 와 동일 규율). */}
            <Typography aria-hidden noWrap sx={{ fontSize: 11.5, color: 'text.disabled' }}>
              {typeof params.row.description === 'string' && params.row.description
                ? params.row.description
                : '—'}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'mission_skeleton',
        headerName: t('jobTemplates.columns.steps'),
        width: 80,
        sortable: false,
        align: 'center',
        headerAlign: 'center',
        valueGetter: (value: unknown) => (Array.isArray(value) ? value.length : 0),
      },
      {
        field: 'version',
        headerName: t('jobTemplates.columns.version'),
        width: 80,
        align: 'center',
        headerAlign: 'center',
      },
    ],
    [t],
  );

  const stepsValid = isSkeletonValid(steps);

  const onSubmit = form.handleSubmit(async (values) => {
    setStepsTouched(true);
    if (!stepsValid) return;
    const body: UpsertJobTemplate = {
      name: values.name,
      description: values.description.trim() || null,
      mission_skeleton: serializeSkeleton(steps),
      organization_id: values.organization_id || null,
    };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('jobTemplates.detail.placeholderTitle'),
          description: t('jobTemplates.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('jobTemplates.title')}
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
                  placeholder={t('jobTemplates.filterPlaceholder')}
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
          selected ? (
            <MasterDetailShell
              title={selected.name}
              titleAdornment={
                <Chip size="small" color="primary" label={`v${selected.version}`} />
              }
              subtitle={selected.description ?? undefined}
              onEdit={canWrite ? () => void edit.openEdit(selected.id) : undefined}
              attributes={[
                {
                  label: t('organizations.field.label'),
                  value: orgLabel(selected.organization_id),
                },
                { label: t('jobTemplates.columns.version'), value: String(selected.version) },
                { label: t('jobTemplates.columns.steps'), value: String(selectedSteps.length) },
                {
                  label: t('jobTemplates.columns.createdAt'),
                  value: new Date(selected.created_at).toLocaleDateString(i18n.language),
                },
                {
                  label: t('jobTemplates.detail.updatedAt'),
                  value: new Date(selected.updated_at).toLocaleDateString(i18n.language),
                },
              ]}
            >
              <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                {t('jobTemplates.detail.skeletonTitle')}
              </Typography>
              <MissionSkeletonChain
                key={selected.id}
                steps={selectedSteps}
                packNameById={packNameById}
              />
              {selected.placeholders && selected.placeholders.length > 0 && (
                // 서버가 스텝 target 에서 파생한 자리 — 오더가 채우는 칸(작업 탭). 칩의
                // 종류는 전부 「노드」다: 파생 원천이 스텝의 노드 target 뿐이다(ADR-060).
                <Box sx={{ mt: 2 }}>
                  <Typography variant="subtitle2" sx={{ mb: 0.75 }}>
                    {t('jobTemplates.detail.slots')}
                  </Typography>
                  <Stack direction="row" sx={{ flexWrap: 'wrap', gap: 0.75 }}>
                    {selected.placeholders.map((name) => (
                      <Chip
                        key={name}
                        size="small"
                        data-template-slot={name}
                        label={
                          <>
                            {name}
                            <Box component="span" sx={{ ml: 0.5, opacity: 0.65 }}>
                              · {t('jobTemplates.detail.slotKindNode')}
                            </Box>
                          </>
                        }
                      />
                    ))}
                  </Stack>
                </Box>
              )}
              <Alert severity="info" icon={false} sx={{ mt: 2.5, py: 0.5 }}>
                <Typography variant="caption">{t('jobTemplates.detail.deferred')}</Typography>
              </Alert>
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('jobTemplates.form.createTitle')}
        editTitle={t('jobTemplates.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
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
      </CrudEditFormDialog>

      {addOpen && (
        <JobTemplateAddDialog
          open
          onClose={() => setAddOpen(false)}
          onCreated={(created) => {
            setAddOpen(false);
            // 방금 만든 양식이 첫 페이지에 오도록 최신순으로 스냅한 뒤 연다.
            crud.setSort('updated_at:desc');
            select(created.id);
          }}
        />
      )}
      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
