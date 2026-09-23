import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import ProtocolBodyEditor from './ProtocolBodyEditor';
import VersionTab from '../../components/master/VersionTab';
import EditToggleBar from '../../components/master/EditToggleBar';
import ReferenceTable from '../../components/master/ReferenceTable';
import { pinNoteFor, sortNewestFirst, toVersionRow, type VersionRow } from '../../components/master/versionRows';
import { useVersionList } from './useVersions';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizationFilter } from './useOrganizationFilter';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import {
  EMPTY_PROTOCOL_BODY,
  PROTOCOL_MEDIA,
  cloneBody,
  useProtocolCatalog,
  useProtocolReferences,
  type Protocol,
  type ProtocolBody,
} from './useProtocols';
import { FilterSelect, SearchField } from '../../components/master/FilterField';
import { fs } from '../../theme/tokens';

type UpsertProtocol = components['schemas']['UpsertProtocol'];
type CloneProtocol = components['schemas']['CloneProtocol'];
type ProtocolVersion = components['schemas']['ProtocolVersion'];

interface FormValues {
  name: string;
  organization_id: string;
  medium: string;
  /** 생성 다이얼로그의 출발 템플릿 — 시스템 규약 id 또는 `custom`. */
  template_id: string;
  active_low: boolean;
}

const EMPTY_FORM: FormValues = {
  name: '',
  organization_id: '',
  medium: 'RF',
  template_id: 'custom',
  active_low: false,
};

/** 카드 편집의 로컬 초안 — 머리 행에 묶인다(id · version). 다른 행을 고르거나 서버가 버전을 올리면 버려진다. */
interface ProtocolDraft {
  id: string;
  version: number;
  name: string;
  organization_id: string;
  medium: string;
  active_low: boolean;
  body: ProtocolBody;
}

const draftOf = (p: Protocol): ProtocolDraft => ({
  id: p.id,
  version: p.version,
  name: p.name,
  organization_id: p.organization_id ?? '',
  medium: p.medium,
  active_low: p.active_low,
  body: cloneBody(p.body),
});

/**
 * 규약 기준정보 뷰 (ADR-063 · 시안 `ProtocolMasterDetail` · TASK-177 S1/S2 공통 버전 UX).
 *
 * 좌 = 이름 · 표준 템플릿 배지 · 매체 · 참조 · 버전, 필터 = 이름 · 조직 · 매체.
 * 우 = 카드(헤더 → 탭 둘[구성 · 버전] → 속성 격자 → 참조 솔루션 → **단계 시퀀스 격자**).
 * 표준 템플릿은 읽기 전용 + 「복제」만; 조직 규약은 편집 · 복제 · 삭제(참조 중이면 서버 409).
 *
 * **카드는 읽기로 열린다.** 헤더 「편집」이 이름 · 매체 · 접점 · 조직 · 격자를 한꺼번에 풀고,
 * 바닥의 저장 막대(`EditToggleBar`)가 「취소 / 저장」과 핀 안내를 든다 — 초안 아닌 솔루션이
 * head 를 핀하고 있으면 저장이 새 버전을 만든다(서버 규칙 — 화면은 알릴 뿐이다). 「버전」 탭
 * (`VersionTab`)이 계보와 되돌리기를 든다. 「+ 추가」는 출발 템플릿 · 이름 · 조직 · 매체 · 접점까지만
 * 받고 만든 뒤 카드를 연다 — 격자는 11단계 × 8신호라 다이얼로그에 들어가지 않는다(회신 A).
 */
export default function ProtocolsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Protocol, UpsertProtocol>('protocols');
  const grid = useCrudGridModels(crud);
  const { selected: listSelected, selectedId, toggle: toggleSelected } = useMasterDetailSelection(crud.items);
  // 「만들면 상세 카드가 열립니다」 — 방금 만든 행은 현재 필터·페이지에 없어도 카드를
  // 연다. 목록에 나타나면 목록 행(최신)이 이긴다.
  const [created, setCreated] = useState<Protocol | null>(null);
  const selected = listSelected ?? (created && selectedId === created.id ? created : null);
  const organizations = useOrganizations();
  const orgLabel = useOrganizationLabel(organizations.byId);
  const orgFilter = useOrganizationFilter(crud);
  // 출발 템플릿 목록 = 표준 템플릿(조직 무관).
  const templates = useProtocolCatalog(null);
  const systemTemplates = useMemo(() => templates.protocols.filter((p) => p.is_system), [templates.protocols]);
  // 「참조 솔루션」 표 · 저장 막대의 핀 안내 · 되돌리기 결과가 같은 목록을 읽는다.
  const references = useProtocolReferences(selectedId);
  // 「버전」 탭 — 계보는 선택 행마다 한 번 읽고, 저장 · 되돌리기 뒤에 다시 읽는다.
  const versions = useVersionList<ProtocolVersion>('protocols', selectedId);
  const versionRows = useMemo(
    () => (versions.items ? sortNewestFirst(versions.items).map(toVersionRow) : null),
    [versions.items],
  );
  // 탭 · 편집 토글은 선택 행에 묶인다 — 다른 행을 고르면 읽기 · 「구성」으로 돌아간다.
  const [tabFor, setTabFor] = useState<{ id: string; tab: string } | null>(null);
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const tab = selected && tabFor?.id === selected.id ? tabFor.tab : 'compose';
  const editing = !!selected && editingFor === selected.id;

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('protocols.validation.required')),
        organization_id: z.string().min(1, t('protocols.validation.required')),
        medium: z.string().refine((v) => (PROTOCOL_MEDIA as readonly string[]).includes(v)),
        template_id: z.string(),
        active_low: z.boolean(),
      }),
    [t],
  );
  const form = useForm<FormValues>({ resolver: zodResolver(formSchema), defaultValues: EMPTY_FORM });

  // 생성 다이얼로그의 본문 · 출발 템플릿 · 방향 — 저장 body 에 그대로 실린다.
  const [body, setBody] = useState<ProtocolBody>(EMPTY_PROTOCOL_BODY);
  const [origin, setOrigin] = useState<{ template: string; direction: string | null }>({ template: 'custom', direction: null });

  const resetForm = useCallback(
    (data: Protocol | null) => {
      form.reset({
        name: data?.name ?? '',
        organization_id: data?.organization_id ?? '',
        medium: data?.medium ?? 'RF',
        template_id: 'custom',
        active_low: data?.active_low ?? false,
      });
      setBody(data ? cloneBody(data.body) : cloneBody(EMPTY_PROTOCOL_BODY));
      setOrigin({ template: data?.template ?? 'custom', direction: data?.direction ?? null });
    },
    [form],
  );
  // 다이얼로그는 생성 · 삭제 확인만 — 편집은 카드 안이다(S2).
  const edit = useCrudEditDialog<Protocol, UpsertProtocol>(crud, resetForm);

  // ── 카드 인라인 편집 — 초안은 로컬, 「저장」이 PUT ──
  const [draft, setDraft] = useState<ProtocolDraft | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const canAuthor = canWrite && !!selected && !selected.is_system;
  const inlineDirty = !!selected && draft?.id === selected.id && draft.version === selected.version;
  const current: ProtocolDraft | null = selected ? (inlineDirty && draft ? draft : draftOf(selected)) : null;
  const patchDraft = (patch: Partial<ProtocolDraft>) => {
    if (!selected) return;
    setDraft({ ...(inlineDirty && draft ? draft : draftOf(selected)), ...patch });
  };
  const pinNote = selected ? pinNoteFor(references.references, selected.version) : null;

  const startEdit = () => {
    if (!selected || !canAuthor) return;
    setTabFor({ id: selected.id, tab: 'compose' });
    setEditingFor(selected.id);
  };
  const cancelEdit = () => {
    setDraft(null);
    setEditingFor(null);
  };
  const saveInline = async () => {
    if (!selected || !inlineDirty || !draft || !draft.name.trim() || !draft.organization_id) return;
    setInlineSaving(true);
    try {
      // 낙관적 잠금: 카드가 보여 준 행과 서버 행이 같을 때만 그 ETag 로 쓴다 — 그 사이
      // 남이 고쳤으면 초안을 버리고 최신을 다시 읽는다(다이얼로그의 412 처리와 같은 뜻).
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDraft(null);
        crud.refresh();
        return;
      }
      const row = await crud.update(
        selected.id,
        {
          name: draft.name.trim(),
          organization_id: draft.organization_id,
          medium: draft.medium,
          template: selected.template,
          direction: selected.direction ?? null,
          active_low: draft.active_low,
          body: draft.body,
        },
        etag,
      );
      setDraft(null);
      setEditingFor(null);
      versions.refresh();
      if (created?.id === row.id) setCreated(row);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDraft(null);
        crud.refresh();
      }
      // 그 외 실패 토스트는 useCrudResource 가 처리 — 초안은 유지한다.
    } finally {
      setInlineSaving(false);
    }
  };
  /** 되돌리기 — 옛 스냅샷이 머리가 된다(핀 없으면 제자리 · 있으면 v{n+1}, 서버 규칙). */
  const restoreVersion = async (row: VersionRow) => {
    if (!selected) return;
    try {
      const head = await apiClient.post<Protocol>(`/protocols/${selected.id}/versions/${row.version}/restore`, {});
      dispatch(notificationEnqueued(tc('versions.restored', { from: row.version, to: head.version }), 'success'));
      setDraft(null);
      if (created?.id === head.id) setCreated(head);
      crud.refresh();
      versions.refresh();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      throw error;
    }
  };

  /** 생성 다이얼로그에서 출발 템플릿을 고르면 본문·방향·매체를 그 템플릿에서 가져온다. */
  const pickTemplate = (templateId: string) => {
    form.setValue('template_id', templateId);
    const source = systemTemplates.find((p) => p.id === templateId);
    if (!source) {
      setBody(cloneBody(EMPTY_PROTOCOL_BODY));
      setOrigin({ template: 'custom', direction: null });
      return;
    }
    setBody(cloneBody(source.body));
    setOrigin({ template: source.template, direction: source.direction ?? null });
    form.setValue('medium', source.medium);
    form.setValue('active_low', source.active_low);
  };

  const onSubmit = form.handleSubmit(async (values) => {
    const payload: UpsertProtocol = {
      name: values.name,
      organization_id: values.organization_id,
      medium: values.medium,
      template: origin.template,
      direction: origin.direction,
      active_low: values.active_low,
      body,
    };
    // 「만들면 상세 카드가 열립니다」 — 본문 저작은 카드에서.
    try {
      const row = await crud.create(payload);
      edit.closeDialog();
      setDraft(null);
      setCreated(row);
      if (selectedId !== row.id) toggleSelected(row.id);
    } catch {
      // 실패 토스트는 useCrudResource 가 처리 — 다이얼로그는 유지한다.
    }
  });

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => patchFilter('name', value));

  // ── 복제 다이얼로그 (표준 템플릿 → 조직 규약, 또는 아무 규약의 분기) ──
  const [cloneOf, setCloneOf] = useState<Protocol | null>(null);
  const [cloneForm, setCloneForm] = useState<{ name: string; organization_id: string; medium: string }>({ name: '', organization_id: '', medium: 'RF' });
  const [cloning, setCloning] = useState(false);
  const openClone = (source: Protocol) => {
    setCloneOf(source);
    setCloneForm({ name: `${source.name} (copy)`, organization_id: source.organization_id ?? '', medium: source.medium });
  };
  const submitClone = async () => {
    if (!cloneOf || !cloneForm.name.trim() || !cloneForm.organization_id) return;
    setCloning(true);
    try {
      const request: CloneProtocol = {
        name: cloneForm.name.trim(),
        organization_id: cloneForm.organization_id,
        medium: cloneForm.medium,
      };
      await apiClient.post<Protocol>(`/protocols/${cloneOf.id}/clone`, request);
      dispatch(notificationEnqueued(t('protocols.clone.done'), 'success'));
      setCloneOf(null);
      crud.refresh();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(t('protocols.clone.failed', { detail }), 'error'));
    } finally {
      setCloning(false);
    }
  };

  // i18n 키는 정적으로 검사된다 — 서버 어휘를 키로 곧장 잇지 않고 표로 잇는다.
  const directionLabel = useCallback(
    (direction: string | null | undefined) => {
      if (direction === 'equipment_to_robot') return t('protocols.direction.equipment_to_robot');
      if (direction === 'robot_to_equipment') return t('protocols.direction.robot_to_equipment');
      // 양방향(0061) — 로봇이 먼저 말을 걸고, 어느 갈래로 갈지는 설비의 대답이 정한다.
      if (direction === 'both') return t('protocols.direction.both');
      return t('protocols.direction.none');
    },
    [t],
  );
  const templateLabel = (template: string) => {
    switch (template) {
      case 'transfer':
        return t('protocols.template.transfer');
      case 'load':
        return t('protocols.template.load');
      case 'bidirectional':
        return t('protocols.template.bidirectional');
      case 'door':
        return t('protocols.template.door');
      case 'charger':
        return t('protocols.template.charger');
      case 'custom':
        return t('protocols.template.custom');
      default:
        return template;
    }
  };

  const columns: GridColDef[] = useMemo(
    () => [
      {
        // 칩은 **이름의 성질**(누가 소유하는가)이라 이름 옆이 자리다. 제목 없는 별도 열로 두면
        // 그 칸이 무엇인지 말하지 않고, 표본 대부분이 빈칸이라 빈 열이 이름 폭을 상시로 든다
        // (🧭 2026-09-20 답 1).
        field: 'name',
        headerName: t('protocols.columns.name'),
        flex: 1,
        minWidth: 180,
        // 이름 + (표준 템플릿) · 보조 줄 = 방향 · 소유 조직(시안) — 보조 줄은 접근성 이름에서 뺀다.
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0, width: '100%' }}>
            <Stack direction="row" spacing={0.75} alignItems="center" sx={{ minWidth: 0 }}>
              <Box
                component="span"
                data-testid="protocol-name"
                sx={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', fontWeight: 600, lineHeight: 1.3 }}
              >
                {String(params.value)}
              </Box>
              {params.row.is_system && (
                <Chip
                  variant="outlined"
                  label={t('protocols.system.badge')}
                  sx={{ height: 20, fontSize: fs.tag, borderStyle: 'dashed', flex: 'none' }}
                />
              )}
            </Stack>
            <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
              {params.row.is_system
                ? directionLabel(params.row.direction)
                : `${directionLabel(params.row.direction)} · ${orgLabel(params.row.organization_id)}`}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'medium',
        headerName: t('protocols.columns.medium'),
        width: 70,
        align: 'center',
        headerAlign: 'center',
        renderCell: (params) => <Chip variant="outlined" label={String(params.value)} sx={{ height: 20, fontSize: fs.tag }} />,
      },
      {
        field: 'referenced_by_count',
        headerName: t('protocols.columns.references'),
        width: 70,
        align: 'right',
        headerAlign: 'right',
        // 맨 숫자는 무엇의 수인지 말하지 않는다 — 열 제목과 떨어져 읽히는 자리라 단위를 값이 든다.
        renderCell: (params) =>
          Number(params.value) > 0
            ? t('protocols.list.refCount', { count: Number(params.value) })
            : t('protocols.list.refNone'),
      },
      {
        field: 'version',
        headerName: t('protocols.columns.version'),
        width: 64,
        renderCell: (params) => `v${String(params.value)}`,
      },
    ],
    [t, directionLabel, orgLabel],
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('protocols.detail.placeholderTitle'),
          description: t('protocols.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('protocols.title')}
            titleAdornment={<PageGuide page="protocols" />}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={toggleSelected}
            selectedRowId={selectedId}
            toolbarSlot={
              <>
                <SearchField placeholder={t('protocols.filterPlaceholder')} onChange={onNameFilterChange} />
                <OrganizationFilter organizations={organizations.organizations} value={orgFilter.value} onChange={orgFilter.onChange} />
                <FilterSelect
                  label={t('protocols.columns.medium')}
                  value={crud.query.filters.medium ?? ''}
                  onChange={(value) => patchFilter('medium', value)}
                >
                  <MenuItem value="">{t('protocols.medium.all')}</MenuItem>
                  {PROTOCOL_MEDIA.map((m) => (
                    <MenuItem key={m} value={m}>
                      {m}
                    </MenuItem>
                  ))}
                </FilterSelect>
              </>
            }
            onAdd={canWrite ? edit.openCreate : undefined}
            // 편집은 카드 안(헤더 「편집」) — 목록 행에는 삭제만. 표준 템플릿 · 참조가 있는 규약은
            // 색을 걷고 사유를 툴팁이 든다(icon-map §19 — 자리를 비우지 않는다).
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            deleteBlockedReason={(row) =>
              row.is_system
                ? // 이 화면은 시스템 제공 행을 「표준 템플릿」이라 부른다(칩도 그 낱말) — 공용
                  // 문구 대신 화면의 어휘로 말한다. 다른 세 화면은 공용 문구 그대로다.
                  t('protocols.detail.systemDeleteHint')
                : row.referenced_by_count > 0
                  ? t('protocols.detail.referencedHint', { count: row.referenced_by_count })
                  : null
            }
          />
        }
        detail={
          selected && current ? (
            <MasterDetailShell
              title={selected.name}
              headerEditor={
                editing ? (
                  <TextField
                    fullWidth
                    required
                    label={t('protocols.form.name')}
                    value={current.name}
                    error={!current.name.trim()}
                    onChange={(e) => patchDraft({ name: e.target.value })}
                  />
                ) : undefined
              }
              titleAdornment={
                // 매체 · 방향 · 소유 조직은 속성 칸이 든다 — 머리에 다시 적지 않는다(시안).
                <Stack direction="row" spacing={0.5}>
                  <Chip color="primary" variant="outlined" label={`v${selected.version}`} />
                  {selected.is_system && (
                    <Chip variant="outlined" label={t('protocols.system.badge')} sx={{ borderStyle: 'dashed' }} />
                  )}
                </Stack>
              }
              editing={editing}
              tabs={{
                value: tab,
                onChange: (key) => setTabFor({ id: selected.id, tab: key }),
                items: [
                  { key: 'compose', label: tc('detail.compose') },
                  { key: 'versions', label: tc('versions.tab'), count: versionRows?.length },
                  // 참조 = 셋째 탭(디자인 답 3) — 작업양식 · 작업지시서 · 배경과 같은 자리.
                  {
                    key: 'references',
                    label: t('references.tab'),
                    count: references.loading ? undefined : references.references.length,
                  },
                ],
              }}
              onEdit={canAuthor ? startEdit : undefined}
              footer={
                editing ? (
                  <EditToggleBar
                    pinNote={pinNote}
                    head={selected.version}
                    onCancel={cancelEdit}
                    onSave={() => void saveInline()}
                    saving={inlineSaving}
                    saveDisabled={!inlineDirty || !current.name.trim() || !current.organization_id}
                  />
                ) : undefined
              }
              attributes={
                tab !== 'compose'
                  ? undefined
                  : [
                      {
                        label: t('protocols.detail.medium'),
                        value: selected.medium,
                        editor: editing ? (
                          <TextField
                            select
                            fullWidth
                            label={t('protocols.detail.medium')}
                            value={current.medium}
                            onChange={(e) => patchDraft({ medium: e.target.value })}
                          >
                            {PROTOCOL_MEDIA.map((m) => (
                              <MenuItem key={m} value={m}>
                                {m}
                              </MenuItem>
                            ))}
                          </TextField>
                        ) : undefined,
                      },
                      {
                        label: t('protocols.detail.contact'),
                        value: t(selected.active_low ? 'protocols.contact.low' : 'protocols.contact.high'),
                        editor: editing ? (
                          <TextField
                            select
                            fullWidth
                            label={t('protocols.detail.contact')}
                            value={current.active_low ? 'low' : 'high'}
                            onChange={(e) => patchDraft({ active_low: e.target.value === 'low' })}
                          >
                            <MenuItem value="high">{t('protocols.contact.high')}</MenuItem>
                            <MenuItem value="low">{t('protocols.contact.low')}</MenuItem>
                          </TextField>
                        ) : undefined,
                      },
                      { label: t('protocols.detail.template'), value: templateLabel(selected.template) },
                      { label: t('protocols.columns.direction'), value: directionLabel(selected.direction) },
                      {
                        label: t('protocols.detail.organization'),
                        value: selected.organization_id ? orgLabel(selected.organization_id) : null,
                        editor: editing ? (
                          <OrganizationSelect
                            organizations={organizations.organizations}
                            value={current.organization_id}
                            onChange={(v) => patchDraft({ organization_id: v ?? '' })}
                            required
                            error={!current.organization_id}
                          />
                        ) : undefined,
                      },
                      {
                        label: t('protocols.detail.references'),
                        value: t('protocols.detail.referencesSplit', {
                          live: selected.referenced_by.live,
                          draft: selected.referenced_by.draft,
                        }),
                      },
                    ]
              }
              actions={
                canWrite && !editing && tab === 'compose' ? (
                  <Stack direction="row" spacing={1}>
                    <Button variant="outlined" color="inherit" data-protocol-action="clone" onClick={() => openClone(selected)}>
                      {t('protocols.detail.clone')}
                    </Button>
                  </Stack>
                ) : null
              }
            >
              {tab === 'versions' ? (
                <VersionTab
                  rows={versionRows}
                  error={versions.error}
                  label={t('protocols.versions.title')}
                  canRestore={canAuthor && !editing}
                  restoreOutcome={pinNote ? { bump: true, next: selected.version + 1 } : { bump: false, head: selected.version }}
                  onRestore={restoreVersion}
                />
              ) : tab === 'references' ? (
                // 참조 솔루션 — 라이브는 핀한 버전, 초안은 「예정」(승격 시 head 핀). 배치 수를 꼬리에.
                <Box data-testid="protocol-references">
                  <ReferenceTable
                    rows={
                      references.loading
                        ? null
                        : references.references.map((ref) => ({
                            solutionId: ref.solution_id,
                            solutionName: ref.solution_name,
                            lifecycle: ref.lifecycle,
                            version: ref.version ?? null,
                            note: t('protocols.detail.referencePlacements', { count: ref.placements }),
                          }))
                    }
                    latest={selected.version}
                  />
                </Box>
              ) : (
                <Stack spacing={1.5}>
                  {/* 공통 열림 제목은 갈래가 있을 때만 — 없으면 판 머리(「단계 시퀀스」)가 제목이다. */}
                  {current.body.branches?.length ? (
                    <Typography variant="subtitle2">{t('protocols.branch.shared')}</Typography>
                  ) : null}
                  {/* 편집 밖에서는 잠긴 판(읽기) — 「편집」이 풀고 저장 막대가 닫는다. */}
                  <ProtocolBodyEditor
                    key={`${selected.id}@${selected.version}`}
                    body={current.body}
                    onChange={editing ? (next) => patchDraft({ body: next }) : undefined}
                  />
                  {/* 양방향 규약은 공통 열림 뒤로 갈래가 둘 이상 갈린다(ADR-063 Amendment 1
                      결정 13) — 갈래마다 같은 판을 세우고, 어느 신호가 그 갈래를 고르는지
                      머리에 적는다. 신호 자리는 규약에 한 벌이라 어느 판에서 고쳐도 같다. */}
                  {current.body.branches?.map((branch, index) => (
                    <Stack key={branch.key} spacing={0.5} sx={{ pt: 1 }}>
                      <Stack direction="row" alignItems="baseline" spacing={1}>
                        <Typography variant="subtitle2">
                          {t('protocols.branch.title', { name: branch.name })}
                        </Typography>
                        <Typography variant="caption" color="text.secondary">
                          {t('protocols.branch.when', { signals: branch.when.join(' · ') })}
                        </Typography>
                      </Stack>
                      <ProtocolBodyEditor
                        key={`${selected.id}@${selected.version}#${branch.key}`}
                        body={{ signals: current.body.signals, stages: branch.stages }}
                        onChange={
                          editing
                            ? (next) =>
                                patchDraft({
                                  body: {
                                    ...current.body,
                                    signals: next.signals,
                                    branches: (current.body.branches ?? []).map((b, i) =>
                                      i === index ? { ...b, stages: next.stages } : b,
                                    ),
                                  },
                                })
                            : undefined
                        }
                      />
                    </Stack>
                  ))}
                  {canAuthor && !editing && (
                    <Typography variant="caption" color="probe.textFaint">
                      {t('protocols.detail.authorHint')}
                    </Typography>
                  )}
                </Stack>
              )}
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('protocols.form.createTitle')}
        editTitle={t('protocols.form.createTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="template_id"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} select label={t('protocols.form.template')} onChange={(e) => pickTemplate(e.target.value)}>
              <MenuItem value="custom">{t('protocols.template.custom')}</MenuItem>
              {systemTemplates.map((p) => (
                <MenuItem key={p.id} value={p.id}>
                  {p.name}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField {...field} label={t('protocols.form.name')} required error={!!fieldState.error} helperText={fieldState.error?.message} autoFocus />
          )}
        />
        <Controller
          name="organization_id"
          control={form.control}
          render={({ field, fieldState }) => (
            <OrganizationSelect
              organizations={organizations.organizations}
              value={field.value}
              onChange={(v) => field.onChange(v ?? '')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
            />
          )}
        />
        <Stack direction="row" spacing={1.5} alignItems="center">
          <Controller
            name="medium"
            control={form.control}
            render={({ field }) => (
              <TextField {...field} select label={t('protocols.form.medium')} sx={{ minWidth: 120 }}>
                {PROTOCOL_MEDIA.map((m) => (
                  <MenuItem key={m} value={m}>
                    {m}
                  </MenuItem>
                ))}
              </TextField>
            )}
          />
          <Controller
            name="active_low"
            control={form.control}
            render={({ field }) => (
              <FormControlLabel
                control={<Switch checked={field.value} onChange={(e) => field.onChange(e.target.checked)} />}
                label={t('protocols.form.activeLow')}
              />
            )}
          />
        </Stack>
        <Typography variant="caption" color="probe.textFaint">
          {t('protocols.form.createFootnote')}
        </Typography>
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />

      <Dialog open={cloneOf !== null} onClose={() => (cloning ? undefined : setCloneOf(null))} fullWidth maxWidth="xs">
        <DialogTitle>{t('protocols.clone.title', { name: cloneOf?.name ?? '' })}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField
              label={t('protocols.clone.name')}
              value={cloneForm.name}
              autoFocus
              required
              onChange={(e) => setCloneForm((f) => ({ ...f, name: e.target.value }))}
            />
            <OrganizationSelect
              organizations={organizations.organizations}
              value={cloneForm.organization_id}
              onChange={(v) => setCloneForm((f) => ({ ...f, organization_id: v ?? '' }))}
              required
            />
            <TextField
              select
              label={t('protocols.form.medium')}
              value={cloneForm.medium}
              onChange={(e) => setCloneForm((f) => ({ ...f, medium: e.target.value }))}
            >
              {PROTOCOL_MEDIA.map((m) => (
                <MenuItem key={m} value={m}>
                  {m}
                </MenuItem>
              ))}
            </TextField>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button variant="outlined" color="inherit" onClick={() => setCloneOf(null)} disabled={cloning}>
            {t('protocols.clone.cancel')}
          </Button>
          <Button
            variant="contained"
            onClick={() => void submitClone()}
            disabled={cloning || !cloneForm.name.trim() || !cloneForm.organization_id}
          >
            {t('protocols.clone.submit')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
}
