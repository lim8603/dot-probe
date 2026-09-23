import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Chip,
  MenuItem,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { alpha } from '@mui/material/styles';
import { ChevronRight, ErrorOutline } from '../../components/icons';
import type { GridColDef } from '@mui/x-data-grid';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import { booleanStateChip } from '../../components/chips';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { ApiError, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import EditToggleBar from '../../components/master/EditToggleBar';
import OrganizationDeleteBlockedDialog from './OrganizationDeleteBlockedDialog';
import {
  ORGANIZATION_ENTITIES,
  ORGANIZATION_ENTITY_ROUTE,
  fetchOrganizationReferences,
  useOrganizationReferences,
  type OrganizationReferences,
} from './useOrganizationReferences';
import { SearchField } from '../../components/master/FilterField';

type Organization = components['schemas']['Organization'];
type UpsertOrganization = components['schemas']['UpsertOrganization'];

interface OrgFormValues {
  name: string;
  code: string;
  location: string;
  description: string;
  state: string;
}

/** 상태 문구는 계약의 두 값에만 대응한다 — 낯선 값이 와도 키를 지어내지 않는다. */
function stateKey(state: string): 'Active' | 'Inactive' {
  return state === 'Inactive' ? 'Inactive' : 'Active';
}

const EMPTY_FORM: OrgFormValues = {
  name: '',
  code: '',
  location: '',
  description: '',
  state: 'Active',
};

/**
 * 조직 기준정보 뷰 — Pattern A 마스터-디테일 (ui_spec §3.1.1, TASK-155 → ADR-030).
 *
 * 조직은 용도 중립 그룹/식별 라벨(domain_model §Organization)로 **격리·권한·과금
 * 경계가 아니다**. 다른 엔티티가 조직을 참조하지만 그것은 필터링 편의를 위한
 * 것이고, 접근 통제는 전적으로 사용자 역할이 한다.
 *
 * 상세 본문의 통계는 인스턴스 목록 자리를 대신한다 — 조직에는 인스턴스 tier 가
 * 없고, "이 라벨을 무엇이 달고 있나"가 조직에 대해 물을 수 있는 유일한 실질적
 * 질문이다.
 */
export default function OrganizationsView() {
  const { t, i18n } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Organization, UpsertOrganization>('organizations');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('organizations.validation.required')),
        code: z.string(),
        location: z.string(),
        description: z.string(),
        state: z.string(),
      }),
    [t],
  );

  const form = useForm<OrgFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const resetForm = useCallback(
    (data: Organization | null) => {
      form.reset({
        name: data?.name ?? '',
        code: data?.code ?? '',
        location: data?.location ?? '',
        description: data?.description ?? '',
        state: data?.state ?? 'Active',
      });
    },
    [form],
  );
  // 다이얼로그는 생성 · 삭제 확인만 — 편집은 카드 안이다(규칙 13 · TASK-189 A7).
  const edit = useCrudEditDialog<Organization, UpsertOrganization>(crud, resetForm);

  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selected && editingFor === selected.id;
  const startEdit = () => {
    if (!selected || !canWrite) return;
    resetForm(selected);
    setEditingFor(selected.id);
  };
  const cancelEdit = () => setEditingFor(null);
  const openCreate = () => {
    setEditingFor(null);
    edit.openCreate();
  };

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const references = useOrganizationReferences(selected?.id);

  // 삭제 거부는 시도 결과가 아니라 **시도 전 판정**이다: 서버도 409 로 막지만,
  // 실패를 보여 주기 전에 무엇이 참조 중인지 이미 알 수 있으므로 확인 다이얼로그
  // 대신 사유와 대안을 띄운다.
  const [blocked, setBlocked] = useState<{
    row: Organization;
    references: OrganizationReferences | null;
  } | null>(null);
  const [deactivating, setDeactivating] = useState(false);

  const onDeleteRequested = useCallback(
    async (id: string) => {
      const row = crud.items.find((o) => o.id === id);
      if (!row) return;
      try {
        const refs = await fetchOrganizationReferences(id);
        if (refs.total > 0) {
          setBlocked({ row, references: refs });
          return;
        }
      } catch {
        // 참조를 세지 못했으면 판정을 지어내지 않는다 — 평소 확인 경로로
        // 넘기고, 실제로 참조가 있으면 서버의 409 가 막는다.
      }
      await edit.openDelete(id);
    },
    [crud.items, edit],
  );

  const onDeactivate = useCallback(async () => {
    if (!blocked) return;
    setDeactivating(true);
    try {
      // 목록 행이 아니라 방금 읽은 값으로 쓴다 — 목록은 오래됐을 수 있고,
      // 낙관 잠금을 걸려면 그 읽기의 ETag 가 필요하다.
      const { data, etag } = await crud.getForEdit(blocked.row.id);
      await crud.update(
        blocked.row.id,
        {
          name: data.name,
          code: data.code,
          location: data.location,
          description: data.description,
          state: 'Inactive',
        },
        etag,
      );
      setBlocked(null);
    } finally {
      setDeactivating(false);
    }
  }, [blocked, crud]);

  // 좌 452 px — 이름·코드·상태. 위치·설명·날짜는 상세로 옮겼다.
  //
  // 시안이 처음 그렸던 "데이터셋 수" 컬럼은 넣지 않는다: 행마다 여덟 개 집계를
  // 돌려야 하는 값이라 페이지 하나가 수십 개의 질의가 된다. 그 숫자는 상세의
  // 통계 카드에서 조직 하나에 대해서만 센다(ADR-030, 시안 반영 완료).
  const columns: GridColDef[] = useMemo(
    () => [
      // 좌 452 px 안에 이름·코드·상태·행 액션이 함께 들어가야 한다. 상태 컬럼을
      // 더하면서 액션이 패널 밖으로 밀려 잘렸으므로 앞 두 컬럼을 좁혔다.
      { field: 'name', headerName: t('organizations.columns.name'), flex: 1, minWidth: 150 },
      {
        field: 'code',
        headerName: t('organizations.columns.code'),
        width: 100,
        renderCell: (params) =>
          params.value ? (
            <Typography variant="body2">
              {String(params.value)}
            </Typography>
          ) : (
            <Typography variant="caption" color="probe.textFaint">
              —
            </Typography>
          ),
      },
      {
        field: 'state',
        headerName: t('organizations.columns.state'),
        width: 76,
        sortable: true,
        renderCell: (params) => (
          <Chip
            label={t(`organizations.states.${stateKey(String(params.value))}`)}
            {...booleanStateChip(params.value === 'Active')}
          />
        ),
      },
    ],
    [t],
  );

  const bodyOf = (values: OrgFormValues): UpsertOrganization => ({
    name: values.name,
    code: values.code.trim() || null,
    location: values.location.trim() || null,
    description: values.description.trim() || null,
    state: values.state,
  });
  const onSubmit = form.handleSubmit(async (values) => {
    await edit.submit(bodyOf(values));
  });
  const saveInline = form.handleSubmit(async (values) => {
    if (!selected) return;
    setInlineSaving(true);
    try {
      // 낙관적 잠금: 카드가 보여 준 행과 서버 행이 같을 때만 그 ETag 로 쓴다(운반물 카드와 같은 뜻).
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      await crud.update(selected.id, bodyOf(values), etag);
      setEditingFor(null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
      }
    } finally {
      setInlineSaving(false);
    }
  });

  /** 편집 중 격자 칸의 입력 — 라벨은 칸이 든다(셸이 입력 라벨을 보이지 않게 둔다). */
  const textEditor = (name: 'code' | 'location' | 'description', label: string) => (
    <Controller
      name={name}
      control={form.control}
      render={({ field }) => <TextField {...field} fullWidth label={label} />}
    />
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('organizations.detail.placeholderTitle'),
          description: t('organizations.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('organizations.title')}
            titleAdornment={<PageGuide page="organizations" />}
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
              <SearchField placeholder={t('organizations.filterPlaceholder')} onChange={onNameFilterChange} />
            }
            onAdd={canWrite ? openCreate : undefined}
            onDelete={canWrite ? (id) => void onDeleteRequested(String(id)) : undefined}
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.name}
              titleAdornment={
                !editing ? (
                  <Chip
                    label={t(`organizations.states.${stateKey(selected.state)}`)}
                    color={selected.state === 'Active' ? 'success' : 'default'}
                    variant={selected.state === 'Active' ? 'filled' : 'outlined'}
                  />
                ) : undefined
              }
              notice={
                // 비활성 = 새 데이터에 지정할 수 없다는 지금의 사유(시안 `inactiveBar` · 규칙 4).
                selected.state === 'Inactive' && !editing ? (
                  <Stack
                    direction="row"
                    spacing={1}
                    data-testid="organization-inactive-notice"
                    sx={{
                      alignItems: 'flex-start',
                      px: 2.5,
                      py: 1.25,
                      bgcolor: (theme) => alpha(theme.palette.warning.main, 0.12),
                      borderBottom: 1,
                      borderColor: (theme) => alpha(theme.palette.warning.main, 0.35),
                      color: 'probe.warningText',
                    }}
                  >
                    <ErrorOutline sx={{ fontSize: 16, mt: 0.25, flex: 'none' }} />
                    <Typography variant="body2">{t('organizations.inactiveNotice')}</Typography>
                  </Stack>
                ) : undefined
              }
              headerEditor={
                editing ? (
                  <Controller
                    name="name"
                    control={form.control}
                    render={({ field, fieldState }) => (
                      <TextField
                        {...field}
                        fullWidth
                        label={t('organizations.form.name')}
                        error={!!fieldState.error}
                        helperText={fieldState.error?.message}
                      />
                    )}
                  />
                ) : undefined
              }
              editing={editing}
              footer={
                editing ? (
                  <EditToggleBar onCancel={cancelEdit} onSave={() => void saveInline()} saving={inlineSaving} />
                ) : undefined
              }
              // 시안 `OrgMasterDetail` 부제 = 「코드 · 생성일 YYYY-MM-DD」.
              subtitle={[
                selected.code,
                `${t('organizations.columns.createdAt')} ${new Date(selected.created_at).toLocaleDateString(i18n.language)}`,
              ]
                .filter(Boolean)
                .join(' · ')}
              onEdit={canWrite ? startEdit : undefined}
              attributes={[
                {
                  label: t('organizations.columns.code'),
                  value: selected.code,
                  editor: editing ? textEditor('code', t('organizations.form.code')) : undefined,
                },
                {
                  label: t('organizations.columns.location'),
                  value: selected.location,
                  editor: editing ? textEditor('location', t('organizations.form.location')) : undefined,
                },
                // 상태는 편집 중에만 칸으로 선다(읽기는 제목 옆 칩) — 비활성 조직을 다시 살리는 자리다.
                editing
                  ? {
                      label: t('organizations.form.state'),
                      value: '',
                      editor: (
                        <Controller
                          name="state"
                          control={form.control}
                          render={({ field }) => (
                            <TextField {...field} select fullWidth label={t('organizations.form.state')}>
                              <MenuItem value="Active">{t('organizations.states.Active')}</MenuItem>
                              <MenuItem value="Inactive">{t('organizations.states.Inactive')}</MenuItem>
                            </TextField>
                          )}
                        />
                      ),
                    }
                  : {
                      label: t('organizations.columns.createdAt'),
                      value: new Date(selected.created_at).toLocaleDateString(i18n.language),
                    },
                // 설명은 한 줄이다(시안: "이 조직을 읽는 사람에게 필요한 한 줄") —
                // 옛 「메모」처럼 본문 절이 아니라 격자의 네 번째 칸.
                {
                  label: t('organizations.form.description'),
                  value: selected.description,
                  editor: editing ? textEditor('description', t('organizations.form.description')) : undefined,
                },
              ]}
            >

              {/* 인스턴스 tier 가 없는 조직에서 "이 라벨을 무엇이 달고 있나"가
                  상세 본문의 자리를 대신한다. 0 도 그대로 보여 준다 — 숨기면
                  "아직 없음"과 "못 셌다"가 같은 모양이 된다. */}
              <Stack spacing={1}>
                <Stack direction="row" justifyContent="space-between" alignItems="baseline">
                  <Typography variant="subtitle2">
                    {t('organizations.detail.dataTitle')}
                  </Typography>
                </Stack>
                {references.error ? (
                  <Alert severity="error" variant="outlined">
                    {t('organizations.detail.dataError')}
                  </Alert>
                ) : (
                  <Box
                    sx={{
                      display: 'grid',
                      gridTemplateColumns: 'repeat(auto-fit, minmax(150px, 1fr))',
                      gap: 1.5,
                    }}
                  >
                    {ORGANIZATION_ENTITIES.map((entity) => (
                      <Paper
                        key={entity}
                        variant="outlined"
                        component="button"
                        type="button"
                        // 문구가 아니라 엔티티 키로 잡는다 — 라벨은 번역마다
                        // 달라지고 SideNav 와도 겹친다(#109 `data-chip` 관용구).
                        data-org-stat={entity}
                        onClick={() =>
                          navigate(
                            `${ORGANIZATION_ENTITY_ROUTE[entity]}?organization=${selected.id}`,
                          )
                        }
                        sx={{
                          p: 1.5,
                          textAlign: 'left',
                          cursor: 'pointer',
                          font: 'inherit',
                          color: 'inherit',
                          bgcolor: 'background.default',
                          '&:hover': { borderColor: 'primary.main' },
                        }}
                      >
                        <Typography variant="h5" color="primary" fontWeight={700}>
                          {references.loading ? '—' : (references.counts.get(entity) ?? 0)}
                        </Typography>
                        <Stack direction="row" justifyContent="space-between" alignItems="center">
                          <Typography variant="caption" color="text.secondary">
                            {t(`organizations.entities.${entity}`)}
                          </Typography>
                          <ChevronRight fontSize="small" sx={{ color: 'probe.textFaint' }} />
                        </Stack>
                      </Paper>
                    ))}
                  </Box>
                )}
              </Stack>
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('organizations.form.createTitle')}
        editTitle={t('organizations.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('organizations.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        <Controller
          name="code"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              label={t('organizations.form.code')}
              helperText={t('organizations.form.codeHelper')}
              
            />
          )}
        />
        <Controller
          name="location"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              label={t('organizations.form.location')}
              helperText={t('organizations.form.locationHelper')}
            />
          )}
        />
        <Controller
          name="description"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              label={t('organizations.form.description')}
              helperText={t('organizations.form.descriptionHelper')}
            />
          )}
        />
        <Controller
          name="state"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} select label={t('organizations.form.state')}>
              <MenuItem value="Active">{t('organizations.states.Active')}</MenuItem>
              <MenuItem value="Inactive">{t('organizations.states.Inactive')}</MenuItem>
            </TextField>
          )}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />

      <OrganizationDeleteBlockedDialog
        organization={blocked?.row ?? null}
        references={blocked?.references ?? null}
        onClose={() => setBlocked(null)}
        onDeactivate={canWrite ? () => void onDeactivate() : undefined}
        deactivating={deactivating}
      />
    </Box>
  );
}
