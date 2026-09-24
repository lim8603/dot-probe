import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Box,
  Button,
  Chip,
  FormLabel,
  MenuItem,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { alpha } from '@mui/material/styles';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import EditToggleBar from '../../components/master/EditToggleBar';
import { Lock as LockIcon, LockOpen as LockOpenIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import { formatDate, formatDateTime } from '../../lib/dateFormat';
import { apiClient } from '../../api/client';
import { ApiError, type Paged } from '../../api/types';
import { notificationEnqueued } from '../ui/uiSlice';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { hasPermission, type Permission } from '../auth/rbac';
import { ROLE_LADDER, normalizeRole, type Role } from '../auth/authTypes';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';
import { FilterSelect, SearchField } from '../../components/master/FilterField';

type User = components['schemas']['User'];
type CreateUser = components['schemas']['CreateUser'];
type UpdateUser = components['schemas']['UpdateUser'];
type UserActivity = components['schemas']['UserActivity'];

/** 서버 역할 값 (auth ROLES — requirement_spec SOL-USR-007). */
const ROLES = ['Developer', 'Administrator', 'Manager', 'Operator'] as const;

/** 서버와 동일한 예약 사용자명(대소문자 무시) — 사전 검증으로 UX 를 좁힌다. */
const RESERVED_USERNAMES = ['admin', 'administrator', 'developer', 'manager', 'operator'];

/** 서버 비밀번호 정책 (auth::validate_password — 둘 다 바이트 단위). */
const MIN_PASSWORD_LEN = 8;
const MAX_PASSWORD_BYTES = 72;

/** 이력 구분 — 서버 `ACTIVITY_KINDS`(`?kind=`)와 같은 어휘. `all` 은 필터 없음. */
const ACTIVITY_KINDS = ['all', 'login', 'action', 'permission'] as const;
type ActivityKind = (typeof ACTIVITY_KINDS)[number];
const ACTIVITY_PAGE = 20;

/**
 * 잠김 판정. 관리자 잠금(`PUT /users/{id}/lock`)은 서버가 far-future 센티널
 * (chrono `MAX_UTC`)을 쓰는데 JS `Date` 범위 밖이라 `NaN` 으로 온다 — 파싱
 * 실패를 "잠금 아님"으로 읽으면 무기한 잠금이 활성으로 보인다.
 */
function isLocked(user: User): boolean {
  if (!user.locked_until) return false;
  const until = new Date(user.locked_until).getTime();
  return Number.isNaN(until) || until > Date.now();
}

/** 관리자 잠금(무기한)인가 — 해제 시각을 날짜로 보일 수 없는 경우. */
function isIndefiniteLock(user: User): boolean {
  return !!user.locked_until && Number.isNaN(new Date(user.locked_until).getTime());
}

/**
 * 상세에 펼칠 권한 — `rbac.ts` `Permission` 유니언의 **전건**(`satisfies Record` 라 하나라도
 * 빠지면 컴파일이 막는다), 화면 묶음 순서.
 *
 * 라벨 키를 `permission.replace(':', '_')` 로 만들지 않고 **리터럴로 병기**한다.
 * 두 가지 이유가 겹친다: ① i18next 는 `:` 를 네임스페이스 구분자로 읽어
 * `solution:read` 를 "solution 네임스페이스의 read" 로 해석한다 ② 문자열을
 * 계산해 넘기면 키 타입이 `string` 으로 넓어져 **타입체크가 오타를 못 잡는다**
 * (#109 가 같은 클래스를 적발). 리터럴이면 없는 키는 컴파일에서 걸린다.
 */
const PERMISSION_LABEL_KEYS = {
  'solution:read': 'users.permissions.solution_read',
  'solution:write': 'users.permissions.solution_write',
  'solution:operate': 'users.permissions.solution_operate',
  'solution:promote': 'users.permissions.solution_promote',
  'solution:package:register': 'users.permissions.solution_package_register',
  'solution:forceStop': 'users.permissions.solution_forceStop',
  'users:manage': 'users.permissions.users_manage',
  'settings:write': 'users.permissions.settings_write',
  'fleet:read': 'users.permissions.fleet_read',
  'fleet:manualTask': 'users.permissions.fleet_manualTask',
  'fleet:override': 'users.permissions.fleet_override',
  'fleet:configRetention': 'users.permissions.fleet_configRetention',
  'robot:read': 'users.permissions.robot_read',
  'robot:manualControl': 'users.permissions.robot_manualControl',
  'analysis:read': 'users.permissions.analysis_read',
  'simulation:read': 'users.permissions.simulation_read',
} as const satisfies Record<Permission, string>;
const PERMISSION_ROWS = Object.keys(PERMISSION_LABEL_KEYS) as Permission[];

/** 열 = 사다리 오름차순(오퍼레이터 → 개발자) — 위 역할 ⊃ 아래 역할이 표 모양으로 보인다(시안 `UserMasterDetail`). */
const ROLE_COLUMNS: readonly Role[] = [...ROLE_LADDER].reverse();
/** 역할 칩도 표의 열 순서로 선다 — 서버 표기로 옮긴 것. */
const ROLE_CHIP_ORDER = ROLE_COLUMNS.map((column) => ROLES.find((role) => normalizeRole(role) === column)!);
/** 역할 라벨 키 — 서버 표기(`Operator`)를 쓰는 `users.roles.*` 를 리터럴로 병기한다(계산한 키는 타입이 넓어진다). */
const ROLE_LABEL_KEYS = {
  developer: 'users.roles.Developer',
  administrator: 'users.roles.Administrator',
  manager: 'users.roles.Manager',
  operator: 'users.roles.Operator',
} as const satisfies Record<Role, string>;
const MATRIX_COLUMNS = 'minmax(180px, 1.6fr) repeat(4, minmax(0, 1fr))';
const mineBg = (th: { palette: { primary: { main: string } } }) => alpha(th.palette.primary.main, 0.06);

/**
 * 선택한 사용자의 권한 행렬 — 권한 행 × 역할 열 **한 표**(🧭 기준정보 UX 통일 · 시안 `UserMasterDetail`).
 *
 * 서버는 역할 문자열만 준다 — 권한 자체는 클라 `MINIMUM_ROLE`(`rbac.ts`)이 SSOT 라 **파생으로
 * 충분하다**. 이 사용자의 역할 열만 바탕을 강조하고 「이 사용자」 배지를 단다 · 허용 = 「허용」
 * 글자 · 아니면 「—」(색만으로 말하지 않는다 · 규칙 19).
 */
function UserPermissionMatrix({ role }: { role: string }) {
  const { t } = useTranslation('solution');
  const mine = normalizeRole(role);
  const cell = { display: 'flex', alignItems: 'center', justifyContent: 'center', alignSelf: 'stretch' } as const;
  return (
    <Box
      sx={{ border: '1px solid', borderColor: 'divider', borderRadius: 2, overflow: 'hidden' }}
      data-testid="user-permission-matrix"
    >
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: MATRIX_COLUMNS,
          px: 1.75,
          bgcolor: 'action.hover',
          borderBottom: '1px solid',
          borderColor: 'divider',
          fontSize: fs.tableHead,
          fontWeight: 700,
          textTransform: 'uppercase',
          letterSpacing: '.03em',
          color: 'probe.textFaint',
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', py: 1 }}>{t('users.rbac.permission')}</Box>
        {ROLE_COLUMNS.map((column) => {
          const isMine = column === mine;
          return (
            <Box
              key={column}
              sx={{
                ...cell,
                flexDirection: 'column',
                gap: 0.5,
                py: 1,
                px: 0.75,
                color: isMine ? 'primary.main' : 'probe.textFaint',
                bgcolor: isMine ? mineBg : 'transparent',
              }}
            >
              <span>{t(ROLE_LABEL_KEYS[column])}</span>
              {isMine && (
                <Chip
                  color="primary"
                  label={t('users.rbac.thisUser')}
                  sx={{ height: 16, fontSize: fs.micro, fontWeight: 700, '& .MuiChip-label': { px: 0.75 } }}
                />
              )}
            </Box>
          );
        })}
      </Box>
      {PERMISSION_ROWS.map((permission) => (
        <Box
          key={permission}
          sx={{
            display: 'grid',
            gridTemplateColumns: MATRIX_COLUMNS,
            alignItems: 'center',
            px: 1.75,
            minHeight: 40,
            borderBottom: '1px solid',
            borderColor: 'divider',
            '&:last-of-type': { borderBottom: 0 },
          }}
        >
          <Typography sx={{ fontSize: fs.body, py: 1.25 }}>{t(PERMISSION_LABEL_KEYS[permission])}</Typography>
          {ROLE_COLUMNS.map((column) => {
            const allowed = hasPermission(column, permission);
            const isMine = column === mine;
            return (
              <Box key={column} sx={{ ...cell, bgcolor: isMine ? mineBg : 'transparent' }}>
                {allowed ? (
                  <Box
                    component="span"
                    sx={
                      isMine
                        ? {
                            display: 'inline-flex',
                            alignItems: 'center',
                            height: 20,
                            px: 1,
                            borderRadius: 1,
                            fontSize: fs.help,
                            fontWeight: 600,
                            color: 'success.main',
                            bgcolor: (th) => alpha(th.palette.success.main, 0.1),
                          }
                        : { fontSize: fs.help, fontWeight: 600, color: 'text.secondary' }
                    }
                  >
                    {t('users.rbac.allowed')}
                  </Box>
                ) : (
                  <Box
                    component="span"
                    aria-label={t('users.rbac.denied')}
                    sx={{ fontSize: fs.caption, fontWeight: 600, color: 'probe.textFaint' }}
                  >
                    —
                  </Box>
                )}
              </Box>
            );
          })}
        </Box>
      ))}
    </Box>
  );
}

/**
 * 역할 = 칩 한 줄(시안 `UserMasterDetail` #189 답 1). 보는 사람보다 높은 칩은 점선 +
 * 글자 「잠김」 — 색만으로 말하지 않는다. 잠긴 칩이 하나라도 있으면 아래 한 줄이 누구로
 * 로그인했는지 말한다. 추가 다이얼로그와 카드 인라인 편집(S9)이 같은 조각을 쓴다.
 */
function RoleChips({
  value,
  onChange,
  withinReach,
  selfRoleLabel,
  dense = false,
}: {
  value: string;
  onChange: (role: (typeof ROLES)[number]) => void;
  withinReach: (role: string) => boolean;
  selfRoleLabel: string;
  /** 카드 속성 칸 안 — 라벨 없이 칩 줄만. */
  dense?: boolean;
}) {
  const { t } = useTranslation('solution');
  return (
    <Box>
      {!dense && (
        <FormLabel required component="div" sx={{ typography: 'subtitle2', mb: 0.75 }}>
          {t('users.form.role')}
        </FormLabel>
      )}
      <Stack
        direction="row"
        role="radiogroup"
        aria-label={t('users.form.role')}
        sx={{ flexWrap: 'wrap', gap: 0.75, mt: dense ? 0 : 0.5 }}
      >
        {ROLE_CHIP_ORDER.map((role) => {
          const locked = !withinReach(role);
          const active = value === role;
          return (
            <Chip
              key={role}
              size={dense ? 'small' : 'medium'}
              role="radio"
              aria-checked={active}
              aria-disabled={locked}
              clickable={!locked}
              disabled={locked}
              color={active ? 'primary' : 'default'}
              variant={active ? 'filled' : 'outlined'}
              onClick={locked ? undefined : () => onChange(role)}
              title={locked ? t('users.form.roleReachHelp') : undefined}
              sx={locked ? { borderStyle: 'dashed' } : undefined}
              label={
                <>
                  {t(`users.roles.${role}`)}
                  {locked && (
                    <Box component="span" sx={{ ml: 0.75, fontSize: fs.badge, fontWeight: 700 }}>
                      {t('users.form.roleLocked')}
                    </Box>
                  )}
                </>
              }
            />
          );
        })}
      </Stack>
      {!dense && ROLES.some((role) => !withinReach(role)) && (
        <Typography variant="caption" sx={{ display: 'block', mt: 0.75, fontWeight: 600, color: 'probe.textFaint' }}>
          {t('users.form.roleLockNote', { role: selfRoleLabel })}
        </Typography>
      )}
    </Box>
  );
}

/**
 * 감사 행의 부가 정보를 한 줄로 — 알려진 키만 골라 잇는다. JSON 을 통째로
 * 보이면 표가 무너지고, 아무것도 안 보이면 「역할 변경」이 무엇으로 바뀌었는지
 * 알 수 없다.
 */
function detailSummary(detail: unknown): string {
  if (!detail || typeof detail !== 'object') return '';
  const d = detail as Record<string, unknown>;
  const parts: string[] = [];
  for (const key of ['username', 'name', 'role', 'previous_role', 'reason', 'locked']) {
    const v = d[key];
    if (v !== undefined && v !== null && v !== '') parts.push(`${key}=${String(v)}`);
  }
  return parts.join(' · ');
}

/**
 * 「사용자 이력」 절 (시안 `UserMasterDetail` · TASK-176 ⑤) — 이 계정이 한 일,
 * 최신순. 구분 칩(전체 · 로그인 · 조작 · 권한)은 서버 `?kind=` 에 그대로 실린다.
 * 페이지는 「더 보기」로 잇는다 — 이력은 훑는 것이지 넘기는 것이 아니다.
 */
function UserActivityPanel({ userId }: { userId: string }) {
  const { t } = useTranslation('solution');
  const [kind, setKind] = useState<ActivityKind>('all');
  const [rows, setRows] = useState<UserActivity[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(0);
  // 로딩 = "요청한 키"와 "마지막으로 채운 키"가 다른 동안. effect 안에서 동기로
  // setState 하지 않고(react-hooks 규칙) 응답 콜백에서만 완료 키를 적는다.
  // 사용자가 바뀌면 부모가 key 로 이 절을 다시 만들므로 여기서 초기화하지 않는다.
  const requestKey = `${kind}:${page}`;
  const [loadedKey, setLoadedKey] = useState<string | null>(null);
  const loading = loadedKey !== requestKey;
  const selectKind = (next: ActivityKind) => {
    setKind(next);
    setRows([]);
    setPage(0);
  };

  useEffect(() => {
    let cancelled = false;
    const qs = `page=${page}&page_size=${ACTIVITY_PAGE}` + (kind === 'all' ? '' : `&kind=${kind}`);
    apiClient
      .get<Paged<UserActivity>>(`/users/${userId}/activities?${qs}`)
      .then((paged) => {
        if (cancelled) return;
        setTotal(paged.total);
        setRows((prev) => (page === 0 ? paged.items : [...prev, ...paged.items]));
      })
      .catch(() => {
        if (!cancelled) setTotal(0);
      })
      .finally(() => {
        if (!cancelled) setLoadedKey(requestKey);
      });
    return () => {
      cancelled = true;
    };
  }, [userId, kind, page, requestKey]);

  const actionLabel = (action: string) =>
    // i18next 는 `.` 을 키 구분자로 읽으므로 `auth.login` 은 `auth_login` 으로 찾는다.
    t(`users.activity.actions.${action.replace(/\./g, '_')}`, { defaultValue: action });
  const failed = (row: UserActivity) => row.action.endsWith('_failed');

  return (
    <Box data-testid="user-activity" sx={{ mt: 2.5 }}>
      <Stack direction="row" alignItems="center" justifyContent="space-between" sx={{ mb: 1 }}>
        <Typography variant="subtitle2">{t('users.activity.title')}</Typography>
        <Stack direction="row" spacing={0.75} role="group" aria-label={t('users.activity.title')}>
          {ACTIVITY_KINDS.map((k) => (
            <Chip
              key={k}
              clickable
              variant={kind === k ? 'filled' : 'outlined'}
              color={kind === k ? 'primary' : 'default'}
              label={t(`users.activity.kinds.${k}`)}
              onClick={() => selectKind(k)}
              aria-pressed={kind === k}
            />
          ))}
        </Stack>
      </Stack>
      <Box sx={{ overflowX: 'auto', border: '1px solid', borderColor: 'divider', borderRadius: 1 }}>
        <Table aria-label={t('users.activity.title')}>
          <TableHead>
            <TableRow>
              <TableCell>{t('users.activity.columns.time')}</TableCell>
              <TableCell>{t('users.activity.columns.kind')}</TableCell>
              <TableCell>{t('users.activity.columns.action')}</TableCell>
              <TableCell>{t('users.activity.columns.target')}</TableCell>
              <TableCell align="right">{t('users.activity.columns.result')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((row) => (
              <TableRow key={row.id}>
                <TableCell sx={{ whiteSpace: 'nowrap' }}>
                  {formatDateTime(row.created_at)}
                </TableCell>
                <TableCell>
                  <Chip
                    variant="outlined"
                    color={row.kind === 'login' ? 'primary' : row.kind === 'permission' ? 'error' : 'default'}
                    label={t(`users.activity.kinds.${row.kind}`, { defaultValue: row.kind })}
                  />
                </TableCell>
                <TableCell>{actionLabel(row.action)}</TableCell>
                <TableCell sx={{ color: 'text.secondary' }}>
                  {t(`users.activity.targets.${row.target_type}`, { defaultValue: row.target_type })}
                  {row.target_id ? ` · ${row.target_id.slice(0, 8)}` : ''}
                  {detailSummary(row.detail) ? ` · ${detailSummary(row.detail)}` : ''}
                </TableCell>
                <TableCell
                  align="right"
                  sx={{ fontWeight: 600, color: failed(row) ? 'error.main' : 'success.main' }}
                >
                  {t(failed(row) ? 'users.activity.results.failed' : 'users.activity.results.ok')}
                </TableCell>
              </TableRow>
            ))}
            {!loading && rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={5} sx={{ color: 'probe.textFaint', textAlign: 'center', py: 2.5 }}>
                  {t('users.activity.empty')}
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Box>
      {rows.length < total && (
        <Button sx={{ mt: 1 }} disabled={loading} onClick={() => setPage((p) => p + 1)}>
          {t('users.activity.more', { shown: rows.length, total })}
        </Button>
      )}
    </Box>
  );
}

/**
 * 「비밀번호 변경」 다이얼로그 (시안 · TASK-176 ⑤) — 관리자가 새 비밀번호를
 * 정한다. 리셋 메일은 없다(현장은 인트라넷 · Master 2차 2.4). 정책은 생성 폼과
 * 같은 단위(바이트)로 판정한다.
 */
function PasswordDialog({
  user,
  onClose,
  onDone,
}: {
  user: User | null;
  onClose: () => void;
  onDone: () => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const schema = useMemo(
    () =>
      z
        .object({ password: z.string(), confirm: z.string() })
        .superRefine((values, ctx) => {
          const bytes = new TextEncoder().encode(values.password).length;
          if (bytes < MIN_PASSWORD_LEN) {
            ctx.addIssue({
              code: 'custom',
              path: ['password'],
              message: t('users.validation.passwordMin', { min: MIN_PASSWORD_LEN }),
            });
          }
          if (bytes > MAX_PASSWORD_BYTES) {
            ctx.addIssue({
              code: 'custom',
              path: ['password'],
              message: t('users.validation.passwordMax', { max: MAX_PASSWORD_BYTES }),
            });
          }
          if (values.confirm !== values.password) {
            ctx.addIssue({ code: 'custom', path: ['confirm'], message: t('users.password.mismatch') });
          }
        }),
    [t],
  );
  type Values = z.infer<typeof schema>;
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    defaultValues: { password: '', confirm: '' },
  });
  const [busy, setBusy] = useState(false);
  const open = user !== null;
  useEffect(() => {
    if (open) form.reset({ password: '', confirm: '' });
  }, [open, form]);

  const onSubmit = form.handleSubmit(async (values) => {
    if (!user) return;
    setBusy(true);
    try {
      await apiClient.put(`/users/${user.id}/password`, { password: values.password });
      dispatch(notificationEnqueued(t('users.password.changed'), 'success'));
      onDone();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
    } finally {
      setBusy(false);
    }
  });

  return (
    <FormDialogFrame
      open={open}
      title={t('users.password.title')}
      onSubmit={onSubmit}
      onClose={onClose}
      busy={busy}
      submitLabel={t('users.password.submit')}
      // 누구의 비밀번호인지는 제목 아래 부제가 든다(시안 `dlgSub`).
      subtitle={user ? `${user.username} · ${t(`users.roles.${user.role}`, { defaultValue: user.role })}` : undefined}
    >
      <Controller
        name="password"
        control={form.control}
        render={({ field, fieldState }) => (
          <TextField
            {...field}
            type="password"
            label={t('users.password.new')}
            required
            autoFocus
            error={!!fieldState.error}
            helperText={fieldState.error?.message ?? t('users.form.passwordHelp', { min: MIN_PASSWORD_LEN })}
            slotProps={{ input: { autoComplete: 'new-password' } }}
          />
        )}
      />
      <Controller
        name="confirm"
        control={form.control}
        render={({ field, fieldState }) => (
          <TextField
            {...field}
            type="password"
            label={t('users.password.confirm')}
            required
            error={!!fieldState.error}
            helperText={fieldState.error?.message}
            slotProps={{ input: { autoComplete: 'new-password' } }}
          />
        )}
      />
    </FormDialogFrame>
  );
}

/**
 * 사용자 기준정보 뷰 (TASK-058B, ui_spec §3.1.1 Pattern A).
 *
 * 공통 프레임 2번째 소비자 — `useCrudResource` + `useCrudEditDialog` 계약 검증.
 * 사용자 특이사항:
 * - 쓰기 게이팅 = `users:manage`(IA-Q1) — 서버 `require_user_admin` 과 1:1.
 * - 생성은 다이얼로그(비밀번호 필수). **편집은 카드 안**(TASK-180 S9 · 규칙 13) — 「편집」이
 *   연락처 · 역할 · 조직을 풀고 저장 막대가 닫는다. 사용자명은 고치지 않고 비밀번호는 별도 액션.
 *   같은 `form` 이 두 자리를 든다 — 추가 다이얼로그를 열면 카드 초안은 버린다.
 * - 논리삭제(BR-SOL-05): 기본 필터 `state=Active`, 상태 셀렉터로 삭제분 조회.
 *   삭제된 행은 서버가 수정 불가(404)라 카드 「편집」 · 행 삭제를 숨긴다.
 * - 자기 계정은 삭제 불가(행 아이콘 비활성) — 서버엔 아직 가드가 없어 클라가 막는다.
 * - 예약 사용자명(admin·역할명)은 서버 422 이전에 폼에서 사전 검증한다.
 */
export default function UsersView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canManage = usePermission('users:manage');
  const [passwordTarget, setPasswordTarget] = useState<User | null>(null);
  const [lockBusy, setLockBusy] = useState(false);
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
  /** 로그인한 사람의 역할 이름 — 잠긴 칩 아래 · 손 닿지 않는 계정의 사유 줄에 쓴다. */
  const selfRoleLabel = t(
    `users.roles.${ROLES.find((role) => normalizeRole(role) === selfRole) ?? 'Operator'}`,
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
          contact: z.string(),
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
    () => ({ username: '', contact: '', role: 'Operator', password: '', organization_id: '' }),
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
              contact: data.contact ?? '',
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
  // 다이얼로그는 생성 · 삭제 확인만 — 편집은 카드 안이다(S9).
  const edit = useCrudEditDialog<User, CreateUser | UpdateUser>(crud, resetForm);
  const grid = useCrudGridModels(crud);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);

  // ── 카드 인라인 편집 — 초안은 같은 `form`, 「저장」이 PUT(비밀번호 없이) ──
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selected && editingFor === selected.id;
  const canEditSelected = !!selected && canManage && selected.state !== 'Deleted' && withinReach(selected.role);
  const startEdit = () => {
    if (!selected || !canEditSelected) return;
    resetForm(selected);
    setEditingFor(selected.id);
  };
  const cancelEdit = () => setEditingFor(null);
  const openCreate = () => {
    setEditingFor(null);
    edit.openCreate();
  };
  const draftRole = useWatch({ control: form.control, name: 'role' });
  const saveInline = form.handleSubmit(async (values) => {
    if (!selected) return;
    setInlineSaving(true);
    try {
      // 낙관적 잠금: 카드가 보여 준 행과 서버 행이 같을 때만 그 ETag 로 쓴다 — 그 사이
      // 남이 고쳤으면 초안을 버리고 최신을 다시 읽는다(규약 카드와 같은 뜻).
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      const body: UpdateUser = {
        username: selected.username,
        contact: values.contact.trim() || null,
        role: values.role,
        organization_id: values.organization_id,
      };
      await crud.update(selected.id, body, etag);
      setEditingFor(null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
      }
      // 그 외 실패 토스트는 useCrudResource 가 처리 — 초안은 유지한다.
    } finally {
      setInlineSaving(false);
    }
  });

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
    const body: CreateUser = {
      username: values.username.trim(),
      contact: values.contact.trim() || null,
      password: values.password,
      role: values.role,
      organization_id: values.organization_id,
    };
    await edit.submit(body);
  });

  // 잠금 토글 — 서버가 `locked_until` 하나로 판정하므로(자동 잠금과 같은 축)
  // 성공 뒤 목록을 다시 읽어 상태 칩·버튼이 서버 값에서 나오게 한다.
  const toggleLock = useCallback(
    async (user: User) => {
      const locked = !isLocked(user);
      setLockBusy(true);
      try {
        await apiClient.put(`/users/${user.id}/lock`, { locked });
        dispatch(notificationEnqueued(t(locked ? 'users.lock.locked' : 'users.lock.unlocked'), 'success'));
        crud.refresh();
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      } finally {
        setLockBusy(false);
      }
    },
    [crud, dispatch, t, tc],
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('users.detail.placeholderTitle'),
          description: t('users.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('users.title')}
            titleAdornment={<PageGuide page="users" />}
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
                <SearchField placeholder={t('users.filterPlaceholder')} onChange={onUsernameFilterChange} />
                <FilterSelect
                  label={t('users.columns.role')}
                  value={crud.query.filters.role ?? ''}
                  onChange={(value) => patchFilter('role', value)}
                >
                  <MenuItem value="">{t('users.filter.allRoles')}</MenuItem>
                  {ROLES.map((role) => (
                    <MenuItem key={role} value={role}>
                      {t(`users.roles.${role}`)}
                    </MenuItem>
                  ))}
                </FilterSelect>
                <FilterSelect
                  label={t('users.columns.state')}
                  value={crud.query.filters.state ?? ''}
                  onChange={(value) => patchFilter('state', value)}
                >
                  <MenuItem value="Active">{t('users.states.Active')}</MenuItem>
                  <MenuItem value="Deleted">{t('users.states.Deleted')}</MenuItem>
                  <MenuItem value="">{t('users.filter.allStates')}</MenuItem>
                </FilterSelect>
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canManage ? openCreate : undefined}
            // 편집은 카드 안(헤더 「편집」) — 목록 행에는 삭제만.
            onDelete={canManage ? (id) => void edit.openDelete(id) : undefined}
            deletableRow={(row) => row.state !== 'Deleted'}
            // 서버와 같은 선: 자기 계정 · 자기보다 높은 계정은 지울 수 없다 — 사유는 툴팁.
            deleteBlockedReason={(row) =>
              row.id === selfId
                ? t('users.detail.selfBlocked')
                : !withinReach(row.role)
                  ? t('users.detail.outOfReach', {
                      role: t(`users.roles.${row.role}`, { defaultValue: row.role }),
                      viewer: selfRoleLabel,
                    })
                  : null
            }
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.username}
              titleAdornment={
                // 상태 칩 하나 — 삭제됨 > 잠금 > 활성 (시안 `selStatusLabel`).
                selected.state !== 'Active' ? (
                  <Chip
                    variant="outlined"
                    label={t(`users.states.${selected.state}`, { defaultValue: selected.state })}
                  />
                ) : isLocked(selected) ? (
                  <Chip color="error" label={t('users.states.Locked')} />
                ) : (
                  <Chip color="success" label={t('users.states.Active')} />
                )
              }
              editing={editing}
              actions={
                canEditSelected ? (
                  <>
                    <Button variant="outlined" color="inherit" onClick={() => setPasswordTarget(selected)}>
                      {t('users.actions.changePassword')}
                    </Button>
                    {/* 자기 계정 잠금은 서버가 409 로 막는다 — 누르기 전에 비활성 + 사유 툴팁(규칙 18). */}
                    <Tooltip
                      title={!isLocked(selected) && selected.id === selfId ? t('users.detail.selfBlocked') : ''}
                    >
                      <span>
                        <Button
                          variant="outlined"
                          // 색 = 뜻: 잠금은 되돌릴 수 없는 쪽(error) · 해제는 보조 액션(회색).
                          color={isLocked(selected) ? 'inherit' : 'error'}
                          startIcon={isLocked(selected) ? <LockOpenIcon /> : <LockIcon />}
                          disabled={lockBusy || (!isLocked(selected) && selected.id === selfId)}
                          onClick={() => void toggleLock(selected)}
                        >
                          {t(isLocked(selected) ? 'users.actions.unlock' : 'users.actions.lock')}
                        </Button>
                      </span>
                    </Tooltip>
                  </>
                ) : canManage && selected.state !== 'Deleted' ? (
                  // 자기보다 높은 계정 — 액션 대신 그 자리에 사유 한 줄(시안 `reachText` · 403 `require_role_within_reach`).
                  <Typography variant="caption" sx={{ fontWeight: 700, color: 'probe.textFaint', whiteSpace: 'nowrap' }}>
                    {t('users.detail.outOfReach', {
                      role: t(`users.roles.${selected.role}`, { defaultValue: selected.role }),
                      viewer: selfRoleLabel,
                    })}
                  </Typography>
                ) : undefined
              }
              onEdit={canEditSelected ? startEdit : undefined}
              footer={
                editing ? (
                  <EditToggleBar
                    note={t('users.detail.roleNote')}
                    onCancel={cancelEdit}
                    onSave={() => void saveInline()}
                    saving={inlineSaving}
                  />
                ) : undefined
              }
              attributes={[
                {
                  label: t('users.detail.contact'),
                  value: selected.contact,
                  editor: editing ? (
                    <Controller
                      name="contact"
                      control={form.control}
                      render={({ field }) => (
                        <TextField
                          {...field}
                          fullWidth
                          label={t('users.form.contact')}
                          slotProps={{ input: { autoComplete: 'off' } }}
                        />
                      )}
                    />
                  ) : undefined,
                },
                {
                  label: t('users.columns.role'),
                  value: t(`users.roles.${selected.role}`, { defaultValue: selected.role }),
                  editor: editing ? (
                    <Controller
                      name="role"
                      control={form.control}
                      render={({ field }) => (
                        <RoleChips dense value={field.value} onChange={field.onChange} withinReach={withinReach} selfRoleLabel={selfRoleLabel} />
                      )}
                    />
                  ) : undefined,
                },
                {
                  label: t('organizations.field.label'),
                  value: orgLabel(selected.organization_id),
                  editor: editing ? (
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
                  ) : undefined,
                },
                {
                  label: t('users.columns.createdAt'),
                  value: formatDate(selected.created_at),
                },
                {
                  label: t('users.detail.updatedAt'),
                  value: formatDate(selected.updated_at),
                },
                {
                  label: t('users.detail.failedLogins'),
                  value: String(selected.failed_login_count),
                },
                {
                  label: t('users.detail.lockedUntil'),
                  // 자동 잠금(실패 누적)은 해제 시각이 있고, 관리자 잠금은
                  // 무기한이다. 빈칸이 아니라 "잠금 없음"이라고 말해야 값이
                  // 없는 것인지 못 읽은 것인지 헷갈리지 않는다.
                  value: !isLocked(selected)
                    ? t('users.detail.notLocked')
                    : isIndefiniteLock(selected)
                      ? t('users.detail.lockedIndefinite')
                      : formatDateTime(selected.locked_until),
                },
              ]}
            >
              <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                {t('users.rbac.title')}
              </Typography>
              {/* 편집 중에는 초안 역할의 표 — 「역할을 바꾸면 권한 표가 함께 바뀝니다」(시안). */}
              <UserPermissionMatrix key={selected.id} role={editing ? draftRole : selected.role} />
              {/* Another account's trail (failed logins, role changes) is for user administrators; the server guards it too. */}
              {(canManage || selected.id === selfId) && (
                <UserActivityPanel key={`act-${selected.id}`} userId={selected.id} />
              )}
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
        {/* 2열 폼(시안 `formGrid`) — 사용자명 | 연락처 · 역할(전폭) · 조직 | 초기 비밀번호. */}
        <Box sx={{ display: 'grid', gridTemplateColumns: { xs: '1fr', sm: 'repeat(2, minmax(0, 1fr))' }, gap: 2, alignItems: 'start' }}>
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
            name="contact"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                label={t('users.form.contact')}
                helperText={t('users.form.contactHelp')}
                slotProps={{ input: { autoComplete: 'off' } }}
              />
            )}
          />
          <Controller
            name="role"
            control={form.control}
            render={({ field }) => (
              <Box sx={{ gridColumn: '1 / -1' }}>
                <RoleChips value={field.value} onChange={field.onChange} withinReach={withinReach} selfRoleLabel={selfRoleLabel} />
              </Box>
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
                required
                error={!!fieldState.error}
                helperText={fieldState.error?.message ?? t('users.form.passwordHelp', { min: MIN_PASSWORD_LEN })}
                slotProps={{ input: { autoComplete: 'new-password' } }}
              />
            )}
          />
        </Box>
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} targetName={(row) => row.username} />
      <PasswordDialog
        user={passwordTarget}
        onClose={() => setPasswordTarget(null)}
        onDone={() => setPasswordTarget(null)}
      />
    </Box>
  );
}
