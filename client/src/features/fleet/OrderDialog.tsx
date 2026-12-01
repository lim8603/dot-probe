import { memo, useCallback, useEffect, useMemo, useState } from 'react';
import {
  Box,
  Button,
  Chip,
  Dialog,
  IconButton,
  MenuItem,
  Stack,
  Tab,
  Tabs,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import {
  Add as AddIcon,
  Cancel as CloseSmIcon,
  Close as CloseIcon,
  Warning as WarnIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { currentFleetToken } from '../../api/client';
import { usePermission } from '../auth/usePermission';
import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/types';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { useStableValue } from '../../hooks/useStableValue';
import type { AlarmLive, Robot } from './fleetTypes';
import PayloadChip from './PayloadChip';
import { payloadMark, robotPayload } from './payloadMemory';
import { STATUS_TONE, modeIsTrustworthy, modeMark } from './robotStatus';
import { submitOrder, submitSwUpdateOrder } from './orderApi';
import { rejectionSentence } from './alarmText';
import { fs } from '../../theme/tokens';
import { FOCUS_RING, activateOnKey, moveFocusInList } from '../../components/keyboard';

type SwRelease = components['schemas']['SwRelease'];
type Payload = components['schemas']['Payload'];
type JobTemplate = components['schemas']['JobTemplate'];

/** One software line and its versions, grouped from a single `/sw-releases` read. */
interface ReleaseLine {
  /** Line id (`package_id`). */
  id: string;
  /** Line name (model). */
  name: string;
  /** Versions, most recently registered first; each carries the `release_id` sent to the server. */
  versions: { version: string; releaseId: string }[];
}

/** One location dropdown item; zones and equipment share one list and are told apart by label. */
interface LocationOption {
  /** Value sent to the server (overlay zone or equipment id). */
  id: string;
  /** Display label: `kind · id name`. */
  label: string;
}

/** Order kind tabs in display order; software update is the most specialized and comes last. */
const ORDER_KINDS = ['carry', 'move', 'job', 'sw'] as const;
type OrderKind = (typeof ORDER_KINDS)[number];

/** Form field label: bold caption. */
function FieldLabel({ text, tag }: { text: string; tag?: string }) {
  const label = <Typography sx={{ fontSize: fs.label, fontWeight: 700, color: 'text.secondary' }}>{text}</Typography>;
  if (!tag) return label;
  return (
    <Stack direction="row" alignItems="center" spacing={0.75}>
      {label}
      <Box
        component="span"
        data-field-tag
        sx={{
          px: 0.625,
          height: 17,
          lineHeight: '15px',
          borderRadius: 0.75,
          fontSize: fs.badge,
          fontWeight: 700,
          color: 'text.secondary',
          border: '1px solid',
          borderColor: 'divider',
        }}
      >
        {tag}
      </Box>
    </Stack>
  );
}

const NO_ALARMS: AlarmLive[] = [];

/**
 * Roster entries as the dialog draws them (serial, status, mode, payload). A frame that only moves
 * robots or drains batteries leaves the lists as they were.
 */
function sameRosterView(a: Robot[], b: Robot[]): boolean {
  return (
    a.length === b.length &&
    a.every((r, i) => {
      const s = b[i];
      return (
        r.robotId === s.robotId &&
        r.serialNumber === s.serialNumber &&
        r.status === s.status &&
        r.mode === s.mode &&
        r.runState === s.runState &&
        r.payloadAboard === s.payloadAboard &&
        r.load === s.load
      );
    })
  );
}

/**
 * A robot to name, as one choice among the roster with "none" first: the fleet then picks. A row
 * carries the robot's mode, status and payload mark, the facts that decide whether to name it.
 */
const RobotPinList = memo(function RobotPinList({
  label,
  tag,
  value,
  onChange,
  roster,
  alarms,
  noneBlocked,
  dataAttr,
}: {
  label: string;
  tag?: string;
  /** The named serial; `''` = none. */
  value: string;
  onChange: (serial: string) => void;
  roster: Array<Robot & { serialNumber: string }>;
  alarms: AlarmLive[];
  /** Why "none" cannot be chosen; the row then stays visible and disabled. */
  noneBlocked?: string;
  dataAttr: string;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const rows: Array<{ serial: string } | (Robot & { serialNumber: string })> = [{ serial: '' }, ...roster];
  const noneOpen = noneBlocked === undefined;
  // The group's one tab stop: the chosen row, or the first that can be chosen.
  const chosen = (value !== '' || noneOpen) && rows.some((r) => ('robotId' in r ? r.serialNumber : r.serial) === value);
  const tabStop = chosen ? value : noneOpen ? '' : (roster[0]?.serialNumber ?? '');
  return (
    <Stack spacing={0.875}>
      <FieldLabel text={label} tag={tag} />
      <Box
        role="radiogroup"
        aria-label={label}
        onKeyDown={(e) => moveFocusInList(e, 'radio')?.click()}
        sx={{
          maxHeight: 208,
          overflowY: 'auto',
          border: '1px solid',
          borderColor: 'divider',
          borderRadius: 2,
        }}
      >
        {rows.map((row) => {
          const rowSerial = 'robotId' in row ? row.serialNumber : row.serial;
          const isNone = rowSerial === '';
          const blocked = isNone && noneBlocked !== undefined;
          const on = value === rowSerial && !blocked;
          const robot = 'robotId' in row ? row : null;
          const tone = robot?.status ? (STATUS_TONE[robot.status] ?? 'disabled') : 'disabled';
          const mark = robot && modeIsTrustworthy(robot.runState) ? modeMark(robot.mode) : null;
          const markColor = mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);
          const payload = robot ? payloadMark(robotPayload(robot, alarms)) : null;
          return (
            <Tooltip key={rowSerial || '__none__'} title={blocked ? noneBlocked : ''}>
              <Stack
                role="radio"
                aria-checked={on}
                aria-disabled={blocked || undefined}
                tabIndex={rowSerial === tabStop ? 0 : -1}
                {...{ [dataAttr]: rowSerial || 'none' }}
                direction="row"
                alignItems="center"
                spacing={1.125}
                onClick={() => {
                  if (!blocked) onChange(rowSerial);
                }}
                onKeyDown={(e) => activateOnKey(e, () => !blocked && onChange(rowSerial))}
                sx={{
                  ...FOCUS_RING,
                  px: 1.25,
                  py: 1,
                  cursor: blocked ? 'not-allowed' : 'pointer',
                  opacity: blocked ? 0.45 : 1,
                  borderBottom: '1px solid',
                  borderColor: 'divider',
                  bgcolor: on ? alpha(theme.palette.primary.main, 0.1) : 'transparent',
                  '&:last-of-type': { borderBottom: 'none' },
                }}
              >
                <Box
                  sx={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    width: 16,
                    height: 16,
                    flex: 'none',
                    borderRadius: '50%',
                    border: '1px solid',
                    borderColor: on ? 'primary.main' : 'divider',
                  }}
                >
                  {on && <Box sx={{ width: 8, height: 8, borderRadius: '50%', bgcolor: 'primary.main' }} />}
                </Box>
                {isNone || !robot ? (
                  <Typography sx={{ fontSize: fs.label, color: 'text.secondary' }}>
                    {t('order.move.pinNone')}
                  </Typography>
                ) : (
                  <>
                    <Typography
                      sx={{ fontSize: fs.label, fontWeight: 700, fontVariantNumeric: 'tabular-nums', flex: 'none' }}
                    >
                      {robot.serialNumber}
                    </Typography>
                    {mark && markColor && (
                      <Box
                        component="span"
                        sx={{
                          flex: 'none',
                          px: 0.625,
                          height: 16,
                          lineHeight: '16px',
                          borderRadius: 0.75,
                          fontSize: fs.badge,
                          fontWeight: 600,
                          bgcolor: markColor,
                          color: 'common.white',
                        }}
                      >
                        {t(mark.labelKey)}
                      </Box>
                    )}
                    {payload && <PayloadChip mark={payload} />}
                    <Box sx={{ flex: 1 }} />
                    <Chip
                      label={robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
                      color={tone === 'disabled' ? 'default' : tone}
                      variant={tone === 'disabled' ? 'outlined' : 'filled'}
                      sx={{ flex: 'none', height: 20, fontSize: fs.badge }}
                    />
                  </>
                )}
              </Stack>
            </Tooltip>
          );
        })}
      </Box>
    </Stack>
  );
});

/** Location select: picks one place from the mixed zone and equipment list. */
function LocationSelect({
  value,
  onChange,
  options,
  placeholder,
  emptyHint,
  dataAttr,
  name = placeholder,
}: {
  value: string;
  onChange: (id: string) => void;
  options: LocationOption[];
  placeholder: string;
  emptyHint: string;
  dataAttr: string;
  /** What a reader hears the field called; the label drawn above it is not tied to it. */
  name?: string;
}) {
  const empty = options.length === 0;
  return (
    <TextField
      select
      fullWidth
      value={value}
      helperText={empty ? emptyHint : undefined}
      onChange={(e) => onChange(e.target.value)}
      slotProps={{
        select: { displayEmpty: true, SelectDisplayProps: { 'aria-label': name } as never },
        htmlInput: { [dataAttr]: true },
      }}
    >
      <MenuItem value="">
        <Typography component="span" sx={{ color: 'probe.textFaint', fontSize: fs.body }}>
          {placeholder}
        </Typography>
      </MenuItem>
      {options.map((o) => (
        <MenuItem key={o.id} value={o.id}>
          {o.label}
        </MenuItem>
      ))}
      {/* A picked place the list no longer holds (the overlay is dropped while the dialog closes, or a
          world swap removed it) stays readable instead of the field going blank. */}
      {value && !options.some((o) => o.id === value) && <MenuItem value={value}>{value}</MenuItem>}
    </TextField>
  );
}

export interface OrderDialogProps {
  open: boolean;
  onClose: () => void;
  /** Live roster used to pick targets, in the roster's own vocabulary (serial, mode, status). */
  robots: Robot[];
  /** Live solution id; the location list (zones, equipment) comes from its overlay. */
  solutionId: string | null;
  /** Called on a successful submit with a one-line notice for the operations panel. */
  onSubmitted: (notice: string) => void;
  /** Standing alarms; a robot row reads its payload mismatch from them. */
  alarms?: AlarmLive[];
}

/**
 * Monitoring "add order" dialog.
 *
 * Four tabs share one dialog, and values survive switching tabs. The **job template** tab picks a
 * template and fills its placeholders (`{…}`); the server derives the placeholder list from the
 * skeleton and sends it along (the console never parses), so one input appears per placeholder.
 * Rejections are decided by the server on submit and shown in place, while omissions the screen
 * already knows (an empty placeholder, for example) are caught without a round trip.
 */
function OrderDialog({
  open,
  onClose,
  robots,
  solutionId,
  onSubmitted,
  alarms = NO_ALARMS,
}: OrderDialogProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();

  // A software update installs on robot hosts: Administrator and above, the same rung as the
  // server's gate on `POST /orders` and Solution's host install. Without it the tab is hidden (a
  // missing permission hides rather than disables) and the dialog opens on the first tab.
  const canSw = usePermission('solution:write');
  const kinds = useMemo(() => ORDER_KINDS.filter((k) => k !== 'sw' || canSw), [canSw]);
  const defaultKind: OrderKind = canSw ? 'sw' : 'carry';
  const [kind, setKind] = useState<OrderKind>(defaultKind);
  // Software update tab
  const [lineId, setLineId] = useState('');
  const [releaseId, setReleaseId] = useState('');
  const [targets, setTargets] = useState<string[]>([]);
  const [serial, setSerial] = useState('');
  // Move tab
  const [moveDest, setMoveDest] = useState('');
  const [moveRobot, setMoveRobot] = useState(''); // '' = no robot named (Fleet assigns one)
  // Transport tab
  const [carryOrigin, setCarryOrigin] = useState('');
  const [carryDest, setCarryDest] = useState('');
  const [carryPayload, setCarryPayload] = useState('');
  // Job template tab
  const [jobTemplateId, setJobTemplateId] = useState('');
  const [jobBindings, setJobBindings] = useState<Record<string, string>>({});
  const [jobRobot, setJobRobot] = useState(''); // '' = no robot named (Fleet assigns one)
  // Shared
  const [rejects, setRejects] = useState<string[]>([]);
  const [submitting, setSubmitting] = useState(false);

  const [lines, setLines] = useState<ReleaseLine[]>([]);
  const [loadError, setLoadError] = useState(false);
  const [payloads, setPayloads] = useState<Payload[]>([]);
  const [jobTemplates, setJobTemplates] = useState<JobTemplate[]>([]);

  // Locations come from the live solution's overlay (the zones and equipment the map draws); a
  // dedicated location catalogue, once it exists, only changes the list source. Nothing is read while the dialog is closed, to avoid duplicating
  // the map's own read.
  const overlay = useOverlayDocument(open && solutionId ? solutionId : undefined);
  const locations = useMemo<LocationOption[]>(() => {
    const zones = overlay.doc.zones.map((z) => ({
      id: z.id,
      label: `${t('order.loc.zone')} · ${z.id} ${z.name}`,
    }));
    const equips = overlay.doc.equipments.map((e) => ({
      id: e.id,
      label: `${t('order.loc.equipment')} · ${e.id} ${e.label ?? e.equipment_type}`,
    }));
    return [...zones, ...equips];
  }, [overlay.doc, t]);
  const locLabel = useCallback(
    (id: string) => locations.find((l) => l.id === id)?.label ?? id,
    [locations],
  );

  // Target candidates are robots with a known serial (the server joins on serial), in roster order.
  const rosterNow = useMemo(
    () => robots.filter((r): r is Robot & { serialNumber: string } => r.serialNumber !== null),
    [robots],
  );
  const roster = useStableValue(rosterNow, sameRosterView);
  const fleetSerials = useMemo(() => new Set(roster.map((r) => r.serialNumber)), [roster]);
  const pickMoveRobot = useCallback((serial: string) => {
    setMoveRobot(serial);
    setRejects([]);
  }, []);
  const pickJobRobot = useCallback((serial: string) => {
    setJobRobot(serial);
    setRejects([]);
  }, []);

  const reset = useCallback(() => {
    setKind(defaultKind);
    setLineId('');
    setReleaseId('');
    setTargets([]);
    setSerial('');
    setMoveDest('');
    setMoveRobot('');
    setCarryOrigin('');
    setCarryDest('');
    setCarryPayload('');
    setJobTemplateId('');
    setJobBindings({});
    setJobRobot('');
    setRejects([]);
  }, [defaultKind]);

  // On open, read the release catalogue and the payload list once. Each `/sw-releases` row carries
  // line (package), version and release_id, so the line list comes from here too. Payloads come from
  // master data `/payloads`.
  useEffect(() => {
    if (!open) return;
    reset();
    setLoadError(false);
    let alive = true;
    fetchAllPages<SwRelease>('/sw-releases', { sort: 'created_at:desc' })
      .then((releases) => {
        if (!alive) return;
        const byPackage = new Map<string, ReleaseLine>();
        for (const rel of releases) {
          const line = byPackage.get(rel.package_id) ?? {
            id: rel.package_id,
            name: rel.package_name,
            versions: [],
          };
          line.versions.push({ version: rel.version, releaseId: rel.id });
          byPackage.set(rel.package_id, line);
        }
        setLines([...byPackage.values()]);
      })
      .catch(() => {
        if (alive) setLoadError(true);
      });
    fetchAllPages<Payload>('/payloads', { sort: 'name:asc' })
      .then((rows) => {
        if (alive) setPayloads(rows);
      })
      .catch(() => {
        if (alive) setPayloads([]);
      });
    // Job template master data: each row carries its derived `placeholders` (extracted by the server;
    // the console never parses). One input appears per placeholder of the chosen template.
    fetchAllPages<JobTemplate>('/job-templates', { sort: 'name:asc' })
      .then((rows) => {
        if (alive) setJobTemplates(rows);
      })
      .catch(() => {
        if (alive) setJobTemplates([]);
      });
    return () => {
      alive = false;
    };
  }, [open, reset]);

  const currentLine = useMemo(() => lines.find((l) => l.id === lineId) ?? null, [lines, lineId]);

  const currentJobTemplate = useMemo(
    () => jobTemplates.find((jt) => jt.id === jobTemplateId) ?? null,
    [jobTemplates, jobTemplateId],
  );
  // Placeholders of the chosen template (server-derived); a template without any is submitted as is.
  const jobPlaceholders = useMemo(
    () => currentJobTemplate?.placeholders ?? [],
    [currentJobTemplate],
  );

  const toggleTarget = useCallback((id: string) => {
    setRejects([]);
    setTargets((cur) => (cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id]));
  }, []);

  const addSerial = useCallback(() => {
    const raw = serial.trim().toUpperCase();
    if (!raw) return;
    setSerial('');
    setRejects([]);
    setTargets((cur) => (cur.includes(raw) ? cur : [...cur, raw]));
  }, [serial]);

  // Serials typed in directly that are not in the roster; shown as chips removable with X.
  const extraChips = useMemo(
    () => targets.filter((id) => !fleetSerials.has(id)),
    [targets, fleetSerials],
  );

  // Transport with origin = destination is caught inline before submitting; it never reaches the server.
  const carrySameLocation = carryOrigin !== '' && carryOrigin === carryDest;

  const submit = useCallback(async () => {
    const local: string[] = [];

    // Per-kind screen-side validation and wire body assembly.
    let body: Parameters<typeof submitOrder>[0] | null = null;
    let sw: { line: ReleaseLine; version: string } | null = null;

    if (kind === 'sw') {
      const line = currentLine;
      if (!line || !releaseId) local.push(t('order.reject.releaseRequired'));
      if (targets.length === 0) local.push(t('order.reject.targetRequired'));
      // Serials not in the fleet are known to the screen and caught per robot (typos in direct input).
      for (const id of targets) {
        if (!fleetSerials.has(id)) local.push(t('order.reject.unknownRobot', { serial: id }));
      }
      if (local.length === 0 && line) {
        sw = { line, version: line.versions.find((v) => v.releaseId === releaseId)?.version ?? '' };
      }
    } else if (kind === 'move') {
      if (!moveDest) local.push(t('order.reject.destRequired'));
      if (local.length === 0) {
        body = { kind: 'move', destination: moveDest, robot: moveRobot || undefined };
      }
    } else if (kind === 'carry') {
      if (!carryOrigin) local.push(t('order.reject.originRequired'));
      if (!carryDest) local.push(t('order.reject.destRequired'));
      if (!carryPayload) local.push(t('order.reject.payloadRequired'));
      if (carrySameLocation) local.push(t('order.reject.sameLocation'));
      if (local.length === 0) {
        body = { kind: 'transport', origin: carryOrigin, destination: carryDest, payload_type: carryPayload };
      }
    } else if (kind === 'job') {
      if (!jobTemplateId) local.push(t('order.reject.templateRequired'));
      // Every placeholder needs a value; Fleet would reject an empty one as Unbound, so catch it first.
      for (const name of jobPlaceholders) {
        if (!(jobBindings[name] ?? '').trim()) local.push(t('order.reject.bindingRequired', { name }));
      }
      // Fleet refuses it as DropWithoutRobot; the screen already knows (ADR-035).
      if (currentJobTemplate?.starts_with_drop && !jobRobot) local.push(t('order.reject.dropWithoutRobot'));
      if (local.length === 0) {
        const filled: Record<string, string> = {};
        for (const name of jobPlaceholders) filled[name] = jobBindings[name].trim();
        body = {
          kind: 'job_template',
          template_id: jobTemplateId,
          bindings: filled,
          robot: jobRobot || undefined,
        };
      }
    }

    if (local.length > 0) {
      setRejects(local);
      return;
    }

    const token = currentFleetToken();
    if (!token) {
      setRejects([t('order.reject.noSession')]);
      return;
    }

    setSubmitting(true);
    try {
      const receipt = sw
        ? await submitSwUpdateOrder({ releaseId, robots: targets }, token)
        : await submitOrder(body!, token);
      if (receipt.accepted) {
        if (sw) {
          onSubmitted(
            t('order.notice.sw', {
              line: sw.line.name,
              version: sw.version,
              count: receipt.missionCount ?? targets.length,
            }),
          );
        } else if (kind === 'move') {
          onSubmitted(t('order.notice.move', { dest: locLabel(moveDest) }));
        } else if (kind === 'job') {
          onSubmitted(t('order.notice.job', { template: currentJobTemplate?.name ?? '' }));
        } else {
          onSubmitted(
            t('order.notice.carry', { origin: locLabel(carryOrigin), dest: locLabel(carryDest) }),
          );
        }
        onClose();
      } else {
        setRejects([rejectionSentence(t, receipt.rejection)]);
      }
    } catch (e) {
      setRejects([t('order.reject.network', { detail: e instanceof Error ? e.message : '' })]);
    } finally {
      setSubmitting(false);
    }
  }, [
    kind,
    currentLine,
    releaseId,
    targets,
    fleetSerials,
    moveDest,
    moveRobot,
    carryOrigin,
    carryDest,
    carryPayload,
    carrySameLocation,
    jobTemplateId,
    jobPlaceholders,
    jobBindings,
    jobRobot,
    currentJobTemplate,
    locLabel,
    onClose,
    onSubmitted,
    t,
  ]);

  // Rejection box: the verdict returned on submit lands here.
  const rejectsBox = rejects.length > 0 && (
    <Stack
      data-order-rejects
      spacing={0.75}
      sx={{
        p: '10px 12px',
        borderRadius: 2,
        bgcolor: 'probe.errorBg',
        border: '1px solid',
        borderColor: 'probe.errorBorder',
      }}
    >
      {rejects.map((msg, i) => (
        <Stack key={i} direction="row" alignItems="flex-start" spacing={0.875}>
          <WarnIcon sx={{ fontSize: 14, color: 'error.main', mt: '1px', flex: 'none' }} />
          <Typography sx={{ fontSize: fs.caption, lineHeight: 1.5, color: 'probe.errorText' }}>{msg}</Typography>
        </Stack>
      ))}
    </Stack>
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth="xs"
      fullWidth
      slotProps={{ paper: { sx: { borderRadius: 2.75, width: 520, maxWidth: '100%' } } }}
    >
      {/* Head */}
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        sx={{ px: 2.25, pt: 2, pb: 1.25 }}
      >
        <Typography sx={{ fontSize: fs.panelTitle, fontWeight: 700 }}>{t('order.title')}</Typography>
        <IconButton
          onClick={onClose}
          aria-label={t('order.cancel')}
          sx={{ width: 26, height: 26, borderRadius: '7px', border: '1px solid', borderColor: 'divider' }}
        >
          <CloseIcon sx={{ fontSize: 15 }} />
        </IconButton>
      </Stack>

      {/* Order kind tabs, the same tab row as the detail cards; values survive switching tabs. */}
      <Tabs
        value={kind}
        onChange={(_, next: typeof kind) => {
          setKind(next);
          setRejects([]);
        }}
        sx={{ px: 1.25, minHeight: 40, borderBottom: 1, borderColor: 'divider', flex: 'none' }}
      >
        {kinds.map((k) => (
          <Tab
            key={k}
            value={k}
            data-order-kind={k}
            label={t(`order.kind.${k}`)}
            sx={{ minHeight: 40, py: 0, fontSize: fs.label, fontWeight: 700 }}
          />
        ))}
      </Tabs>

      {/* Body */}
      <Box sx={{ px: 2.25, py: 2, display: 'flex', flexDirection: 'column', gap: 2, overflowY: 'auto' }}>
        <>
          {rejectsBox}

            {kind === 'sw' && (
              <>
                {/* Release = line, then version */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.release')} />
                  <Box sx={{ display: 'grid', gridTemplateColumns: '1.4fr 1fr', gap: 1 }}>
                    <TextField
                      select
                      value={lineId}
                      error={loadError}
                      helperText={loadError ? t('order.loadError') : undefined}
                      onChange={(e) => {
                        setLineId(e.target.value);
                        setReleaseId('');
                        setRejects([]);
                      }}
                      slotProps={{
                        select: { displayEmpty: true, SelectDisplayProps: { 'aria-label': t('order.selectLine') } as never },
                        htmlInput: { 'data-order-line': true },
                      }}
                    >
                      <MenuItem value="">
                        <Typography component="span" sx={{ color: 'probe.textFaint', fontSize: fs.body }}>
                          {t('order.selectLine')}
                        </Typography>
                      </MenuItem>
                      {lines.map((l) => (
                        <MenuItem key={l.id} value={l.id}>
                          {l.name}
                        </MenuItem>
                      ))}
                    </TextField>
                    <TextField
                      select
                      value={releaseId}
                      disabled={!currentLine}
                      onChange={(e) => {
                        setReleaseId(e.target.value);
                        setRejects([]);
                      }}
                      slotProps={{
                        select: { displayEmpty: true, SelectDisplayProps: { 'aria-label': t('order.selectVersion') } as never },
                        htmlInput: { 'data-order-version': true },
                      }}
                    >
                      <MenuItem value="">
                        <Typography component="span" sx={{ color: 'probe.textFaint', fontSize: fs.body }}>
                          {t('order.selectVersion')}
                        </Typography>
                      </MenuItem>
                      {(currentLine?.versions ?? []).map((v) => (
                        <MenuItem key={v.releaseId} value={v.releaseId}>
                          {v.version}
                        </MenuItem>
                      ))}
                    </TextField>
                  </Box>
                </Stack>

                {/* Target robots = checklist plus direct serial input */}
                <Stack spacing={0.875}>
                  <Stack direction="row" alignItems="center" spacing={0.875}>
                    <Typography sx={{ fontSize: fs.label, fontWeight: 700, color: 'text.secondary' }}>
                      {t('order.targets')}
                    </Typography>
                    <Box
                      sx={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        height: 17,
                        px: 0.75,
                        borderRadius: '9px',
                        fontSize: fs.badge,
                        fontWeight: 700,
                        bgcolor: targets.length
                          ? alpha(theme.palette.primary.main, 0.14)
                          : 'action.hover',
                        color: targets.length ? 'primary.main' : 'text.secondary',
                      }}
                    >
                      {t('order.targetCount', { count: targets.length })}
                    </Box>
                  </Stack>

                  <Box
                    role="listbox"
                    aria-label={t('order.targets')}
                    aria-multiselectable
                    onKeyDown={(e) => moveFocusInList(e, 'option')}
                    sx={{
                      maxHeight: 200,
                      overflowY: 'auto',
                      border: '1px solid',
                      borderColor: 'divider',
                      borderRadius: 2,
                    }}
                  >
                    {roster.map((robot, i) => {
                      const on = targets.includes(robot.serialNumber);
                      const tone = robot.status ? (STATUS_TONE[robot.status] ?? 'disabled') : 'disabled';
                      const mark = modeIsTrustworthy(robot.runState) ? modeMark(robot.mode) : null;
                      const markColor =
                        mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);
                      return (
                        <Stack
                          key={robot.robotId}
                          role="option"
                          aria-selected={on}
                          tabIndex={i === 0 ? 0 : -1}
                          direction="row"
                          alignItems="center"
                          spacing={1.125}
                          onClick={() => toggleTarget(robot.serialNumber)}
                          onKeyDown={(e) => activateOnKey(e, () => toggleTarget(robot.serialNumber))}
                          sx={{
                            ...FOCUS_RING,
                            px: 1.25,
                            py: 1,
                            cursor: 'pointer',
                            borderBottom: '1px solid',
                            borderColor: 'divider',
                            bgcolor: on ? alpha(theme.palette.primary.main, 0.1) : 'transparent',
                            '&:last-of-type': { borderBottom: 'none' },
                          }}
                        >
                          <Box
                            sx={{
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'center',
                              width: 16,
                              height: 16,
                              flex: 'none',
                              borderRadius: '4px',
                              border: '1px solid',
                              borderColor: on ? 'primary.main' : 'divider',
                              bgcolor: on ? 'primary.main' : 'transparent',
                              color: 'primary.contrastText',
                              fontSize: fs.tag,
                              lineHeight: 1,
                            }}
                          >
                            {on ? '✓' : ''}
                          </Box>
                          <Typography
                            sx={{
                              fontSize: fs.label,
                              fontWeight: 700,
                              fontVariantNumeric: 'tabular-nums',
                              flex: 'none',
                            }}
                          >
                            {robot.serialNumber}
                          </Typography>
                          {mark && markColor && (
                            <Box
                              component="span"
                              sx={{
                                flex: 'none',
                                px: 0.625,
                                height: 16,
                                lineHeight: '16px',
                                borderRadius: 0.75,
                                fontSize: fs.badge,
                                fontWeight: 600,
                                bgcolor: markColor,
                                color: 'common.white',
                              }}
                            >
                              {t(mark.labelKey)}
                            </Box>
                          )}
                          <Box sx={{ flex: 1 }} />
                          <Chip
                            label={robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
                            color={tone === 'disabled' ? 'default' : tone}
                            variant={tone === 'disabled' ? 'outlined' : 'filled'}
                            sx={{ flex: 'none', height: 20, fontSize: fs.badge }}
                          />
                        </Stack>
                      );
                    })}
                  </Box>

                  <Stack direction="row" spacing={0.75}>
                    <TextField
                      fullWidth
                      value={serial}
                      placeholder={t('order.serialPlaceholder')}
                      onChange={(e) => setSerial(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault();
                          addSerial();
                        }
                      }}
                      slotProps={{ htmlInput: { 'data-order-serial': true } }}
                    />
                    <Button
                      variant="outlined" color="inherit"
                      onClick={addSerial}
                      startIcon={<AddIcon />}
                      sx={{ flex: 'none' }}
                    >
                      {t('order.serialAdd')}
                    </Button>
                  </Stack>

                  {extraChips.length > 0 && (
                    <Stack direction="row" spacing={0.75} sx={{ flexWrap: 'wrap', gap: 0.75 }}>
                      {extraChips.map((id) => (
                        <Chip
                          key={id}
                          label={id}
                          onDelete={() => setTargets((cur) => cur.filter((x) => x !== id))}
                          deleteIcon={<CloseSmIcon />}
                          variant="outlined"
                          sx={{ height: 22, fontSize: fs.tag, fontVariantNumeric: 'tabular-nums' }}
                        />
                      ))}
                    </Stack>
                  )}
                </Stack>
              </>
            )}

            {kind === 'move' && (
              <>
                {/* Destination = location dropdown */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.move.destination')} />
                  <LocationSelect
                    value={moveDest}
                    onChange={(id) => {
                      setMoveDest(id);
                      setRejects([]);
                    }}
                    options={locations}
                    placeholder={t('order.selectLocation')}
                    name={t('order.move.destination')}
                    emptyHint={t('order.noLocations')}
                    dataAttr="data-order-dest"
                  />
                </Stack>

                {/* Named robot = radio (single), with "none" first as the default */}
                <RobotPinList
                  label={t('order.move.pin')}
                  value={moveRobot}
                  onChange={pickMoveRobot}
                  roster={roster}
                  alarms={alarms}
                  dataAttr="data-order-move-robot"
                />
              </>
            )}

            {kind === 'carry' && (
              <>
                {/* Origin to destination = two selects on one line (the arrow stands for the two-leg plan) */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.carry.route')} />
                  <Stack direction="row" alignItems="flex-start" spacing={0.75}>
                    <LocationSelect
                      value={carryOrigin}
                      onChange={(id) => {
                        setCarryOrigin(id);
                        setRejects([]);
                      }}
                      options={locations}
                      placeholder={t('order.carry.selectOrigin')}
                      emptyHint={t('order.noLocations')}
                      dataAttr="data-order-origin"
                    />
                    <Typography sx={{ fontSize: fs.pageTitle, color: 'probe.textFaint', lineHeight: '40px', flex: 'none' }}>
                      →
                    </Typography>
                    <LocationSelect
                      value={carryDest}
                      onChange={(id) => {
                        setCarryDest(id);
                        setRejects([]);
                      }}
                      options={locations}
                      placeholder={t('order.carry.selectDest')}
                      emptyHint={t('order.noLocations')}
                      dataAttr="data-order-dest"
                    />
                  </Stack>
                  {carrySameLocation && (
                    <Stack direction="row" alignItems="center" spacing={0.75} data-order-same-location>
                      <WarnIcon sx={{ fontSize: 13, color: 'error.main', flex: 'none' }} />
                      <Typography sx={{ fontSize: fs.help, color: 'probe.errorText' }}>
                        {t('order.reject.sameLocation')}
                      </Typography>
                    </Stack>
                  )}
                </Stack>

                {/* Payload = master data dropdown */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.carry.payload')} />
                  <TextField
                    select
                    fullWidth
                    value={carryPayload}
                    helperText={payloads.length === 0 ? t('order.carry.noPayloads') : undefined}
                    onChange={(e) => {
                      setCarryPayload(e.target.value);
                      setRejects([]);
                    }}
                    slotProps={{ select: { displayEmpty: true }, htmlInput: { 'data-order-payload': true } }}
                  >
                    <MenuItem value="">
                      <Typography component="span" sx={{ color: 'probe.textFaint', fontSize: fs.body }}>
                        {t('order.carry.selectPayload')}
                      </Typography>
                    </MenuItem>
                    {payloads.map((p) => (
                      <MenuItem key={p.id} value={p.name}>
                        {p.name}
                      </MenuItem>
                    ))}
                  </TextField>
                </Stack>
              </>
            )}

            {kind === 'job' && (
              <>
                {/* Job template = master data dropdown */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.job.template')} />
                  <TextField
                    select
                    fullWidth
                    value={jobTemplateId}
                    helperText={jobTemplates.length === 0 ? t('order.job.noTemplates') : undefined}
                    onChange={(e) => {
                      setJobTemplateId(e.target.value);
                      setJobBindings({});
                      setJobRobot('');
                      setRejects([]);
                    }}
                    slotProps={{ select: { displayEmpty: true }, htmlInput: { 'data-order-template': true } }}
                  >
                    <MenuItem value="">
                      <Typography component="span" sx={{ color: 'probe.textFaint', fontSize: fs.body }}>
                        {t('order.job.selectTemplate')}
                      </Typography>
                    </MenuItem>
                    {jobTemplates.map((jt) => (
                      <MenuItem key={jt.id} value={jt.id}>
                        {jt.name}
                      </MenuItem>
                    ))}
                  </TextField>
                </Stack>

                {/*
                 * Placeholders: one input per {…} of the chosen template. The list is server-derived and the
                 * console never parses; a template without placeholders is submitted as is.
                 */}
                {currentJobTemplate &&
                  (jobPlaceholders.length > 0 ? (
                    <Stack spacing={0.875}>
                      <FieldLabel text={t('order.job.bindings')} />
                      {jobPlaceholders.map((name) => (
                        <TextField
                          key={name}
                          fullWidth
                          label={name}
                          value={jobBindings[name] ?? ''}
                          onChange={(e) => {
                            const v = e.target.value;
                            setJobBindings((cur) => ({ ...cur, [name]: v }));
                            setRejects([]);
                          }}
                          slotProps={{ htmlInput: { 'data-order-binding': name } }}
                        />
                      ))}
                    </Stack>
                  ) : (
                    <Typography
                      data-order-no-bindings
                      sx={{ fontSize: fs.caption, color: 'text.secondary' }}
                    >
                      {t('order.job.noBindings')}
                    </Typography>
                  ))}

                {/*
                 * Named robot, last: the list grows with the fleet. A template whose first pick or drop is
                 * a drop carries a payload already aboard some robot, so naming it is required.
                 */}
                {currentJobTemplate && (
                  <RobotPinList
                    label={t('order.move.pin')}
                    tag={t(currentJobTemplate.starts_with_drop ? 'order.job.pinRequired' : 'order.job.pinOptional')}
                    value={jobRobot}
                    onChange={pickJobRobot}
                    roster={roster}
                    alarms={alarms}
                    noneBlocked={currentJobTemplate.starts_with_drop ? t('payload.pinRequired') : undefined}
                    dataAttr="data-order-job-robot"
                  />
                )}
              </>
            )}
          </>
      </Box>

      {/* Footer */}
      <Stack
        direction="row"
        justifyContent="flex-end"
        spacing={1}
        sx={{ px: 2.25, py: 1.5, borderTop: '1px solid', borderColor: 'divider' }}
      >
        <Button variant="outlined" color="inherit" onClick={onClose} sx={{ minWidth: 72 }}>
          {t('order.cancel')}
        </Button>
        <Button data-order-submit variant="contained" onClick={submit} disabled={submitting}>
          {t('order.submit')}
        </Button>
      </Stack>
    </Dialog>
  );
}

/**
 * A closed dialog shows nothing, so the frames that arrive while it is closed do not render it; it
 * takes the current props again when it opens.
 */
export default memo(OrderDialog, (prev, next) => !prev.open && !next.open);
