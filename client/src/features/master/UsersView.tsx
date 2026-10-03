import { useCallback, useEffect, useMemo, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { z } from "zod";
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
} from "@mui/material";
import { alpha } from "@mui/material/styles";
import type { GridColDef } from "@mui/x-data-grid";
import { useTranslation } from "react-i18next";
import CrudTable from "../../components/CrudTable/CrudTable";
import PageGuide from "../../components/layout/PageGuide";
import MasterDetailLayout from "../../components/CrudTable/MasterDetailLayout";
import MasterDetailShell from "../../components/CrudTable/MasterDetailShell";
import CrudEditFormDialog from "../../components/CrudForm/CrudEditFormDialog";
import FormDialogFrame from "../../components/CrudForm/FormDialogFrame";
import EditToggleBar from "../../components/master/EditToggleBar";
import {
  Lock as LockIcon,
  LockOpen as LockOpenIcon,
} from "../../components/icons";
import { fs } from "../../theme/tokens";
import { formatDate, formatDateTime } from "../../lib/dateFormat";
import { apiClient } from "../../api/client";
import { ApiError, type Paged } from "../../api/types";
import { notificationEnqueued } from "../ui/uiSlice";
import CrudConfirmDeleteDialog from "../../components/CrudForm/CrudConfirmDeleteDialog";
import { useCrudResource } from "../../hooks/useCrudResource";
import { useCrudEditDialog } from "../../hooks/useCrudEditDialog";
import { useCrudGridModels } from "../../hooks/useCrudGridModels";
import { useDebouncedCallback } from "../../hooks/useDebouncedCallback";
import { useMasterDetailSelection } from "../../hooks/useMasterDetailSelection";
import { usePermission } from "../auth/usePermission";
import { hasPermission, type Permission } from "../auth/rbac";
import { ROLE_LADDER, normalizeRole, type Role } from "../auth/authTypes";
import { useAppDispatch, useAppSelector } from "../../app/hooks";
import { type components } from "../../api/types";
import { OrganizationFilter, OrganizationSelect } from "./OrganizationField";
import { useOrganizations, useOrganizationLabel } from "./useOrganizations";
import { useOrganizationFilter } from "./useOrganizationFilter";
import { FilterSelect, SearchField } from "../../components/master/FilterField";

type User = components["schemas"]["User"];
type CreateUser = components["schemas"]["CreateUser"];
type UpdateUser = components["schemas"]["UpdateUser"];
type UserActivity = components["schemas"]["UserActivity"];

/** Server role values (`ROLES` in the server's auth module), highest first. */
const ROLES = ["Developer", "Administrator", "Manager", "Operator"] as const;

/** Reserved usernames, same as the server (case-insensitive); checked in the form before the server's 422. */
const RESERVED_USERNAMES = [
  "admin",
  "administrator",
  "developer",
  "manager",
  "operator",
];

/** Server password policy (`validate_password`); both limits count bytes. */
const MIN_PASSWORD_LEN = 8;
const MAX_PASSWORD_BYTES = 72;

/** Activity kinds, the same vocabulary as the server's `ACTIVITY_KINDS` (`?kind=`). `all` means no filter. */
const ACTIVITY_KINDS = ["all", "login", "action", "permission"] as const;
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
  return (
    !!user.locked_until && Number.isNaN(new Date(user.locked_until).getTime())
  );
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
  "solution:read": "users.permissions.solution_read",
  "solution:write": "users.permissions.solution_write",
  "solution:operate": "users.permissions.solution_operate",
  "solution:promote": "users.permissions.solution_promote",
  "solution:sw:install": "users.permissions.solution_sw_install",
  "solution:package:register": "users.permissions.solution_package_register",
  "solution:forceStop": "users.permissions.solution_forceStop",
  "users:manage": "users.permissions.users_manage",
  "settings:write": "users.permissions.settings_write",
  "fleet:read": "users.permissions.fleet_read",
  "fleet:manualTask": "users.permissions.fleet_manualTask",
  "fleet:override": "users.permissions.fleet_override",
  "fleet:configRetention": "users.permissions.fleet_configRetention",
  "fleet:configComms": "users.permissions.fleet_configComms",
  "fleet:withdrawWorld": "users.permissions.fleet_withdrawWorld",
  "solution:confirmStop": "users.permissions.solution_confirmStop",
  "robot:read": "users.permissions.robot_read",
  "robot:manualControl": "users.permissions.robot_manualControl",
  "analysis:read": "users.permissions.analysis_read",
  "simulation:read": "users.permissions.simulation_read",
} as const satisfies Record<Permission, string>;
const PERMISSION_ROWS = Object.keys(PERMISSION_LABEL_KEYS) as Permission[];

/** Columns in ascending ladder order (operator -> developer), so each role containing the ones below shows as the table's shape. */
const ROLE_COLUMNS: readonly Role[] = [...ROLE_LADDER].reverse();
/** Role chips follow the table's column order, mapped to the server spelling. */
const ROLE_CHIP_ORDER = ROLE_COLUMNS.map((column) =>
  ROLES.find((role) => normalizeRole(role) === column)!,
);
/** Role label keys written as literals over the server spelling (`users.roles.Operator`); a computed key would widen the type. */
const ROLE_LABEL_KEYS = {
  developer: "users.roles.Developer",
  administrator: "users.roles.Administrator",
  manager: "users.roles.Manager",
  operator: "users.roles.Operator",
} as const satisfies Record<Role, string>;
const MATRIX_COLUMNS = "minmax(180px, 1.6fr) repeat(4, minmax(0, 1fr))";
const mineBg = (th: { palette: { primary: { main: string } } }) =>
  alpha(th.palette.primary.main, 0.06);

/**
 * Permission matrix of the selected user: permission rows x role columns in one table.
 *
 * The server sends only the role string; the client's `MINIMUM_ROLE` (`rbac.ts`) is the source of
 * truth for permissions, so deriving the matrix is enough. Only this user's role column is shaded
 * and badged "this user"; allowed cells read "allowed", others `—`, never color alone.
 */
function UserPermissionMatrix({ role }: { role: string }) {
  const { t } = useTranslation("solution");
  const mine = normalizeRole(role);
  const cell = {
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    alignSelf: "stretch",
  } as const;
  return (
    <Box
      sx={{
        border: "1px solid",
        borderColor: "divider",
        borderRadius: 2,
        overflow: "hidden",
      }}
      data-testid="user-permission-matrix"
    >
      <Box
        sx={{
          display: "grid",
          gridTemplateColumns: MATRIX_COLUMNS,
          px: 1.75,
          bgcolor: "action.hover",
          borderBottom: "1px solid",
          borderColor: "divider",
          fontSize: fs.tableHead,
          fontWeight: 700,
          textTransform: "uppercase",
          letterSpacing: ".03em",
          color: "probe.textFaint",
        }}
      >
        <Box sx={{ display: "flex", alignItems: "center", py: 1 }}>
          {t("users.rbac.permission")}
        </Box>
        {ROLE_COLUMNS.map((column) => {
          const isMine = column === mine;
          return (
            <Box
              key={column}
              sx={{
                ...cell,
                flexDirection: "column",
                gap: 0.5,
                py: 1,
                px: 0.75,
                color: isMine ? "primary.main" : "probe.textFaint",
                bgcolor: isMine ? mineBg : "transparent",
              }}
            >
              <span>{t(ROLE_LABEL_KEYS[column])}</span>
              {isMine && (
                <Chip
                  color="primary"
                  label={t("users.rbac.thisUser")}
                  sx={{
                    height: 16,
                    fontSize: fs.micro,
                    fontWeight: 700,
                    "& .MuiChip-label": { px: 0.75 },
                  }}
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
            display: "grid",
            gridTemplateColumns: MATRIX_COLUMNS,
            alignItems: "center",
            px: 1.75,
            minHeight: 40,
            borderBottom: "1px solid",
            borderColor: "divider",
            "&:last-of-type": { borderBottom: 0 },
          }}
        >
          <Typography sx={{ fontSize: fs.body, py: 1.25 }}>
            {t(PERMISSION_LABEL_KEYS[permission])}
          </Typography>
          {ROLE_COLUMNS.map((column) => {
            const allowed = hasPermission(column, permission);
            const isMine = column === mine;
            return (
              <Box
                key={column}
                sx={{ ...cell, bgcolor: isMine ? mineBg : "transparent" }}
              >
                {allowed ? (
                  <Box
                    component="span"
                    sx={
                      isMine
                        ? {
                            display: "inline-flex",
                            alignItems: "center",
                            height: 20,
                            px: 1,
                            borderRadius: 1,
                            fontSize: fs.help,
                            fontWeight: 600,
                            color: "success.main",
                            bgcolor: (th) =>
                              alpha(th.palette.success.main, 0.1),
                          }
                        : {
                            fontSize: fs.help,
                            fontWeight: 600,
                            color: "text.secondary",
                          }
                    }
                  >
                    {t("users.rbac.allowed")}
                  </Box>
                ) : (
                  <Box
                    component="span"
                    aria-label={t("users.rbac.denied")}
                    sx={{
                      fontSize: fs.caption,
                      fontWeight: 600,
                      color: "probe.textFaint",
                    }}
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
 * Role as one row of chips. Chips above the viewer's own role are dashed and labelled "locked",
 * never color alone; when any chip is locked, a line below says which role is signed in. Used by
 * the add dialog and inline card editing.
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
  /** Inside a card attribute cell: the chip row only, without a label. */
  dense?: boolean;
}) {
  const { t } = useTranslation("solution");
  return (
    <Box>
      {!dense && (
        <FormLabel
          required
          component="div"
          sx={{ typography: "subtitle2", mb: 0.75 }}
        >
          {t("users.form.role")}
        </FormLabel>
      )}
      <Stack
        direction="row"
        role="radiogroup"
        aria-label={t("users.form.role")}
        sx={{ flexWrap: "wrap", gap: 0.75, mt: dense ? 0 : 0.5 }}
      >
        {ROLE_CHIP_ORDER.map((role) => {
          const locked = !withinReach(role);
          const active = value === role;
          return (
            <Chip
              key={role}
              size={dense ? "small" : "medium"}
              role="radio"
              aria-checked={active}
              aria-disabled={locked}
              clickable={!locked}
              disabled={locked}
              color={active ? "primary" : "default"}
              variant={active ? "filled" : "outlined"}
              onClick={locked ? undefined : () => onChange(role)}
              title={locked ? t("users.form.roleReachHelp") : undefined}
              sx={locked ? { borderStyle: "dashed" } : undefined}
              label={
                <>
                  {t(`users.roles.${role}`)}
                  {locked && (
                    <Box
                      component="span"
                      sx={{ ml: 0.75, fontSize: fs.badge, fontWeight: 700 }}
                    >
                      {t("users.form.roleLocked")}
                    </Box>
                  )}
                </>
              }
            />
          );
        })}
      </Stack>
      {!dense && ROLES.some((role) => !withinReach(role)) && (
        <Typography
          variant="caption"
          sx={{
            display: "block",
            mt: 0.75,
            fontWeight: 600,
            color: "probe.textFaint",
          }}
        >
          {t("users.form.roleLockNote", { role: selfRoleLabel })}
        </Typography>
      )}
    </Box>
  );
}

/**
 * One-line summary of an audit row's details, joining known keys only. The raw JSON would break
 * the table, and showing nothing would hide what a role change changed to.
 */
function detailSummary(detail: unknown): string {
  if (!detail || typeof detail !== "object") return "";
  const d = detail as Record<string, unknown>;
  const parts: string[] = [];
  for (const key of [
    "username",
    "name",
    "role",
    "previous_role",
    "reason",
    "locked",
  ]) {
    const v = d[key];
    if (v !== undefined && v !== null && v !== "")
      parts.push(`${key}=${String(v)}`);
  }
  return parts.join(" · ");
}

/**
 * User activity section: what this account did, newest first. The kind chips (all, login,
 * action, permission) go straight to the server's `?kind=`. Paging is "load more": activity is
 * skimmed, not paged through.
 */
function UserActivityPanel({ userId }: { userId: string }) {
  const { t } = useTranslation("solution");
  const [kind, setKind] = useState<ActivityKind>("all");
  const [rows, setRows] = useState<UserActivity[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(0);
  // Loading while the requested key differs from the last filled key. The completed key is
  // written only in the response callback, never synchronously in the effect (react-hooks rule).
  // A user change remounts this section through its `key`, so nothing is reset here.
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
    const qs =
      `page=${page}&page_size=${ACTIVITY_PAGE}` +
      (kind === "all" ? "" : `&kind=${kind}`);
    apiClient
      .get<Paged<UserActivity>>(`/users/${userId}/activities?${qs}`)
      .then((paged) => {
        if (cancelled) return;
        setTotal(paged.total);
        setRows((prev) =>
          page === 0 ? paged.items : [...prev, ...paged.items],
        );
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
    // i18next reads `.` as the key separator, so `auth.login` is looked up as `auth_login`.
    t(`users.activity.actions.${action.replace(/\./g, "_")}`, {
      defaultValue: action,
    });
  const failed = (row: UserActivity) => row.action.endsWith("_failed");

  return (
    <Box data-testid="user-activity" sx={{ mt: 2.5 }}>
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        sx={{ mb: 1 }}
      >
        <Typography variant="subtitle2">{t("users.activity.title")}</Typography>
        <Stack
          direction="row"
          spacing={0.75}
          role="group"
          aria-label={t("users.activity.title")}
        >
          {ACTIVITY_KINDS.map((k) => (
            <Chip
              key={k}
              clickable
              variant={kind === k ? "filled" : "outlined"}
              color={kind === k ? "primary" : "default"}
              label={t(`users.activity.kinds.${k}`)}
              onClick={() => selectKind(k)}
              aria-pressed={kind === k}
            />
          ))}
        </Stack>
      </Stack>
      <Box
        sx={{
          overflowX: "auto",
          border: "1px solid",
          borderColor: "divider",
          borderRadius: 1,
        }}
      >
        <Table aria-label={t("users.activity.title")}>
          <TableHead>
            <TableRow>
              <TableCell>{t("users.activity.columns.time")}</TableCell>
              <TableCell>{t("users.activity.columns.kind")}</TableCell>
              <TableCell>{t("users.activity.columns.action")}</TableCell>
              <TableCell>{t("users.activity.columns.target")}</TableCell>
              <TableCell align="right">
                {t("users.activity.columns.result")}
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((row) => (
              <TableRow key={row.id}>
                <TableCell sx={{ whiteSpace: "nowrap" }}>
                  {formatDateTime(row.created_at)}
                </TableCell>
                <TableCell>
                  <Chip
                    variant="outlined"
                    color={
                      row.kind === "login"
                        ? "primary"
                        : row.kind === "permission"
                          ? "error"
                          : "default"
                    }
                    label={t(`users.activity.kinds.${row.kind}`, {
                      defaultValue: row.kind,
                    })}
                  />
                </TableCell>
                <TableCell>{actionLabel(row.action)}</TableCell>
                <TableCell sx={{ color: "text.secondary" }}>
                  {t(`users.activity.targets.${row.target_type}`, {
                    defaultValue: row.target_type,
                  })}
                  {row.target_id ? ` · ${row.target_id.slice(0, 8)}` : ""}
                  {detailSummary(row.detail)
                    ? ` · ${detailSummary(row.detail)}`
                    : ""}
                </TableCell>
                <TableCell
                  align="right"
                  sx={{
                    fontWeight: 600,
                    color: failed(row) ? "error.main" : "success.main",
                  }}
                >
                  {t(
                    failed(row)
                      ? "users.activity.results.failed"
                      : "users.activity.results.ok",
                  )}
                </TableCell>
              </TableRow>
            ))}
            {!loading && rows.length === 0 && (
              <TableRow>
                <TableCell
                  colSpan={5}
                  sx={{
                    color: "probe.textFaint",
                    textAlign: "center",
                    py: 2.5,
                  }}
                >
                  {t("users.activity.empty")}
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Box>
      {rows.length < total && (
        <Button
          sx={{ mt: 1 }}
          disabled={loading}
          onClick={() => setPage((p) => p + 1)}
        >
          {t("users.activity.more", { shown: rows.length, total })}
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
  const { t } = useTranslation("solution");
  const { t: tc } = useTranslation("common");
  const dispatch = useAppDispatch();
  const schema = useMemo(
    () =>
      z
        .object({ password: z.string(), confirm: z.string() })
        .superRefine((values, ctx) => {
          const bytes = new TextEncoder().encode(values.password).length;
          if (bytes < MIN_PASSWORD_LEN) {
            ctx.addIssue({
              code: "custom",
              path: ["password"],
              message: t("users.validation.passwordMin", {
                min: MIN_PASSWORD_LEN,
              }),
            });
          }
          if (bytes > MAX_PASSWORD_BYTES) {
            ctx.addIssue({
              code: "custom",
              path: ["password"],
              message: t("users.validation.passwordMax", {
                max: MAX_PASSWORD_BYTES,
              }),
            });
          }
          if (values.confirm !== values.password) {
            ctx.addIssue({
              code: "custom",
              path: ["confirm"],
              message: t("users.password.mismatch"),
            });
          }
        }),
    [t],
  );
  type Values = z.infer<typeof schema>;
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    defaultValues: { password: "", confirm: "" },
  });
  const [busy, setBusy] = useState(false);
  const open = user !== null;
  useEffect(() => {
    if (open) form.reset({ password: "", confirm: "" });
  }, [open, form]);

  const onSubmit = form.handleSubmit(async (values) => {
    if (!user) return;
    setBusy(true);
    try {
      await apiClient.put(`/users/${user.id}/password`, {
        password: values.password,
      });
      dispatch(notificationEnqueued(t("users.password.changed"), "success"));
      onDone();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc("crud.failed", { detail }), "error"));
    } finally {
      setBusy(false);
    }
  });

  return (
    <FormDialogFrame
      open={open}
      title={t("users.password.title")}
      onSubmit={onSubmit}
      onClose={onClose}
      busy={busy}
      submitLabel={t("users.password.submit")}
      // The subtitle under the title says whose password it is.
      subtitle={
        user
          ? `${user.username} · ${t(`users.roles.${user.role}`, { defaultValue: user.role })}`
          : undefined
      }
    >
      <Controller
        name="password"
        control={form.control}
        render={({ field, fieldState }) => (
          <TextField
            {...field}
            type="password"
            label={t("users.password.new")}
            required
            autoFocus
            error={!!fieldState.error}
            helperText={
              fieldState.error?.message ??
              t("users.form.passwordHelp", { min: MIN_PASSWORD_LEN })
            }
            slotProps={{ input: { autoComplete: "new-password" } }}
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
            label={t("users.password.confirm")}
            required
            error={!!fieldState.error}
            helperText={fieldState.error?.message}
            slotProps={{ input: { autoComplete: "new-password" } }}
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
 */
export default function UsersView() {
  const { t } = useTranslation("solution");
  const { t: tc } = useTranslation("common");
  const dispatch = useAppDispatch();
  const canManage = usePermission("users:manage");
  const [passwordTarget, setPasswordTarget] = useState<User | null>(null);
  const [lockBusy, setLockBusy] = useState(false);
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
    `users.roles.${ROLES.find((role) => normalizeRole(role) === selfRole) ?? "Operator"}`,
  );
  const crud = useCrudResource<User, CreateUser | UpdateUser>("users", {
    filters: { state: "Active" },
  });
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);

  // Form mode and original username, read by the schema's per-mode rules (password required,
  // reserved-name exception). Single state updated only by resetForm (dialog entry).
  const [formCtx, setFormCtx] = useState<{
    mode: "create" | "edit";
    originalUsername: string | null;
  }>({ mode: "create", originalUsername: null });

  const formSchema = useMemo(
    () =>
      z
        .object({
          username: z
            .string()
            .trim()
            .min(1, t("users.validation.usernameRequired")),
          contact: z.string(),
          role: z.enum(ROLES),
          password: z.string(),
          // The schema allows a null organization, but the form requires one (see ADR-030). It is an
          // operating policy, so it lives here; a DB constraint would force every organization-less
          // inflow path to invent a sentinel organization.
          organization_id: z
            .string()
            .min(1, t("users.validation.organizationRequired")),
        })
        .superRefine((values, ctx) => {
          const { mode, originalUsername } = formCtx;
          const name = values.username.trim();
          // Same as the server: a reserved name is allowed only when an existing account keeps its exact name.
          const keepsOwnName = mode === "edit" && name === originalUsername;
          if (
            RESERVED_USERNAMES.includes(name.toLowerCase()) &&
            !keepsOwnName
          ) {
            ctx.addIssue({
              code: "custom",
              path: ["username"],
              message: t("users.validation.usernameReserved"),
            });
          }
          if (mode === "create" && values.password.length === 0) {
            ctx.addIssue({
              code: "custom",
              path: ["password"],
              message: t("users.validation.passwordRequired"),
            });
          }
          // Measured in bytes, the same unit as the server policy.
          const passwordBytes = new TextEncoder().encode(
            values.password,
          ).length;
          if (values.password.length > 0 && passwordBytes < MIN_PASSWORD_LEN) {
            ctx.addIssue({
              code: "custom",
              path: ["password"],
              message: t("users.validation.passwordMin", {
                min: MIN_PASSWORD_LEN,
              }),
            });
          }
          if (passwordBytes > MAX_PASSWORD_BYTES) {
            ctx.addIssue({
              code: "custom",
              path: ["password"],
              message: t("users.validation.passwordMax", {
                max: MAX_PASSWORD_BYTES,
              }),
            });
          }
        }),
    [t, formCtx],
  );
  type FormValues = z.infer<typeof formSchema>;
  const emptyForm = useMemo<FormValues>(
    () => ({
      username: "",
      contact: "",
      role: "Operator",
      password: "",
      organization_id: "",
    }),
    [],
  );

  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: emptyForm,
  });

  const resetForm = useCallback(
    (data: User | null) => {
      setFormCtx({
        mode: data ? "edit" : "create",
        originalUsername: data?.username ?? null,
      });
      form.reset(
        data
          ? {
              username: data.username,
              contact: data.contact ?? "",
              role: (ROLES as readonly string[]).includes(data.role)
                ? (data.role as FormValues["role"])
                : "Operator",
              password: "",
              organization_id: data.organization_id ?? "",
            }
          : emptyForm,
      );
    },
    [form, emptyForm],
  );
  // The dialog handles only create and delete confirmation; editing happens inside the card.
  const edit = useCrudEditDialog<User, CreateUser | UpdateUser>(
    crud,
    resetForm,
  );
  const grid = useCrudGridModels(crud);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);

  // Inline card editing: the draft is the same `form`, and save sends a PUT without a password.
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selected && editingFor === selected.id;
  const canEditSelected =
    !!selected &&
    canManage &&
    selected.state !== "Deleted" &&
    withinReach(selected.role);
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
  const draftRole = useWatch({ control: form.control, name: "role" });
  const saveInline = form.handleSubmit(async (values) => {
    if (!selected) return;
    setInlineSaving(true);
    try {
      // Optimistic locking: write with the ETag only when the server row still matches what the card
      // showed. If someone else changed it meanwhile, drop the draft and reload.
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc("crud.conflictTitle"), "warning"));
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
        dispatch(notificationEnqueued(tc("crud.conflictTitle"), "warning"));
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
  const onUsernameFilterChange = useDebouncedCallback((value: string) =>
    patchFilter("username", value),
  );

  // The list carries only what is needed to pick a user; the created date is a detail attribute.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: "username",
        headerName: t("users.columns.username"),
        flex: 1,
        minWidth: 140,
      },
      {
        field: "role",
        headerName: t("users.columns.role"),
        width: 110,
        renderCell: (params) => (
          <Chip
            variant="outlined"
            label={t(`users.roles.${String(params.value)}`, {
              defaultValue: String(params.value),
            })}
          />
        ),
      },
      {
        field: "state",
        headerName: t("users.columns.state"),
        width: 100,
        renderCell: (params) => (
          <Chip
            color={params.value === "Active" ? "success" : "default"}
            variant={params.value === "Active" ? "filled" : "outlined"}
            label={t(`users.states.${params.value}`, {
              defaultValue: String(params.value),
            })}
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

  // Lock toggle. The server decides by `locked_until` alone (the same field as auto-lock), so
  // the list is reloaded after success and the state chip and button follow the server value.
  const toggleLock = useCallback(
    async (user: User) => {
      const locked = !isLocked(user);
      setLockBusy(true);
      try {
        await apiClient.put(`/users/${user.id}/lock`, { locked });
        dispatch(
          notificationEnqueued(
            t(locked ? "users.lock.locked" : "users.lock.unlocked"),
            "success",
          ),
        );
        crud.refresh();
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc("crud.failed", { detail }), "error"));
      } finally {
        setLockBusy(false);
      }
    },
    [crud, dispatch, t, tc],
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: "100%", boxSizing: "border-box" }}>
      <MasterDetailLayout
        placeholder={{
          title: t("users.detail.placeholderTitle"),
        }}
        list={
          <CrudTable
            title={t("users.title")}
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
                <SearchField
                  placeholder={t("users.filterPlaceholder")}
                  onChange={onUsernameFilterChange}
                />
                <FilterSelect
                  label={t("users.columns.role")}
                  value={crud.query.filters.role ?? ""}
                  onChange={(value) => patchFilter("role", value)}
                >
                  <MenuItem value="">{t("users.filter.allRoles")}</MenuItem>
                  {ROLES.map((role) => (
                    <MenuItem key={role} value={role}>
                      {t(`users.roles.${role}`)}
                    </MenuItem>
                  ))}
                </FilterSelect>
                <FilterSelect
                  label={t("users.columns.state")}
                  value={crud.query.filters.state ?? ""}
                  onChange={(value) => patchFilter("state", value)}
                >
                  <MenuItem value="Active">{t("users.states.Active")}</MenuItem>
                  <MenuItem value="Deleted">
                    {t("users.states.Deleted")}
                  </MenuItem>
                  <MenuItem value="">{t("users.filter.allStates")}</MenuItem>
                </FilterSelect>
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canManage ? openCreate : undefined}
            // Editing happens in the card (header edit), so list rows offer delete only.
            onDelete={canManage ? (id) => void edit.openDelete(id) : undefined}
            // Same line as the server: deleted, one's own and higher-role accounts cannot be deleted; the reason is in the tooltip.
            deleteBlockedReason={(row) =>
              row.state === "Deleted"
                ? t("users.detail.alreadyDeleted")
                : row.id === selfId
                  ? t("users.detail.selfBlocked")
                  : !withinReach(row.role)
                    ? t("users.detail.outOfReach", {
                        role: t(`users.roles.${row.role}`, {
                          defaultValue: row.role,
                        }),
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
                // One state chip, by precedence: deleted, locked, active.
                selected.state !== "Active" ? (
                  <Chip
                    variant="outlined"
                    label={t(`users.states.${selected.state}`, {
                      defaultValue: selected.state,
                    })}
                  />
                ) : isLocked(selected) ? (
                  <Chip color="error" label={t("users.states.Locked")} />
                ) : (
                  <Chip color="success" label={t("users.states.Active")} />
                )
              }
              editing={editing}
              actions={
                canEditSelected ? (
                  <>
                    <Button
                      variant="outlined"
                      color="inherit"
                      onClick={() => setPasswordTarget(selected)}
                    >
                      {t("users.actions.changePassword")}
                    </Button>
                    {/* The server refuses locking one's own account (409), so the button is disabled with a reason tooltip. */}
                    <Tooltip
                      title={
                        !isLocked(selected) && selected.id === selfId
                          ? t("users.detail.selfBlocked")
                          : ""
                      }
                    >
                      <span>
                        <Button
                          variant="outlined"
                          // Lock is the destructive action (red); unlock is secondary (grey).
                          color={isLocked(selected) ? "inherit" : "error"}
                          startIcon={
                            isLocked(selected) ? <LockOpenIcon /> : <LockIcon />
                          }
                          disabled={
                            lockBusy ||
                            (!isLocked(selected) && selected.id === selfId)
                          }
                          onClick={() => void toggleLock(selected)}
                        >
                          {t(
                            isLocked(selected)
                              ? "users.actions.unlock"
                              : "users.actions.lock",
                          )}
                        </Button>
                      </span>
                    </Tooltip>
                  </>
                ) : canManage && selected.state !== "Deleted" ? (
                  // Higher-role account: a reason line instead of the actions (the server answers 403 from `require_role_within_reach`).
                  <Typography
                    variant="caption"
                    sx={{
                      fontWeight: 700,
                      color: "probe.textFaint",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {t("users.detail.outOfReach", {
                      role: t(`users.roles.${selected.role}`, {
                        defaultValue: selected.role,
                      }),
                      viewer: selfRoleLabel,
                    })}
                  </Typography>
                ) : undefined
              }
              onEdit={canEditSelected ? startEdit : undefined}
              footer={
                editing ? (
                  <EditToggleBar
                    note={t("users.detail.roleNote")}
                    onCancel={cancelEdit}
                    onSave={() => void saveInline()}
                    saving={inlineSaving}
                  />
                ) : undefined
              }
              attributes={[
                {
                  label: t("users.detail.contact"),
                  value: selected.contact,
                  editor: editing ? (
                    <Controller
                      name="contact"
                      control={form.control}
                      render={({ field }) => (
                        <TextField
                          {...field}
                          fullWidth
                          label={t("users.form.contact")}
                          slotProps={{ input: { autoComplete: "off" } }}
                        />
                      )}
                    />
                  ) : undefined,
                },
                {
                  label: t("users.columns.role"),
                  value: t(`users.roles.${selected.role}`, {
                    defaultValue: selected.role,
                  }),
                  editor: editing ? (
                    <Controller
                      name="role"
                      control={form.control}
                      render={({ field }) => (
                        <RoleChips
                          dense
                          value={field.value}
                          onChange={field.onChange}
                          withinReach={withinReach}
                          selfRoleLabel={selfRoleLabel}
                        />
                      )}
                    />
                  ) : undefined,
                },
                {
                  label: t("organizations.field.label"),
                  value: orgLabel(selected.organization_id),
                  editor: editing ? (
                    <Controller
                      name="organization_id"
                      control={form.control}
                      render={({ field, fieldState }) => (
                        <OrganizationSelect
                          organizations={orgs.organizations}
                          value={field.value}
                          onChange={(value) => field.onChange(value ?? "")}
                          required
                          error={!!fieldState.error}
                          helperText={fieldState.error?.message}
                        />
                      )}
                    />
                  ) : undefined,
                },
                {
                  label: t("users.columns.createdAt"),
                  value: formatDate(selected.created_at),
                },
                {
                  label: t("users.detail.updatedAt"),
                  value: formatDate(selected.updated_at),
                },
                {
                  label: t("users.detail.failedLogins"),
                  value: String(selected.failed_login_count),
                },
                {
                  label: t("users.detail.lockedUntil"),
                  // Auto-lock (failed logins) has a release time; an administrator lock is indefinite. Say
                  // "not locked" rather than leaving it blank, so a missing value is not confused with a failed read.
                  value: !isLocked(selected)
                    ? t("users.detail.notLocked")
                    : isIndefiniteLock(selected)
                      ? t("users.detail.lockedIndefinite")
                      : formatDateTime(selected.locked_until),
                },
              ]}
            >
              <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                {t("users.rbac.title")}
              </Typography>
              {/* While editing, the matrix follows the draft role, so changing the role updates the table. */}
              <UserPermissionMatrix
                key={selected.id}
                role={editing ? draftRole : selected.role}
              />
              {/* Another account's activity (failed logins, role changes) is for Administrator and above; the server guards it too. */}
              {(canManage || selected.id === selfId) && (
                <UserActivityPanel
                  key={`act-${selected.id}`}
                  userId={selected.id}
                />
              )}
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t("users.form.createTitle")}
        editTitle={t("users.form.editTitle")}
        onSubmit={(e) => void onSubmit(e)}
      >
        {/* Two-column form: username | contact, role (full width), organization | initial password. */}
        <Box
          sx={{
            display: "grid",
            gridTemplateColumns: { xs: "1fr", sm: "repeat(2, minmax(0, 1fr))" },
            gap: 2,
            alignItems: "start",
          }}
        >
          <Controller
            name="username"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={t("users.form.username")}
                required
                error={!!fieldState.error}
                helperText={
                  fieldState.error?.message ?? t("users.form.usernameHelp")
                }
                autoFocus
                slotProps={{ input: { autoComplete: "off" } }}
              />
            )}
          />
          <Controller
            name="contact"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                label={t("users.form.contact")}
                helperText={t("users.form.contactHelp")}
                slotProps={{ input: { autoComplete: "off" } }}
              />
            )}
          />
          <Controller
            name="role"
            control={form.control}
            render={({ field }) => (
              <Box sx={{ gridColumn: "1 / -1" }}>
                <RoleChips
                  value={field.value}
                  onChange={field.onChange}
                  withinReach={withinReach}
                  selfRoleLabel={selfRoleLabel}
                />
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
                onChange={(value) => field.onChange(value ?? "")}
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
                label={t("users.form.password")}
                required
                error={!!fieldState.error}
                helperText={
                  fieldState.error?.message ??
                  t("users.form.passwordHelp", { min: MIN_PASSWORD_LEN })
                }
                slotProps={{ input: { autoComplete: "new-password" } }}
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
