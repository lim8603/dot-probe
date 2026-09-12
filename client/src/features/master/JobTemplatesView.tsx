import { useCallback, useEffect, useMemo, useState } from 'react';
import { Alert, Box, Button, Chip, Stack, TextField, Typography } from '@mui/material';
import { ArrowDownward as ArrowDownIcon } from '../../components/icons';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import VersionTab from '../../components/master/VersionTab';
import EditToggleBar from '../../components/master/EditToggleBar';
import ReferenceTable from '../../components/master/ReferenceTable';
import { pinNoteFor, sortNewestFirst, toVersionRow, type VersionRow } from '../../components/master/versionRows';
import { downloadJson, fileNameSafe } from '../../components/master/downloadFile';
import JobTemplateAddDialog from './JobTemplateAddDialog';
import MissionSkeletonEditor, { type PackOption } from './MissionSkeletonEditor';
import {
  type SkeletonStep,
  isSkeletonValid,
  parseSkeleton,
  serializeSkeleton,
} from './jobTemplateMeta';
import { useReferenceList, useVersionList } from './useVersions';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { ApiError, type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';

type JobTemplate = components['schemas']['JobTemplate'];
type UpsertJobTemplate = components['schemas']['UpsertJobTemplate'];
type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type JobTemplateVersion = components['schemas']['JobTemplateVersion'];
type JobTemplateReference = components['schemas']['JobTemplateReference'];

/** 작업지시서 목록 — PackRef 스텝 셀렉트 옵션. 승인 상태는 없다(ADR-065 결정 7):
 * 라이브 솔루션이 핀한 버전이 곧 쓰이는 버전이고, 참조는 머리 id 다. */
function usePacks(): PackOption[] {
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
        setPacks(paged.items.map((p) => ({ id: p.id, name: p.name })));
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
                ? // 참조가 끊긴(삭제된) 팩은 id 를 그대로 보여준다 —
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

/** 카드 편집의 로컬 초안 — 머리 행(id · version)에 묶인다. */
interface TemplateDraft {
  id: string;
  version: number;
  name: string;
  description: string;
  organization_id: string;
  steps: SkeletonStep[];
}

const draftOf = (row: JobTemplate): TemplateDraft => ({
  id: row.id,
  version: row.version,
  name: row.name,
  description: row.description ?? '',
  organization_id: row.organization_id ?? '',
  steps: parseSkeleton(row.mission_skeleton),
});

/**
 * 작업양식(JobTemplate) 기준정보 뷰 — Pattern A 단일 마스터 + 임무 골격 편집
 * (ui_spec §3.1.1, domain_model §JobTemplate, ADR-021 · TASK-177 S2 공통 버전 UX).
 *
 * 작업양식 = 저장된 재사용 임무 골격(L3). 인스턴스 tier 없음 — 관제에서
 * 파라미터를 채워 임무를 생성하는 핸드오프다. 골격은 순차 스텝(Primitive 표준
 * action / PackRef = 작업지시서 머리 참조)이고, **카드 안에서** 고친다: 읽기로 열린 카드의
 * 헤더 「편집」이 명칭 · 설명 · 조직 · 골격을 풀고, 바닥 저장 막대가 「저장하면 v{n+1}」을
 * 말한다 — 작업양식은 저장마다 새 버전이다(ADR-065 ⑧ · If-Match 잠금 번호 = 머리 번호).
 * 「버전」 탭이 계보와 되돌리기를 든다. 생성은 `JobTemplateAddDialog`(JSON | 빈 골격).
 *
 * **스코프 = tracer(Master 결정).** 순차 스텝 리스트만. 시각적 DAG(분기·동기·
 * 보상)는 TASK-146 이월.
 */
export default function JobTemplatesView() {
  const { t, i18n } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<JobTemplate, UpsertJobTemplate>('job-templates');
  const grid = useCrudGridModels(crud);
  const packs = usePacks();
  const { selected, selectedId, toggle, select } = useMasterDetailSelection(crud.items);
  const [addOpen, setAddOpen] = useState(false);

  const packNameById = useMemo(
    () => new Map(packs.map((p) => [p.id, p.name])),
    [packs],
  );

  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);
  // 삭제 확인만 다이얼로그 — 편집은 카드 안이다.
  const noopReset = useCallback(() => undefined, []);
  const edit = useCrudEditDialog<JobTemplate, UpsertJobTemplate>(crud, noopReset);

  // 「버전」 탭 · 참조 솔루션 표 · 저장 막대의 안내가 같은 목록을 읽는다.
  const versions = useVersionList<JobTemplateVersion>('job-templates', selectedId);
  const references = useReferenceList<JobTemplateReference>('job-templates', selectedId);
  const versionRows = useMemo(
    () => (versions.items ? sortNewestFirst(versions.items).map(toVersionRow) : null),
    [versions.items],
  );
  const [tabFor, setTabFor] = useState<{ id: string; tab: string } | null>(null);
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const tab = selected && tabFor?.id === selected.id ? tabFor.tab : 'compose';
  const editing = !!selected && editingFor === selected.id;

  // ── 카드 인라인 편집 — 초안은 로컬(rhf 밖 · 배열/재정렬은 로컬 상태가 단순하다), 「저장」이 PUT ──
  const [draft, setDraft] = useState<TemplateDraft | null>(null);
  const [stepsTouched, setStepsTouched] = useState(false);
  const [saving, setSaving] = useState(false);
  const dirty = !!selected && draft?.id === selected.id && draft.version === selected.version;
  const current: TemplateDraft | null = selected ? (dirty && draft ? draft : draftOf(selected)) : null;
  const patchDraft = (patch: Partial<TemplateDraft>) => {
    if (!selected) return;
    setDraft({ ...(dirty && draft ? draft : draftOf(selected)), ...patch });
  };
  const stepsValid = current ? isSkeletonValid(current.steps) : true;
  // 작업양식은 저장마다 새 버전(⑧) — 핀 안내는 「핀 n → v{n+1}」 또는 「저장하면 v{n+1}」.
  const pinNote = selected
    ? (pinNoteFor(references.items ?? [], selected.version) ?? { count: 0, next: selected.version + 1 })
    : undefined;

  const startEdit = () => {
    if (!selected || !canWrite) return;
    setTabFor({ id: selected.id, tab: 'compose' });
    setEditingFor(selected.id);
    setStepsTouched(false);
  };
  const cancelEdit = () => {
    setDraft(null);
    setEditingFor(null);
    setStepsTouched(false);
  };
  const saveInline = async () => {
    if (!selected || !dirty || !draft || !draft.name.trim()) return;
    setStepsTouched(true);
    if (!isSkeletonValid(draft.steps)) return;
    setSaving(true);
    try {
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDraft(null);
        crud.refresh();
        return;
      }
      await crud.update(
        selected.id,
        {
          name: draft.name.trim(),
          description: draft.description.trim() || null,
          mission_skeleton: serializeSkeleton(draft.steps),
          organization_id: draft.organization_id || null,
        },
        etag,
      );
      setDraft(null);
      setEditingFor(null);
      versions.refresh();
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDraft(null);
        crud.refresh();
      }
      // 그 외 실패 토스트는 useCrudResource 가 처리 — 초안은 유지한다.
    } finally {
      setSaving(false);
    }
  };
  /** 되돌리기 — 옛 골격이 새 버전으로 선다(작업양식은 늘 v{n+1}). */
  const restoreVersion = async (row: VersionRow) => {
    if (!selected) return;
    try {
      const head = await apiClient.post<JobTemplate>(`/job-templates/${selected.id}/versions/${row.version}/restore`, {});
      dispatch(notificationEnqueued(tc('versions.restored', { from: row.version, to: head.version }), 'success'));
      setDraft(null);
      crud.refresh();
      versions.refresh();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      throw error;
    }
  };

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
        renderCell: (params) => `v${String(params.value)}`,
      },
    ],
    [t],
  );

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
            titleAdornment={<PageGuide page="jobTemplates" />}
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
            // 편집은 카드 안(헤더 「편집」) — 목록 행에는 삭제만.
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
          />
        }
        detail={
          selected && current ? (
            <MasterDetailShell
              title={selected.name}
              headerEditor={
                editing ? (
                  <Stack spacing={1}>
                    <TextField
                      size="small"
                      fullWidth
                      required
                      label={t('jobTemplates.form.name')}
                      value={current.name}
                      error={!current.name.trim()}
                      onChange={(e) => patchDraft({ name: e.target.value })}
                    />
                    <TextField
                      size="small"
                      fullWidth
                      label={t('jobTemplates.form.description')}
                      value={current.description}
                      onChange={(e) => patchDraft({ description: e.target.value })}
                    />
                  </Stack>
                ) : undefined
              }
              titleAdornment={
                <Stack direction="row" spacing={0.5}>
                  <Chip size="small" color="primary" label={`v${selected.version}`} />
                  {selected.referenced_by_count > 0 && (
                    <Chip size="small" variant="outlined" label={t('jobTemplates.detail.pinnedBy', { count: selected.referenced_by_count })} />
                  )}
                </Stack>
              }
              subtitle={selected.description ?? undefined}
              editing={editing}
              tabs={{
                value: tab,
                onChange: (key) => setTabFor({ id: selected.id, tab: key }),
                items: [
                  { key: 'compose', label: tc('detail.compose') },
                  { key: 'versions', label: tc('versions.tab'), count: versionRows?.length },
                ],
              }}
              onEdit={canWrite ? startEdit : undefined}
              footer={
                editing ? (
                  <EditToggleBar
                    pinNote={pinNote}
                    head={selected.version}
                    onCancel={cancelEdit}
                    onSave={() => void saveInline()}
                    saving={saving}
                    saveDisabled={!dirty || !current.name.trim()}
                  />
                ) : undefined
              }
              attributes={
                tab !== 'compose'
                  ? undefined
                  : [
                      {
                        label: t('organizations.field.label'),
                        value: orgLabel(selected.organization_id),
                        editor: editing ? (
                          <OrganizationSelect
                            organizations={orgs.organizations}
                            value={current.organization_id}
                            onChange={(value) => patchDraft({ organization_id: value ?? '' })}
                          />
                        ) : undefined,
                      },
                      { label: t('jobTemplates.columns.version'), value: `v${selected.version}` },
                      { label: t('jobTemplates.columns.steps'), value: String(current.steps.length) },
                      {
                        label: t('jobTemplates.columns.createdAt'),
                        value: new Date(selected.created_at).toLocaleDateString(i18n.language),
                      },
                      {
                        label: t('jobTemplates.detail.updatedAt'),
                        value: new Date(selected.updated_at).toLocaleDateString(i18n.language),
                      },
                    ]
              }
              extra={
                !editing && tab === 'compose' ? (
                  <Stack direction="row" spacing={0.5}>
                    {/* 내보내기 = 추가 다이얼로그의 파일 임포트와 같은 모양(name · description · mission_skeleton) — 왕복한다(#195 8.3). */}
                    <Button
                      size="small"
                      variant="text"
                      sx={{ textTransform: 'none' }}
                      data-testid="job-template-export"
                      onClick={() =>
                        downloadJson(`${fileNameSafe(selected.name)}-v${selected.version}.json`, {
                          name: selected.name,
                          description: selected.description ?? null,
                          mission_skeleton: selected.mission_skeleton,
                        })
                      }
                    >
                      {t('jobTemplates.detail.export')}
                    </Button>
                    {canWrite && (
                      <Button
                        size="small"
                        variant="text"
                        color="error"
                        sx={{ textTransform: 'none' }}
                        disabled={selected.referenced_by_count > 0}
                        title={selected.referenced_by_count > 0 ? t('jobTemplates.detail.referencedHint') : undefined}
                        onClick={() => void edit.openDelete(selected.id)}
                      >
                        {tc('action.delete')}
                      </Button>
                    )}
                  </Stack>
                ) : null
              }
            >
              {tab === 'versions' ? (
                <VersionTab
                  rows={versionRows}
                  error={versions.error}
                  label={t('jobTemplates.versions.title')}
                  canRestore={canWrite && !editing}
                  restoreOutcome={{ bump: true, next: selected.version + 1 }}
                  onRestore={restoreVersion}
                />
              ) : (
                <Stack spacing={2}>
                  <Stack spacing={0.5} data-testid="job-template-references">
                    <Typography variant="subtitle2">{t('references.title')}</Typography>
                    <ReferenceTable
                      rows={
                        references.items
                          ? references.items.map((ref) => ({
                              solutionId: ref.solution_id,
                              solutionName: ref.solution_name,
                              lifecycle: ref.lifecycle,
                              version: ref.version ?? null,
                            }))
                          : null
                      }
                      error={references.error}
                      latest={selected.version}
                    />
                  </Stack>
                  {editing ? (
                    <Box>
                      <MissionSkeletonEditor
                        steps={current.steps}
                        onChange={(next) => {
                          patchDraft({ steps: next });
                          setStepsTouched(true);
                        }}
                        packs={packs}
                      />
                      {stepsTouched && !stepsValid && (
                        <Alert severity="error" sx={{ mt: 1 }}>
                          {t('jobTemplates.steps.invalid')}
                        </Alert>
                      )}
                    </Box>
                  ) : (
                    <Box>
                      <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                        {t('jobTemplates.detail.skeletonTitle')}
                      </Typography>
                      <MissionSkeletonChain key={selected.id} steps={current.steps} packNameById={packNameById} />
                    </Box>
                  )}
                  {selected.placeholders && selected.placeholders.length > 0 && (
                    // 서버가 스텝 target 에서 파생한 자리 — 오더가 채우는 칸(작업 탭). 칩의
                    // 종류는 전부 「노드」다: 파생 원천이 스텝의 노드 target 뿐이다(ADR-060).
                    <Box>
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
                </Stack>
              )}
            </MasterDetailShell>
          ) : null
        }
      />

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
