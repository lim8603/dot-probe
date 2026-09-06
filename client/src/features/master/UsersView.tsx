import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, MenuItem, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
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
import { hasPermission, type Permission } from '../auth/rbac';
import { ROLE_LADDER, normalizeRole } from '../auth/authTypes';
import { useAppSelector } from '../../app/hooks';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';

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
 * 상세에 펼칠 권한 목록 — `rbac.ts` `Permission` 유니언의 전건, 화면 묶음 순서.
 *
 * 라벨 키를 `permission.replace(':', '_')` 로 만들지 않고 **리터럴로 병기**한다.
 * 두 가지 이유가 겹친다: ① i18next 는 `:` 를 네임스페이스 구분자로 읽어
 * `solution:read` 를 "solution 네임스페이스의 read" 로 해석한다 ② 문자열을
 * 계산해 넘기면 키 타입이 `string` 으로 넓어져 **타입체크가 오타를 못 잡는다**
 * (#109 가 같은 클래스를 적발). 리터럴이면 없는 키는 컴파일에서 걸린다.
 */
const PERMISSION_ROWS = [
  { permission: 'solution:read', labelKey: 'users.permissions.solution_read' },
  { permission: 'solution:write', labelKey: 'users.permissions.solution_write' },
  { permission: 'solution:operate', labelKey: 'users.permissions.solution_operate' },
  { permission: 'solution:promote', labelKey: 'users.permissions.solution_promote' },
  { permission: 'users:manage', labelKey: 'users.permissions.users_manage' },
  { permission: 'fleet:read', labelKey: 'users.permissions.fleet_read' },
  { permission: 'fleet:manualTask', labelKey: 'users.permissions.fleet_manualTask' },
  { permission: 'robot:read', labelKey: 'users.permissions.robot_read' },
  { permission: 'robot:manualControl', labelKey: 'users.permissions.robot_manualControl' },
  { permission: 'analysis:read', labelKey: 'users.permissions.analysis_read' },
] as const satisfies readonly { permission: Permission; labelKey: string }[];

/**
 * 선택한 사용자의 유효 권한 격자 (시안 `UserMasterDetail` 우측 본문).
 *
 * 서버는 역할 문자열만 준다 — 권한 자체는 클라 `ROLE_PERMISSIONS`(ui_spec
 * §7.1)가 SSOT 라 **파생으로 충분하다**. 이 화면이 그 매트릭스를 그대로 읽으
 * 므로, 역할이 실제로 무엇을 할 수 있는지 확인하려고 코드를 열 필요가 없다.
 */
function UserPermissionGrid({ role }: { role: string }) {
  const { t } = useTranslation('solution');
  const normalized = normalizeRole(role);
  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: '1fr', sm: 'repeat(2, 1fr)' },
        gap: 1.25,
      }}
    >
      {PERMISSION_ROWS.map(({ permission, labelKey }) => {
        const allowed = hasPermission(normalized, permission);
        return (
          <Stack
            key={permission}
            direction="row"
            alignItems="center"
            justifyContent="space-between"
            spacing={1}
            sx={{
              px: 1.75,
              py: 1.25,
              border: '1px solid',
              borderColor: 'divider',
              borderRadius: 1,
            }}
          >
            <Typography sx={{ fontSize: 13 }}>{t(labelKey)}</Typography>
            <Chip
              size="small"
              {...booleanStateChip(allowed)}
              label={t(allowed ? 'users.rbac.allowed' : 'users.rbac.denied')}
            />
          </Stack>
        );
      })}
    </Box>
  );
}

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
  const selfRole = useAppSelector((s) => s.auth.user?.role);
  /**
   * 서버 규칙(Master #189): 역할은 **자기 등급 이하**만 부여할 수 있고, 자기보다
   * 높은 역할을 가진 계정은 편집할 수 없다(개발자 등급은 개발자만). 사다리는
   * 앞이 높으므로 인덱스가 자기 것 이상이면 손이 닿는다.
   */
  const withinReach = useCallback(
    (role: string) => {
      if (!selfRole) return false;
      const index = ROLE_LADDER.indexOf(normalizeRole(role));
      return index >= ROLE_LADDER.indexOf(selfRole);
    },
    [selfRole],
  );
  const crud = useCrudResource<User, CreateUser | UpdateUser>('users', {
    filters: { state: 'Active' },
  });
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);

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
          // 조직은 스키마상 nullable 이지만 사용자에게는 **폼에서** 필수다
          // (ADR-030): 운영 정책이라 여기 있어야 하고, DB 제약으로 올리면
          // 조직 없는 모든 유입 경로가 sentinel 조직을 만들어 내게 된다.
          organization_id: z.string().min(1, t('users.validation.organizationRequired')),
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
    () => ({ username: '', role: 'Operator', password: '', organization_id: '' }),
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
              organization_id: data.organization_id ?? '',
            }
          : emptyForm,
      );
    },
    [form, emptyForm],
  );
  const edit = useCrudEditDialog<User, CreateUser | UpdateUser>(crud, resetForm);
  const grid = useCrudGridModels(crud);
  const isEdit = edit.dialog === 'edit';
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);

  // 필터 단일 소스 = crud.query.filters. 셀렉트 값은 여기서 읽고, 변경은
  // 병합 패치(crud.patchFilter)로 반영한다 — 디바운스 콜백의 stale 클로저가
  // 다른 필터를 되돌리는 문제가 원천 차단된다.
  const { patchFilter } = crud;
  const onUsernameFilterChange = useDebouncedCallback((value: string) =>
    patchFilter('username', value),
  );

  // 좌 452 px — 사용자를 고르는 데 필요한 것만. 등록일은 상세 속성으로 옮겼다.
  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'username', headerName: t('users.columns.username'), flex: 1, minWidth: 140 },
      {
        field: 'role',
        headerName: t('users.columns.role'),
        width: 110,
        renderCell: (params) => (
          <Chip
            size="small"
            variant="outlined"
            label={t(`users.roles.${String(params.value)}`, { defaultValue: String(params.value) })}
          />
        ),
      },
      {
        field: 'state',
        headerName: t('users.columns.state'),
        width: 100,
        renderCell: (params) => (
          <Chip
            size="small"
            color={params.value === 'Active' ? 'success' : 'default'}
            variant={params.value === 'Active' ? 'filled' : 'outlined'}
            label={t(`users.states.${params.value}`, { defaultValue: String(params.value) })}
          />
        ),
      },
    ],
    [t],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: CreateUser | UpdateUser = isEdit
      ? // 편집: 비밀번호 빈칸 = 유지(필드 생략), 입력 = 교체 (UpdateUser).
        {
          username: values.username.trim(),
          role: values.role,
          organization_id: values.organization_id,
          ...(values.password ? { password: values.password } : {}),
        }
      : {
          username: values.username.trim(),
          password: values.password,
          role: values.role,
          organization_id: values.organization_id,
        };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('users.detail.placeholderTitle'),
          description: t('users.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('users.title')}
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
                  placeholder={t('users.filterPlaceholder')}
                  onChange={(e) => onUsernameFilterChange(e.target.value.trim())}
                />
                <TextField
                  size="small"
                  select
                  value={crud.query.filters.role ?? ''}
                  label={t('users.columns.role')}
                  sx={{ minWidth: 120 }}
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
                  sx={{ minWidth: 110 }}
                  onChange={(e) => patchFilter('state', e.target.value)}
                >
                  <MenuItem value="Active">{t('users.states.Active')}</MenuItem>
                  <MenuItem value="Deleted">{t('users.states.Deleted')}</MenuItem>
                  <MenuItem value="">{t('users.filter.all')}</MenuItem>
                </TextField>
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canManage ? edit.openCreate : undefined}
            onEdit={canManage ? (id) => void edit.openEdit(id) : undefined}
            onDelete={canManage ? (id) => void edit.openDelete(id) : undefined}
            editableRow={(row) => row.state !== 'Deleted' && withinReach(row.role)}
            deletableRow={(row) => row.id !== selfId && row.state !== 'Deleted'}
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.username}
              titleAdornment={
                <Chip
                  size="small"
                  color={selected.state === 'Active' ? 'success' : 'default'}
                  variant={selected.state === 'Active' ? 'filled' : 'outlined'}
                  label={t(`users.states.${selected.state}`, { defaultValue: selected.state })}
                />
              }
              subtitle={t(`users.roles.${selected.role}`, { defaultValue: selected.role })}
              onEdit={
                canManage && selected.state !== 'Deleted' && withinReach(selected.role)
                  ? () => void edit.openEdit(selected.id)
                  : undefined
              }
              attributes={[
                {
                  label: t('users.columns.role'),
                  value: t(`users.roles.${selected.role}`, { defaultValue: selected.role }),
                },
                {
                  label: t('users.columns.state'),
                  value: t(`users.states.${selected.state}`, { defaultValue: selected.state }),
                },
                {
                  label: t('organizations.field.label'),
                  value: orgLabel(selected.organization_id),
                },
                {
                  label: t('users.columns.createdAt'),
                  value: new Date(selected.created_at).toLocaleDateString(i18n.language),
                },
                {
                  label: t('users.detail.updatedAt'),
                  value: new Date(selected.updated_at).toLocaleDateString(i18n.language),
                },
                {
                  label: t('users.detail.failedLogins'),
                  value: String(selected.failed_login_count),
                },
                {
                  label: t('users.detail.lockedUntil'),
                  // 잠금은 실패 누적으로 서버가 거는 것이라 대개 비어 있다 —
                  // 빈칸이 아니라 "잠금 없음"이라고 말해야 값이 없는 것인지
                  // 못 읽은 것인지 헷갈리지 않는다.
                  value: selected.locked_until
                    ? new Date(selected.locked_until).toLocaleString(i18n.language)
                    : t('users.detail.notLocked'),
                },
                // 시안에 있으나 계약에 없는 자리 (#113, 이월 A8). 빼지 않고
                // `*` 로 표시해 둔다 — 왜 없는지를 화면이 말해야 다음 사람이
                // 다시 조사하지 않는다. 비밀번호 리셋은 필드가 아니라 액션이라
                // 이 격자의 대상이 아니다.
                { label: t('users.detail.displayName'), value: null, pending: true },
                { label: t('users.detail.email'), value: null, pending: true },
                { label: t('users.detail.lastLogin'), value: null, pending: true },
              ]}
            >
              <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                {t('users.rbac.title')}
              </Typography>
              <UserPermissionGrid key={selected.id} role={selected.role} />
              <Typography
                variant="caption"
                color="text.disabled"
                sx={{ display: 'block', mt: 1.5 }}
              >
                {t('users.rbac.caption')}
              </Typography>
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('users.form.createTitle')}
        editTitle={t('users.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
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
            <TextField
              {...field}
              select
              label={t('users.form.role')}
              required
              helperText={t('users.form.roleReachHelp')}
            >
              {ROLES.map((role) => (
                <MenuItem key={role} value={role} disabled={!withinReach(role)}>
                  {t(`users.roles.${role}`)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="organization_id"
          control={form.control}
          render={({ field, fieldState }) => (
            <OrganizationSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(value) => field.onChange(value ?? '')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
            />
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
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} targetName={(row) => row.username} />
    </Box>
  );
}
