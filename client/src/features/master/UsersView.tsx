import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, MenuItem, TextField } from '@mui/material';
import type { GridColDef, GridSortModel } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { usePermission } from '../auth/usePermission';
import { useAppSelector } from '../../app/hooks';
import { type components } from '../../api/types';

type User = components['schemas']['User'];
type CreateUser = components['schemas']['CreateUser'];
type UpdateUser = components['schemas']['UpdateUser'];

/** 서버 역할 값 (auth ROLES — requirement_spec SOL-USR-007). */
const ROLES = ['Developer', 'Administrator', 'Manager', 'Operator'] as const;

/** 서버와 동일한 예약 사용자명(대소문자 무시) — 사전 검증으로 UX 를 좁힌다. */
const RESERVED_USERNAMES = ['admin', 'administrator', 'developer', 'manager', 'operator'];

/** 서버 비밀번호 정책 (auth::validate_password — 둘 다 바이트 단위). */
const MIN_PASSWORD_LEN = 8;
const MAX_PASSWORD_BYTES = 72;

/**
 * 사용자 기준정보 뷰 (TASK-058B, ui_spec §3.1.1 Pattern A).
 *
 * 공통 프레임 2번째 소비자 — `useCrudResource` + `useCrudEditDialog` 계약 검증.
 * 사용자 특이사항:
 * - 쓰기 게이팅 = `users:manage`(IA-Q1) — 서버 `require_user_admin` 과 1:1.
 * - 생성(비밀번호 필수)과 편집(비밀번호 빈칸 = 유지, 입력 = 교체)의 DTO 분리.
 * - 논리삭제(BR-SOL-05): 기본 필터 `state=Active`, 상태 셀렉터로 삭제분 조회.
 *   삭제된 행은 서버가 수정 불가(404)라 편집/삭제 아이콘을 모두 비활성한다.
 * - 자기 계정은 삭제 불가(행 아이콘 비활성) — 서버엔 아직 가드가 없어 클라가 막는다.
 * - 예약 사용자명(admin·역할명)은 서버 422 이전에 폼에서 사전 검증한다.
 *   자기 이름 유지 예외는 서버와 동일하게 **정확 일치**만 허용한다.
 */
export default function UsersView() {
  const { t, i18n } = useTranslation('solution');
  const canManage = usePermission('users:manage');
  const selfId = useAppSelector((s) => s.auth.user?.id);
  const crud = useCrudResource<User, CreateUser | UpdateUser>('users', {
    filters: { state: 'Active' },
  });

  // 폼 모드/원래 사용자명 — 스키마의 모드별 규칙(비밀번호 필수 여부, 예약명
  // 예외)이 참조한다. resetForm(다이얼로그 진입)에서만 갱신되는 단일 상태.
  const [formCtx, setFormCtx] = useState<{
    mode: 'create' | 'edit';
    originalUsername: string | null;
  }>({ mode: 'create', originalUsername: null });

  const formSchema = useMemo(
    () =>
      z
        .object({
          username: z.string().trim().min(1, t('users.validation.usernameRequired')),
          role: z.enum(ROLES),
          password: z.string(),
        })
        .superRefine((values, ctx) => {
          const { mode, originalUsername } = formCtx;
          const name = values.username.trim();
          // 서버와 동일: 예약명은 기존 이름의 정확 일치 유지만 허용.
          const keepsOwnName = mode === 'edit' && name === originalUsername;
          if (RESERVED_USERNAMES.includes(name.toLowerCase()) && !keepsOwnName) {
            ctx.addIssue({
              code: 'custom',
              path: ['username'],
              message: t('users.validation.usernameReserved'),
            });
          }
          if (mode === 'create' && values.password.length === 0) {
            ctx.addIssue({
              code: 'custom',
              path: ['password'],
              message: t('users.validation.passwordRequired'),
            });
          }
          // 서버 정책과 같은 단위(바이트)로 판정한다.
          const passwordBytes = new TextEncoder().encode(values.password).length;
          if (values.password.length > 0 && passwordBytes < MIN_PASSWORD_LEN) {
            ctx.addIssue({
              code: 'custom',
              path: ['password'],
              message: t('users.validation.passwordMin', { min: MIN_PASSWORD_LEN }),
            });
          }
          if (passwordBytes > MAX_PASSWORD_BYTES) {
            ctx.addIssue({
              code: 'custom',
              path: ['password'],
              message: t('users.validation.passwordMax', { max: MAX_PASSWORD_BYTES }),
            });
          }
        }),
    [t, formCtx],
  );
  type FormValues = z.infer<typeof formSchema>;
  const emptyForm = useMemo<FormValues>(
    () => ({ username: '', role: 'Operator', password: '' }),
    [],
  );

  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: emptyForm,
  });

  const resetForm = useCallback(
    (data: User | null) => {
      setFormCtx({
        mode: data ? 'edit' : 'create',
        originalUsername: data?.username ?? null,
      });
      form.reset(
        data
          ? {
              username: data.username,
              role: (ROLES as readonly string[]).includes(data.role)
                ? (data.role as FormValues['role'])
                : 'Operator',
              password: '',
            }
          : emptyForm,
      );
    },
    [form, emptyForm],
  );
  const edit = useCrudEditDialog<User, CreateUser | UpdateUser>(crud, resetForm);
  const isEdit = edit.dialog === 'edit';

  // 필터 단일 소스 = crud.query.filters. 셀렉트 값은 여기서 읽고, 변경은
  // 함수형 패치로 병합한다 — 디바운스 콜백의 stale 클로저가 다른 필터를
  // 되돌리는 문제가 원천 차단된다.
  const { setFilters } = crud;
  const patchFilter = useCallback(
    (key: string, value: string) => {
      setFilters((prev) => {
        const next = { ...prev };
        if (value) next[key] = value;
        else delete next[key];
        return next;
      });
    },
    [setFilters],
  );
  const filterDebounce = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(filterDebounce.current), []);

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'username', headerName: t('users.columns.username'), flex: 1, minWidth: 160 },
      {
        field: 'role',
        headerName: t('users.columns.role'),
        width: 150,
        valueFormatter: (value: string) => t(`users.roles.${value}`, { defaultValue: value }),
      },
      {
        field: 'state',
        headerName: t('users.columns.state'),
        width: 120,
        renderCell: (params) => (
          <Chip
            size="small"
            color={params.value === 'Active' ? 'success' : 'default'}
            variant={params.value === 'Active' ? 'filled' : 'outlined'}
            label={t(`users.states.${params.value}`, { defaultValue: String(params.value) })}
          />
        ),
      },
      {
        field: 'created_at',
        headerName: t('users.columns.createdAt'),
        width: 180,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  const sortModel: GridSortModel = useMemo(
    () =>
      crud.query.sort
        ? [
            {
              field: crud.query.sort.split(':')[0],
              sort: crud.query.sort.endsWith(':desc') ? 'desc' : 'asc',
            },
          ]
        : [],
    [crud.query.sort],
  );
  const paginationModel = useMemo(
    () => ({ page: crud.query.page, pageSize: crud.query.pageSize }),
    [crud.query.page, crud.query.pageSize],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: CreateUser | UpdateUser = isEdit
      ? // 편집: 비밀번호 빈칸 = 유지(필드 생략), 입력 = 교체 (UpdateUser).
        {
          username: values.username.trim(),
          role: values.role,
          ...(values.password ? { password: values.password } : {}),
        }
      : { username: values.username.trim(), password: values.password, role: values.role };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('users.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        paginationModel={paginationModel}
        onPaginationModelChange={(model) => {
          if (model.pageSize !== crud.query.pageSize) crud.setPageSize(model.pageSize);
          else crud.setPage(model.page);
        }}
        sortModel={sortModel}
        onSortModelChange={(model) =>
          crud.setSort(model[0] ? `${model[0].field}:${model[0].sort ?? 'asc'}` : undefined)
        }
        toolbarSlot={
          <>
            <TextField
              size="small"
              placeholder={t('users.filterPlaceholder')}
              onChange={(e) => {
                clearTimeout(filterDebounce.current);
                const value = e.target.value.trim();
                filterDebounce.current = setTimeout(() => patchFilter('username', value), 300);
              }}
            />
            <TextField
              size="small"
              select
              value={crud.query.filters.role ?? ''}
              label={t('users.columns.role')}
              sx={{ minWidth: 140 }}
              onChange={(e) => patchFilter('role', e.target.value)}
            >
              <MenuItem value="">{t('users.filter.all')}</MenuItem>
              {ROLES.map((role) => (
                <MenuItem key={role} value={role}>
                  {t(`users.roles.${role}`)}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              size="small"
              select
              value={crud.query.filters.state ?? ''}
              label={t('users.columns.state')}
              sx={{ minWidth: 120 }}
              onChange={(e) => patchFilter('state', e.target.value)}
            >
              <MenuItem value="Active">{t('users.states.Active')}</MenuItem>
              <MenuItem value="Deleted">{t('users.states.Deleted')}</MenuItem>
              <MenuItem value="">{t('users.filter.all')}</MenuItem>
            </TextField>
          </>
        }
        onAdd={canManage ? edit.openCreate : undefined}
        onEdit={canManage ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canManage ? (id) => void edit.openDelete(id) : undefined}
        editableRow={(row) => row.state !== 'Deleted'}
        deletableRow={(row) => row.id !== selfId && row.state !== 'Deleted'}
      />

      <CrudFormDialog
        open={edit.dialog !== 'closed'}
        title={isEdit ? t('users.form.editTitle') : t('users.form.createTitle')}
        onSubmit={(e) => void onSubmit(e)}
        onClose={edit.closeDialog}
        saving={edit.saving}
        conflict={edit.conflict}
        onReload={() => void edit.reloadConflicted()}
        footerCaption={
          isEdit && edit.editing
            ? t('users.form.lastEdited', {
                when: new Date(edit.editing.updatedAt).toLocaleString(i18n.language),
              })
            : undefined
        }
      >
        <Controller
          name="username"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('users.form.username')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('users.form.usernameHelp')}
              autoFocus
              slotProps={{ input: { autoComplete: 'off' } }}
            />
          )}
        />
        <Controller
          name="role"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} select label={t('users.form.role')} required>
              {ROLES.map((role) => (
                <MenuItem key={role} value={role}>
                  {t(`users.roles.${role}`)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="password"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              type="password"
              label={t('users.form.password')}
              required={!isEdit}
              error={!!fieldState.error}
              helperText={
                fieldState.error?.message ??
                (isEdit
                  ? t('users.form.passwordEditHelp')
                  : t('users.form.passwordHelp', { min: MIN_PASSWORD_LEN }))
              }
              slotProps={{ input: { autoComplete: 'new-password' } }}
            />
          )}
        />
      </CrudFormDialog>

      <ConfirmDeleteDialog
        open={edit.deleting !== null}
        targetName={edit.deleting?.row.username ?? ''}
        onConfirm={() => void edit.confirmDelete()}
        onClose={edit.closeDelete}
        deleting={edit.removing}
      />
    </Box>
  );
}
