import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Box,
  Button,
  Chip,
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
import MasterDetailShell, { type DetailAttribute } from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import EditToggleBar from '../../components/master/EditToggleBar';
import { Lock as LockIcon, LockOpen as LockOpenIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import { formatDate, formatDateTime } from '../../lib/dateFormat';
import { apiClient } from '../../api/client';
import { ApiError, type Paged } from '../../api/types';
import type { EveryField } from '../../api/everyField';
import { notificationEnqueued } from '../ui/uiSlice';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { passwordProblem, passwordWords, usernameProblem, usernameWords } from '../auth/accountRules';
import { hasPermission, type Permission } from '../auth/rbac';
import { ROLE_LADDER, normalizeRole, type Role } from '../auth/authTypes';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import ActivateUserDialog from './ActivateUserDialog';
import RoleSelect from './RoleSelect';
import { SERVER_ROLES } from './serverRoles';
import { usePendingSignups } from './usePendingSignups';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';
import { FilterSelect, SearchField } from '../../components/master/FilterField';
import HintLabel from '../../components/master/HintLabel';

type User = components['schemas']['User'];
type CreateUser = components['schemas']['CreateUser'];
type UpdateUser = components['schemas']['UpdateUser'];
type UserActivity = components['schemas']['UserActivity'];

/** Server limit on an account note (`NOTE_MAX_CHARS`), in characters. */
const NOTE_MAX_CHARS = 1000;

/** Activity kinds, the same vocabulary as the server's `ACTIVITY_KINDS` (`?kind=`). `all` means no filter. */
const ACTIVITY_KINDS = ['all', 'login', 'action', 'permission'] as const;
type ActivityKind = (typeof ACTIVITY_KINDS)[number];
const ACTIVITY_PAGE = 20;

/**
 * Whether the account is locked. An administrator lock (`PUT /users/{id}/lock`) stores a
 * far-future sentinel (chrono `MAX_UTC`) that is outside JS `Date` range and parses as `NaN`;
 * reading that failure as "not locked" would show an indefinite lock as active.
 */
function isLocked(user: User): boolean {
  if (!user.locked_until) return false;
  const until = new Date(user.locked_until).getTime();
  return Number.isNaN(until) || until > Date.now();
}

/** Administrator lock (indefinite): the release time cannot be shown as a date. */
function isIndefiniteLock(user: User): boolean {
  return !!user.locked_until && Number.isNaN(new Date(user.locked_until).getTime());
}

/**
 * Permissions listed in the detail: every member of the `Permission` union in `rbac.ts`
 * (`satisfies Record` fails compilation if one is missing), in screen grouping order.
 *
 * Label keys are written out as literals rather than built with `permission.replace(':', '_')`,
 * for two reasons: i18next reads `:` as the namespace separator, so `solution:read` would mean
 * "read in the solution namespace"; and a computed string widens the key type to `string`, so the
 * type check no longer catches typos. With literals, a missing key fails compilation.
 */
const PERMISSION_LABEL_KEYS = {
  'solution:read': 'users.permissions.solution_read',
  'solution:write': 'users.permissions.solution_write',
  'solution:operate': 'users.permissions.solution_operate',
  'solution:promote': 'users.permissions.solution_promote',
  'solution:sw:install': 'users.permissions.solution_sw_install',
  'solution:package:register': 'users.permissions.solution_package_register',
  'solution:forceStop': 'users.permissions.solution_forceStop',
  'users:manage': 'users.permissions.users_manage',
  'settings:write': 'users.permissions.settings_write',
  'fleet:read': 'users.permissions.fleet_read',
  'fleet:manualTask': 'users.permissions.fleet_manualTask',
  'fleet:override': 'users.permissions.fleet_override',
  'fleet:changePriority': 'users.permissions.fleet_changePriority',
  'fleet:configRetention': 'users.permissions.fleet_configRetention',
  'fleet:configIntake': 'users.permissions.fleet_configIntake',
  'fleet:configNetwork': 'users.permissions.fleet_configNetwork',
  'fleet:configComms': 'users.permissions.fleet_configComms',
  'fleet:configSwUpdate': 'users.permissions.fleet_configSwUpdate',
  'fleet:configDriveStall': 'users.permissions.fleet_configDriveStall',
  'fleet:configLayoutRollout': 'users.permissions.fleet_configLayoutRollout',
  'fleet:configClockTolerance': 'users.permissions.fleet_configClockTolerance',
  'fleet:withdrawWorld': 'users.permissions.fleet_withdrawWorld',
  'fleet:releaseEstop': 'users.permissions.fleet_releaseEstop',
  'solution:confirmStop': 'users.permissions.solution_confirmStop',
  'robot:read': 'users.permissions.robot_read',
  'robot:manualControl': 'users.permissions.robot_manualControl',
  'robot:counters:replacePart': 'users.permissions.robot_counters_replacePart',
  'robot:counters:baseline': 'users.permissions.robot_counters_baseline',
  'robot:counters:restore': 'users.permissions.robot_counters_restore',
  'analysis:read': 'users.permissions.analysis_read',
  'simulation:read': 'users.permissions.simulation_read',
} as const satisfies Record<Permission, string>;
const PERMISSION_ROWS = Object.keys(PERMISSION_LABEL_KEYS) as Permission[];

/** Columns in ascending ladder order (operator -> developer), so each role containing the ones below shows as the table's shape. */
const ROLE_COLUMNS: readonly Role[] = [...ROLE_LADDER].reverse();
/** Role label keys written as literals over the server spelling (`users.roles.Operator`); a computed key would widen the type. */
const ROLE_LABEL_KEYS = {
  developer: 'users.roles.Developer',
  administrator: 'users.roles.Administrator',
  manager: 'users.roles.Manager',
  operator: 'users.roles.Operator',
} as const satisfies Record<Role, string>;
// Role columns hold only "allowed" or a dash, so the permission name takes the width and stays on
// one line.
const MATRIX_COLUMNS = 'minmax(240px, 3fr) repeat(4, minmax(64px, 1fr))';
const mineBg = (th: { palette: { primary: { main: string } } }) => alpha(th.palette.primary.main, 0.06);

/**
 * Permission matrix of the selected user: permission rows x role columns in one table.
 *
 * The server sends only the role string; the client's `MINIMUM_ROLE` (`rbac.ts`) is the source of
 * truth for permissions, so deriving the matrix is enough. Only this user's role column is shaded
 * and badged "this user"; allowed cells read "allowed", others `—`, never color alone.
 */
function UserPermissionMatrix({ role }: { role: string }) {
  const { t } = useTranslation('solution');
  const mine = normalizeRole(role);
  const cell = { display: 'flex', alignItems: 'center', justifyContent: 'center', alignSelf: 'stretch' } as const;
  return (
    // The table stands on the detail card: no frame or shaded header of its own (a card inside the
    // card), only row rules.
    <Box data-testid="user-permission-matrix">
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: MATRIX_COLUMNS,
          borderBottom: '1px solid',
          borderColor: 'divider',
          fontSize: fs.tableHead,
          fontWeight: 700,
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
                            color: 'probe.successText',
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

/** Target id of a row about something known by a key instead, such as a setting. */
const NO_TARGET = '00000000-0000-0000-0000-000000000000';

/**
 * One-line summary of an audit row's details, joining known keys only. The raw JSON would break
 * the table, and showing nothing would hide what a role change changed to.
 */
function detailSummary(detail: unknown): string {
  if (!detail || typeof detail !== 'object') return '';
  const d = detail as Record<string, unknown>;
  const parts: string[] = [];
  for (const key of ['username', 'name', 'role', 'previous_role', 'reason', 'locked', 'key', 'host', 'other']) {
    const v = d[key];
    if (v !== undefined && v !== null && v !== '') parts.push(`${key}=${String(v)}`);
  }
  return parts.join(' · ');
}

/**
 * User activity section: what this account did, newest first. The kind chips (all, login,
 * action, permission) go straight to the server's `?kind=`. Paging is "load more": activity is
 * skimmed, not paged through.
 */
function UserActivityPanel({ userId }: { userId: string }) {
  const { t } = useTranslation('solution');
  const [kind, setKind] = useState<ActivityKind>('all');
  const [rows, setRows] = useState<UserActivity[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(0);
  // Loading while the requested key differs from the last filled key. The completed key is
  // written only in the response callback, never synchronously in the effect (react-hooks rule).
  // A user change remounts this section through its `key`, so nothing is reset here.
  const requestKey = `${kind}:${page}`;
  const [loadedKey, setLoadedKey] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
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
        setLoadError(null);
        setTotal(paged.total);
        setRows((prev) => (page === 0 ? paged.items : [...prev, ...paged.items]));
      })
      .catch((err: unknown) => {
        if (cancelled) return;
        setTotal(0);
        setLoadError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (!cancelled) setLoadedKey(requestKey);
      });
    return () => {
      cancelled = true;
    };
  }, [userId, kind, page, requestKey]);

  const actionLabel = (action: string) =>
    // i18next reads `.` as the key separator, so `auth.login` is looked up as `auth_login`.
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
                <TableCell sx={{ whiteSpace: 'nowrap' }}>
                  {t(`users.activity.kinds.${row.kind}`, { defaultValue: row.kind })}
                </TableCell>
                <TableCell>{actionLabel(row.action)}</TableCell>
                <TableCell sx={{ color: 'text.secondary' }}>
                  {t(`users.activity.targets.${row.target_type}`, { defaultValue: row.target_type })}
                  {row.target_id && row.target_id !== NO_TARGET ? ` · ${row.target_id.slice(0, 8)}` : ''}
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
                <TableCell
                  colSpan={5}
                  sx={{ color: loadError ? 'error.main' : 'probe.textFaint', textAlign: 'center', py: 2.5 }}
                >
                  {loadError ? t('users.activity.loadFailed', { detail: loadError }) : t('users.activity.empty')}
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Box>
      {rows.length > 0 && loadError && (
        <Typography variant="caption" color="error" sx={{ display: 'block', mt: 1 }}>
          {t('users.activity.loadFailed', { detail: loadError })}
        </Typography>
      )}
      {rows.length < total && (
        <Button sx={{ mt: 1 }} disabled={loading} onClick={() => setPage((p) => p + 1)}>
          {t('users.activity.more', { shown: rows.length, total })}
        </Button>
      )}
    </Box>
  );
}

/**
 * Change-password dialog: an administrator sets a new password. There is no reset mail (sites
 * run on an intranet). The policy is checked in the same unit (bytes) as the create form.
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
          const problem = passwordProblem(values.password);
          if (problem) ctx.addIssue({ code: 'custom', path: ['password'], message: passwordWords(t, problem) });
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
      // The subtitle under the title says whose password it is.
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
            helperText={fieldState.error?.message}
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
 * User master data view.
 *
 * - Write access is `users:manage` (Administrator and above), matching the server's
 *   `require_user_admin`.
 * - Create uses a dialog (password required). Editing happens inside the card: the edit button
 *   unlocks contact, role and organization, and the save bar closes it. The username is never
 *   changed and the password has its own action. One `form` serves both places; opening the add
 *   dialog drops the card draft.
 * - Soft delete: the default filter is `state=Active`, and the state select shows deleted rows.
 *   The server refuses to modify deleted rows (404), so card edit and row delete are hidden for
 *   them.
 * - An account cannot delete itself (row icon disabled); the server refuses it too (409).
 * - Reserved usernames (admin and the role names) are checked in the form before the server's
 *   422.
 * - An account asked for from the sign-in page waits (`state=Inactive`) until it is activated or
 *   turned down here. The role it holds meanwhile means nothing, so none is shown, and nothing else
 *   of it can be changed. How many wait stands beside the title, as the default filter hides them.
 */
export default function UsersView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canManage = usePermission('users:manage');
  const [passwordTarget, setPasswordTarget] = useState<User | null>(null);
  const [lockBusy, setLockBusy] = useState(false);
  const [activating, setActivating] = useState<User | null>(null);
  const selfId = useAppSelector((s) => s.auth.user?.id);
  const selfRole = useAppSelector((s) => s.auth.user?.role);
  /**
   * Server rule: a role can be granted only at or below one's own rung, and accounts holding a
   * higher role cannot be edited (a Developer account only by a Developer). The ladder lists the
   * highest first, so an index at or after one's own is within reach.
   */
  const withinReach = useCallback(
    (role: string) => {
      if (!selfRole) return false;
      const index = ROLE_LADDER.indexOf(normalizeRole(role));
      return index >= ROLE_LADDER.indexOf(selfRole);
    },
    [selfRole],
  );
  /** Signed-in user's role name, for the line under locked chips and the out-of-reach reason. */
  const selfRoleLabel = t(
    `users.roles.${SERVER_ROLES.find((role) => normalizeRole(role) === selfRole) ?? 'Operator'}`,
  );
  // An account's password stays as it is when an update leaves it out.
  const crud = useCrudResource<User, CreateUser | UpdateUser, 'password'>('users', {
    filters: { state: 'Active' },
  });
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);

  // Form mode and original username, read by the schema's per-mode rules (password required,
  // reserved-name exception). Single state updated only by resetForm (dialog entry).
  const [formCtx, setFormCtx] = useState<{
    mode: 'create' | 'edit';
    originalUsername: string | null;
  }>({ mode: 'create', originalUsername: null });

  const formSchema = useMemo(
    () =>
      z
        .object({
          username: z.string().trim(),
          contact: z.string(),
          // Counted in characters like the server, not UTF-16 units: a Korean note would otherwise
          // be held to the same limit while an emoji counted twice.
          note: z
            .string()
            .refine((value) => [...value.trim()].length <= NOTE_MAX_CHARS, t('users.validation.noteMax', { max: NOTE_MAX_CHARS })),
          role: z.enum(SERVER_ROLES),
          password: z.string(),
          // Typed twice on create, so a slip in a field that shows only dots is caught here.
          passwordConfirm: z.string(),
          // The schema allows a null organization, but the form requires one (see ADR-030). It is an
          // operating policy, so it lives here; a DB constraint would force every organization-less
          // inflow path to invent a sentinel organization.
          organization_id: z.string().min(1, t('users.validation.organizationRequired')),
        })
        .superRefine((values, ctx) => {
          const { mode, originalUsername } = formCtx;
          const name = values.username.trim();
          // Same as the server: a reserved name is allowed only when an existing account keeps its exact name.
          const keepsOwnName = mode === 'edit' && name === originalUsername;
          const nameWrong = keepsOwnName ? null : usernameProblem(name);
          if (nameWrong) ctx.addIssue({ code: 'custom', path: ['username'], message: usernameWords(t, nameWrong) });
          // The card's edit asks for no password: it has its own action.
          if (mode === 'edit') return;
          const secretWrong = passwordProblem(values.password);
          if (secretWrong) ctx.addIssue({ code: 'custom', path: ['password'], message: passwordWords(t, secretWrong) });
          if (values.passwordConfirm !== values.password) {
            ctx.addIssue({ code: 'custom', path: ['passwordConfirm'], message: t('users.password.mismatch') });
          }
        }),
    [t, formCtx],
  );
  type FormValues = z.infer<typeof formSchema>;
  const emptyForm = useMemo<FormValues>(
    () => ({ username: '', contact: '', note: '', role: 'Operator', password: '', passwordConfirm: '', organization_id: '' }),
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
              note: data.note ?? '',
              role: (SERVER_ROLES as readonly string[]).includes(data.role)
                ? (data.role as FormValues['role'])
                : 'Operator',
              password: '',
              passwordConfirm: '',
              organization_id: data.organization_id ?? '',
            }
          : emptyForm,
      );
    },
    [form, emptyForm],
  );
  // The dialog handles only create and delete confirmation; editing happens inside the card.
  const edit = useCrudEditDialog<User, CreateUser | UpdateUser>(crud, resetForm);
  const grid = useCrudGridModels(crud);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);

  // Inline card editing: the draft is the same `form`, and save sends a PUT without a password.
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selected && editingFor === selected.id;
  const waits = selected?.state === 'Inactive';
  const canEditSelected = !!selected && canManage && selected.state === 'Active' && withinReach(selected.role);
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
      // Optimistic locking: write with the ETag only when the server row still matches what the card
      // showed. If someone else changed it meanwhile, drop the draft and reload.
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      const body: EveryField<UpdateUser, 'password'> = {
        username: selected.username,
        contact: values.contact.trim() || null,
        note: values.note.trim() || null,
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
      // useCrudResource shows other failure toasts; the draft is kept.
    } finally {
      setInlineSaving(false);
    }
  });

  // `crud.query.filters` is the single filter source: selects read from it and changes go
  // through the merging `crud.patchFilter`, so a debounced callback's stale closure cannot revert
  // another filter.
  const { patchFilter } = crud;
  const onNameSearch = useDebouncedCallback((value: string) => patchFilter('username', value));
  // The search field keeps its own text; a new key empties it.
  const [searchKey, setSearchKey] = useState(0);
  // An account that waits has neither a role nor an organization, so a filter on one goes when the
  // list turns to them: it would hide every one.
  const showsWaiting = crud.query.filters.state === 'Inactive';
  const selectState = (state: string) => {
    if (state === 'Inactive') {
      patchFilter('role', '');
      orgFilter.onChange('');
    }
    patchFilter('state', state);
  };
  const pending = usePendingSignups(canManage, crud.items);
  const showEveryWaiting = () => {
    // Through the debounce, so a name typed just before does not come back over it.
    onNameSearch('');
    setSearchKey((n) => n + 1);
    selectState('Inactive');
  };

  // The list carries only what is needed to pick a user; the created date is a detail attribute.
  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'username', headerName: t('users.columns.username'), flex: 1, minWidth: 140 },
      {
        field: 'role',
        headerName: t('users.columns.role'),
        width: 110,
        // A role is plain metadata; the row's one chip is its state.
        valueFormatter: (value: string, row: User) =>
          row.state === 'Inactive' ? '—' : t(`users.roles.${value}`, { defaultValue: value }),
      },
      {
        field: 'state',
        headerName: t('users.columns.state'),
        width: 100,
        renderCell: (params) => (
          <Chip
            color={params.value === 'Active' ? 'success' : params.value === 'Inactive' ? 'warning' : 'default'}
            variant={params.value === 'Deleted' ? 'outlined' : 'filled'}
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
      note: values.note.trim() || null,
      password: values.password,
      role: values.role,
      organization_id: values.organization_id,
    };
    await edit.submit(body);
  });

  // Lock toggle. The server decides by `locked_until` alone (the same field as auto-lock), so
  // the list is reloaded after success and the state chip and button follow the server value.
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

  // Who asks is what the decision rests on, so the contact is read in full.
  const waitingAttributes = (user: User): DetailAttribute[] => [
    { label: t('users.detail.contact'), value: user.contact, wide: true },
    { label: t('users.detail.askedAt'), value: formatDateTime(user.created_at) },
  ];

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('users.detail.placeholderTitle'),
        }}
        list={
          <CrudTable
            title={t('users.title')}
            titleAdornment={
              <>
                <PageGuide page="users" />
                {pending > 0 && !showsWaiting && (
                  <Chip
                    color="warning"
                    label={t('users.waiting', { count: pending })}
                    onClick={showEveryWaiting}
                    data-testid="users-waiting"
                  />
                )}
              </>
            }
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
                <SearchField key={searchKey} placeholder={t('users.filterPlaceholder')} onChange={onNameSearch} />
                <FilterSelect
                  label={t('users.columns.role')}
                  value={crud.query.filters.role ?? ''}
                  onChange={(value) => patchFilter('role', value)}
                  disabled={showsWaiting}
                >
                  <MenuItem value="">{t('users.filter.allRoles')}</MenuItem>
                  {SERVER_ROLES.map((role) => (
                    <MenuItem key={role} value={role}>
                      {t(`users.roles.${role}`)}
                    </MenuItem>
                  ))}
                </FilterSelect>
                <FilterSelect
                  label={t('users.columns.state')}
                  value={crud.query.filters.state ?? ''}
                  onChange={selectState}
                >
                  <MenuItem value="Active">{t('users.states.Active')}</MenuItem>
                  <MenuItem value="Inactive">{t('users.states.Inactive')}</MenuItem>
                  <MenuItem value="Deleted">{t('users.states.Deleted')}</MenuItem>
                  <MenuItem value="">{t('users.filter.allStates')}</MenuItem>
                </FilterSelect>
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                  disabled={showsWaiting}
                />
              </>
            }
            onAdd={canManage ? openCreate : undefined}
            // Editing happens in the card (header edit), so list rows offer delete only.
            onDelete={canManage ? (id) => void edit.openDelete(id) : undefined}
            // Same line as the server: deleted, one's own and higher-role accounts cannot be deleted; the reason is in the tooltip.
            deleteBlockedReason={(row) =>
              row.state === 'Deleted'
                ? t('users.detail.alreadyDeleted')
                : row.id === selfId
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
                // One state chip, by precedence: waiting, deleted, locked, active.
                waits ? (
                  <Chip color="warning" label={t('users.states.Inactive')} />
                ) : selected.state !== 'Active' ? (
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
                    {/* The server refuses locking one's own account (409), so the button is disabled with a reason tooltip. */}
                    <Tooltip
                      title={!isLocked(selected) && selected.id === selfId ? t('users.detail.selfBlocked') : ''}
                    >
                      <span>
                        <Button
                          variant="outlined"
                          // Lock is the destructive action (red); unlock is secondary (grey).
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
                ) : canManage && waits ? (
                  <>
                    <Button variant="outlined" color="error" onClick={() => void edit.openDelete(selected.id)}>
                      {t('users.actions.refuse')}
                    </Button>
                    <Button variant="contained" onClick={() => setActivating(selected)}>
                      {t('users.actions.activate')}
                    </Button>
                  </>
                ) : canManage && selected.state !== 'Deleted' ? (
                  // Higher-role account: a reason line instead of the actions (the server answers 403 from `require_role_within_reach`).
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
                    onCancel={cancelEdit}
                    onSave={() => void saveInline()}
                    saving={inlineSaving}
                  />
                ) : undefined
              }
              extra={
                waits ? undefined : (
                  <Box>
                    <Typography variant="subtitle2" sx={{ mb: 0.5 }}>
                      {t('users.detail.note')}
                    </Typography>
                    {editing ? (
                      <Controller
                        name="note"
                        control={form.control}
                        render={({ field, fieldState }) => (
                          <TextField
                            {...field}
                            fullWidth
                            multiline
                            minRows={2}
                            maxRows={6}
                            label={<HintLabel label={t('users.form.note')} hint={t('users.form.noteHelp', { max: NOTE_MAX_CHARS })} />}
                            error={!!fieldState.error}
                            helperText={fieldState.error?.message}
                          />
                        )}
                      />
                    ) : (
                      <Typography variant="body2" sx={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
                        {selected.note || '—'}
                      </Typography>
                    )}
                  </Box>
                )
              }
              attributes={waits ? waitingAttributes(selected) : [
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
                        <RoleSelect value={field.value} onChange={field.onChange} withinReach={withinReach} selfRoleLabel={selfRoleLabel} />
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
                  // Auto-lock (failed logins) has a release time; an administrator lock is indefinite. Say
                  // "not locked" rather than leaving it blank, so a missing value is not confused with a failed read.
                  value: !isLocked(selected)
                    ? t('users.detail.notLocked')
                    : isIndefiniteLock(selected)
                      ? t('users.detail.lockedIndefinite')
                      : formatDateTime(selected.locked_until),
                },
              ]}
            >
              {!waits && (
                <>
                  <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                    {t('users.rbac.title')}
                  </Typography>
                  {/* While editing, the matrix follows the draft role, so changing the role updates the table. */}
                  <UserPermissionMatrix key={selected.id} role={editing ? draftRole : selected.role} />
                  {/* Another account's activity (failed logins, role changes) is for Administrator and above; the server guards it too. */}
                  {(canManage || selected.id === selfId) && (
                    <UserActivityPanel key={`act-${selected.id}`} userId={selected.id} />
                  )}
                </>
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
        {/*
         * Two columns, required fields first: username | role, password | its confirmation,
         * organization; the optional contact and note come last, under a rule.
         */}
        <Box sx={{ display: 'grid', gridTemplateColumns: { xs: '1fr', sm: 'repeat(2, minmax(0, 1fr))' }, gap: 2, alignItems: 'start' }}>
          <Controller
            name="username"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={<HintLabel label={t('users.form.username')} hint={t('users.form.usernameHelp')} />}
                required
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
                autoFocus
                slotProps={{ input: { autoComplete: 'off' } }}
              />
            )}
          />
          <Controller
            name="role"
            control={form.control}
            render={({ field }) => (
              <RoleSelect value={field.value} onChange={field.onChange} withinReach={withinReach} selfRoleLabel={selfRoleLabel} />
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
                helperText={fieldState.error?.message}
                slotProps={{ input: { autoComplete: 'new-password' } }}
              />
            )}
          />
          <Controller
            name="passwordConfirm"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                type="password"
                label={t('users.form.passwordConfirm')}
                required
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
                slotProps={{ input: { autoComplete: 'new-password' } }}
              />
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
          <Box sx={{ gridColumn: '1 / -1', borderTop: 1, borderColor: 'divider' }} />
          <Controller
            name="contact"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                label={<HintLabel label={t('users.form.contact')} hint={t('users.form.contactHelp')} />}
                slotProps={{ input: { autoComplete: 'off' } }}
              />
            )}
          />
          <Box sx={{ gridColumn: '1 / -1' }}>
            <Controller
              name="note"
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  fullWidth
                  multiline
                  minRows={2}
                  maxRows={6}
                  label={<HintLabel label={t('users.form.note')} hint={t('users.form.noteHelp', { max: NOTE_MAX_CHARS })} />}
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                />
              )}
            />
          </Box>
        </Box>
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog
        edit={edit}
        targetName={(row) => row.username}
        words={(row) =>
          row.state === 'Inactive'
            ? {
                title: t('users.refusal.title'),
                message: t('users.refusal.message', { name: row.username }),
                caption: t('users.refusal.caption'),
                confirmLabel: t('users.actions.refuse'),
              }
            : undefined
        }
      />
      {activating && (
        <ActivateUserDialog
          key={activating.id}
          user={activating}
          organizations={orgs.organizations}
          withinReach={withinReach}
          selfRoleLabel={selfRoleLabel}
          onClose={() => setActivating(null)}
          onSettled={() => {
            setActivating(null);
            crud.refresh();
          }}
        />
      )}
      <PasswordDialog
        user={passwordTarget}
        onClose={() => setPasswordTarget(null)}
        onDone={() => setPasswordTarget(null)}
      />
    </Box>
  );
}
