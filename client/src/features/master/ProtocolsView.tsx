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
import { Link as RouterLink } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import ProtocolBodyEditor from './ProtocolBodyEditor';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizationFilter } from './useOrganizationFilter';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import {
  EMPTY_PROTOCOL_BODY,
  PROTOCOL_MEDIA,
  cloneBody,
  headPinnedBy,
  useProtocolCatalog,
  useProtocolReferences,
  type Protocol,
  type ProtocolBody,
} from './useProtocols';

type UpsertProtocol = components['schemas']['UpsertProtocol'];
type CloneProtocol = components['schemas']['CloneProtocol'];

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

/**
 * 규약 기준정보 뷰 (ADR-063 · 시안 `ProtocolMasterDetail`).
 *
 * 좌 = 이름 · 표준 템플릿 배지 · 매체 · 참조 · 버전, 필터 = 이름 · 조직 · 매체.
 * 우 = 헤더(이름 + 매체 + 배지 + 버전) → 속성 격자 → **단계 시퀀스 격자**.
 * 표준 템플릿은 읽기 전용 + 「복제」만; 조직 규약은 편집 · 복제 · 삭제(참조 중이면
 * 서버 409). 초안 아닌 솔루션이 핀한 규약을 고치면 서버가 새 버전을 만든다 —
 * 화면은 그 버전을 보여 줄 뿐 계보 규칙을 따로 들지 않는다.
 */
export default function ProtocolsView() {
  const { t } = useTranslation('solution');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Protocol, UpsertProtocol>('protocols');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle: toggleSelected } = useMasterDetailSelection(crud.items);
  const organizations = useOrganizations();
  const orgLabel = useOrganizationLabel(organizations.byId);
  const orgFilter = useOrganizationFilter(crud);
  // 출발 템플릿 목록 = 표준 템플릿(조직 무관).
  const templates = useProtocolCatalog(null);
  const systemTemplates = useMemo(() => templates.protocols.filter((p) => p.is_system), [templates.protocols]);
  // 「참조 솔루션」 표(상세) — 라이브 먼저. 편집 다이얼로그의 버전 안내도 같은 목록을 읽는다.
  const references = useProtocolReferences(selectedId);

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

  // 본문(신호맵 + 단계)은 격자가 통째로 다루므로 폼 밖 상태다. 편집 진입 시 원본을
  // 복사해 두고, 출발 템플릿·방향은 저장 body 에 그대로 실린다.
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
  const edit = useCrudEditDialog<Protocol, UpsertProtocol>(crud, resetForm);
  // 저장 시 버전 안내(시안 C): 되돌릴 수 없는 갈림을 알리는 유일한 자리. 편집 대상이
  // 선택 행이 아닐 수도 있어(표 행 연필) 그 행의 참조를 따로 읽는다.
  const editingId = edit.dialog === 'edit' ? edit.editing?.id : undefined;
  const editingRefs = useProtocolReferences(editingId);
  const editingHead = crud.items.find((p) => p.id === editingId)?.version;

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
    await edit.submit(payload);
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
  const directionLabel = (direction: string | null | undefined) => {
    if (direction === 'equipment_to_robot') return t('protocols.direction.equipment_to_robot');
    if (direction === 'robot_to_equipment') return t('protocols.direction.robot_to_equipment');
    return t('protocols.direction.none');
  };
  const templateLabel = (template: string) => {
    switch (template) {
      case 'transfer':
        return t('protocols.template.transfer');
      case 'load':
        return t('protocols.template.load');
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
      { field: 'name', headerName: t('protocols.columns.name'), flex: 1, minWidth: 160 },
      {
        field: 'is_system',
        headerName: '',
        width: 96,
        sortable: false,
        renderCell: (params) =>
          params.value ? (
            <Chip size="small" variant="outlined" label={t('protocols.system.badge')} sx={{ height: 20, fontSize: 11, borderStyle: 'dashed' }} />
          ) : null,
      },
      {
        field: 'medium',
        headerName: t('protocols.columns.medium'),
        width: 70,
        renderCell: (params) => <Chip size="small" variant="outlined" label={String(params.value)} sx={{ height: 20, fontSize: 11 }} />,
      },
      {
        field: 'referenced_by_count',
        headerName: t('protocols.columns.references'),
        width: 70,
        align: 'right',
        headerAlign: 'right',
      },
      {
        field: 'version',
        headerName: t('protocols.columns.version'),
        width: 64,
        renderCell: (params) => `v${String(params.value)}`,
      },
    ],
    [t],
  );

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('protocols.detail.placeholderTitle'),
          description: t('protocols.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('protocols.title')}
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
              <Stack direction="row" spacing={1} alignItems="center">
                <TextField
                  size="small"
                  placeholder={t('protocols.filterPlaceholder')}
                  onChange={(e) => onNameFilterChange(e.target.value.trim())}
                />
                <OrganizationFilter organizations={organizations.organizations} value={orgFilter.value} onChange={orgFilter.onChange} />
                <TextField
                  select
                  size="small"
                  sx={{ minWidth: 110 }}
                  label={t('protocols.columns.medium')}
                  value={crud.query.filters.medium ?? ''}
                  onChange={(e) => patchFilter('medium', e.target.value)}
                >
                  <MenuItem value="">{t('protocols.medium.all')}</MenuItem>
                  {PROTOCOL_MEDIA.map((m) => (
                    <MenuItem key={m} value={m}>
                      {m}
                    </MenuItem>
                  ))}
                </TextField>
              </Stack>
            }
            onAdd={canWrite ? edit.openCreate : undefined}
            onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.name}
              titleAdornment={
                <Stack direction="row" spacing={0.5}>
                  <Chip size="small" variant="outlined" label={selected.medium} />
                  <Chip size="small" variant="outlined" label={`v${selected.version}`} />
                  {selected.is_system && (
                    <Chip size="small" variant="outlined" label={t('protocols.system.badge')} sx={{ borderStyle: 'dashed' }} />
                  )}
                </Stack>
              }
              subtitle={
                selected.is_system
                  ? t('protocols.system.caption')
                  : `${orgLabel(selected.organization_id)} · ${directionLabel(selected.direction)}`
              }
              onEdit={canWrite && !selected.is_system ? () => void edit.openEdit(selected.id) : undefined}
              attributes={[
                { label: t('protocols.detail.medium'), value: selected.medium },
                {
                  label: t('protocols.detail.contact'),
                  value: t(selected.active_low ? 'protocols.contact.low' : 'protocols.contact.high'),
                },
                { label: t('protocols.detail.template'), value: templateLabel(selected.template) },
                { label: t('protocols.columns.direction'), value: directionLabel(selected.direction) },
                {
                  label: t('protocols.detail.organization'),
                  value: selected.organization_id ? orgLabel(selected.organization_id) : null,
                },
                {
                  label: t('protocols.detail.references'),
                  value: t('protocols.detail.referencesSplit', {
                    live: selected.referenced_by.live,
                    draft: selected.referenced_by.draft,
                  }),
                },
              ]}
              extra={
                canWrite ? (
                  <Stack direction="row" spacing={1}>
                    <Button size="small" variant="outlined" sx={{ textTransform: 'none' }} data-protocol-action="clone" onClick={() => openClone(selected)}>
                      {t('protocols.detail.clone')}
                    </Button>
                    {!selected.is_system && (
                      <Button
                        size="small"
                        variant="text"
                        color="error"
                        sx={{ textTransform: 'none' }}
                        data-protocol-action="delete"
                        disabled={selected.referenced_by_count > 0}
                        title={selected.referenced_by_count > 0 ? t('protocols.detail.referencedHint') : undefined}
                        onClick={() => void edit.openDelete(selected.id)}
                      >
                        {t('protocols.detail.delete')}
                      </Button>
                    )}
                  </Stack>
                ) : null
              }
            >
              <Stack spacing={1.5}>
                {/* 참조 솔루션 — 라이브는 핀한 버전, 초안은 「예정」(승격 시 head 핀). */}
                <Stack spacing={0.5} data-testid="protocol-references">
                  <Typography variant="subtitle2">{t('protocols.detail.references')}</Typography>
                  {!references.loading && references.references.length === 0 && (
                    <Typography variant="caption" color="text.disabled">
                      {t('protocols.detail.referencesNone')}
                    </Typography>
                  )}
                  {references.references.map((ref) => (
                    <Stack key={ref.solution_id} direction="row" spacing={1} alignItems="center">
                      <Typography
                        variant="body2"
                        component={RouterLink}
                        to={`/solutions/${ref.solution_id}`}
                        sx={{ flex: 1, minWidth: 0, color: 'inherit', textDecoration: 'none' }}
                        noWrap
                      >
                        {ref.solution_name}
                      </Typography>
                      <Chip
                        size="small"
                        variant="outlined"
                        label={t(`solutions.lifecycle.${ref.lifecycle}`, { defaultValue: ref.lifecycle })}
                        sx={{ height: 20, fontSize: 11 }}
                      />
                      <Chip
                        size="small"
                        variant="outlined"
                        label={
                          ref.version === null || ref.version === undefined
                            ? t('protocols.detail.referencePending')
                            : `v${ref.version}`
                        }
                        sx={{ height: 20, fontSize: 11, ...(ref.version == null ? { borderStyle: 'dashed' } : {}) }}
                      />
                      <Typography variant="caption" color="text.secondary" sx={{ width: 40, textAlign: 'right' }}>
                        {t('protocols.detail.referencePlacements', { count: ref.placements })}
                      </Typography>
                    </Stack>
                  ))}
                </Stack>
                <Stack spacing={0.5}>
                  <Typography variant="subtitle2">{t('protocols.form.body')}</Typography>
                  <ProtocolBodyEditor key={`${selected.id}@${selected.version}`} body={selected.body} />
                </Stack>
              </Stack>
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('protocols.form.createTitle')}
        editTitle={t('protocols.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        {edit.dialog === 'create' && (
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
        )}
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
        <Typography variant="subtitle2">{t('protocols.form.body')}</Typography>
        <ProtocolBodyEditor body={body} onChange={setBody} />
        {/* 버전 안내(시안 C) — 초안 아닌 솔루션이 head 를 핀하고 있으면 저장은 새 버전이다. */}
        {editingId && editingHead !== undefined && !editingRefs.loading && (
          <Typography variant="caption" color="text.secondary" data-testid="protocol-version-notice">
            {headPinnedBy(editingRefs.references, editingHead) > 0
              ? t('protocols.form.versionBump', {
                  count: headPinnedBy(editingRefs.references, editingHead),
                  version: editingHead,
                  next: editingHead + 1,
                })
              : t('protocols.form.versionInPlace', { version: editingHead })}
          </Typography>
        )}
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
          <Button onClick={() => setCloneOf(null)} disabled={cloning}>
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
