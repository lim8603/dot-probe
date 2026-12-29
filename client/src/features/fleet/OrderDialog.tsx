import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import {
  Box,
  Button,
  Chip,
  Dialog,
  IconButton,
  Stack,
  Tab,
  Tabs,
  TextField,
  Typography,
} from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import {
  Cancel as CloseSmIcon,
  Close as CloseIcon,
  Warning as WarnIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { currentFleetToken } from '../../api/client';
import EmptyState from '../../components/EmptyState';
import PickField from '../../components/master/PickField';
import SourceChoice from '../../components/master/SourceChoice';
import { usePermission } from '../auth/usePermission';
import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/types';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { useStableValue } from '../../hooks/useStableValue';
import type { AlarmLive, Robot } from './fleetTypes';
import { RobotCheckList, RobotPinList, type NamedRobot } from './orderRobotLists';
import { submitOrder, submitSwUpdateOrder } from './orderApi';
import { pickOf, resolveTarget, stillListed, toggleTarget, type OrderTarget, type PickedRobot } from './orderTargets';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { rejectionSentence } from './alarmText';
import { rememberTemplate, storedRecentTemplates } from './recentJobTemplates';
import { fs } from '../../theme/tokens';

type SwRelease = components['schemas']['SwRelease'];
type Payload = components['schemas']['Payload'];
type JobTemplate = components['schemas']['JobTemplate'];
type SwInstance = components['schemas']['SwInstance'];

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

/** Tabs in display order: the everyday order first, software update, the most specialized, last. */
const ORDER_KINDS = ['order', 'job', 'sw'] as const;
type OrderKind = (typeof ORDER_KINDS)[number];

/** The two plain orders of the first tab. */
const HAULS = ['carry', 'move'] as const;
type Haul = (typeof HAULS)[number];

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
        r.load === s.load &&
        r.deck === s.deck
      );
    })
  );
}

/**
 * One of the dialog's two columns. It scrolls by itself when its fields outgrow the fixed height;
 * stacked in a narrow window, the body scrolls instead.
 */
function Column({ children, divided = false }: { children: ReactNode; divided?: boolean }) {
  return (
    <Stack
      spacing={1.5}
      sx={{
        minWidth: 0,
        minHeight: 0,
        px: 2.25,
        py: 2,
        overflowY: { sm: 'auto' },
        // Width, style and colour apart: a `border` shorthand under a breakpoint would reset the colour.
        ...(divided && {
          borderStyle: 'solid',
          borderColor: 'divider',
          borderWidth: 0,
          borderLeftWidth: { sm: 1 },
          borderTopWidth: { xs: 1, sm: 0 },
        }),
      }}
    >
      {children}
    </Stack>
  );
}

/** A labelled group of controls. */
function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <Stack spacing={0.875}>
      <FieldLabel text={label} />
      {children}
    </Stack>
  );
}

/** Robots a refused order is named by before the rest are counted, so its name stays short. */
const NAMED_ROBOTS_SHOWN = 3;

/** Location field: picks one place from the mixed zone and equipment list, by typing part of it. */
function LocationSelect({
  value,
  onChange,
  options,
  placeholder,
  emptyHint,
  readError,
  loading,
  dataAttr,
  name = placeholder,
}: {
  value: string;
  onChange: (id: string) => void;
  options: LocationOption[];
  placeholder: string;
  emptyHint: string;
  /** Said instead of `emptyHint` when the list could not be read. */
  readError?: string;
  /** The list is still being read, so an empty one says nothing yet. */
  loading: boolean;
  dataAttr: string;
  /** What a reader hears the field called; the label drawn above it is not tied to it. */
  name?: string;
}) {
  const { t } = useTranslation('fleet');
  return (
    <PickField
      value={value}
      onChange={onChange}
      options={options}
      name={name}
      placeholder={placeholder}
      noOptionsText={t(loading ? 'order.listLoading' : 'order.noPick')}
      error={readError !== undefined}
      helperText={readError ?? (options.length === 0 && !loading ? emptyHint : undefined)}
      dataAttr={dataAttr}
    />
  );
}

export interface OrderDialogProps {
  open: boolean;
  onClose: () => void;
  /**
   * Roster used to pick targets, in the roster's own vocabulary (serial, mode, status). Always the
   * live one: an order goes out now, under the serials robots have now.
   */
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
 * Every kind of order shares one frame of one size and two columns: on the left what is ordered,
 * on the right which robot, so what is picked and what is sent are in view together and nothing is
 * a step away. Transport and move share the first tab and its one named robot, so a robot picked to
 * try out keeps its place when the order switches between carrying and moving; none named = the
 * fleet assigns one. Values survive switching tabs and choices.
 * The **job template** tab picks a template and fills its placeholders (`{…}`); the server derives the placeholder list from the
 * skeleton and sends it along (the console never parses), so one input appears per placeholder.
 * The templates last ordered from this browser sit at the foot of the column for a quick pick.
 * The **software update** tab draws each robot's installed version of the chosen line and finds
 * robots by version, so the robots still on an old one are found and taken at once.
 * Rejections are decided by the server on submit and shown in place, while omissions the screen
 * already knows (an empty placeholder, for example) are caught without a round trip.
 */
function OrderForm({
  open,
  onClose,
  robots,
  solutionId,
  onSubmitted,
  alarms = NO_ALARMS,
}: OrderDialogProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const dispatch = useAppDispatch();

  // A software update installs on robot hosts: Administrator and above, the same rung as the
  // server's gate on `POST /orders` and Solution's host install. Without it the tab is hidden (a
  // missing permission hides rather than disables).
  const canSw = usePermission('solution:write');
  const kinds = useMemo(() => ORDER_KINDS.filter((k) => k !== 'sw' || canSw), [canSw]);
  const [kind, setKind] = useState<OrderKind>('order');
  const [haul, setHaul] = useState<Haul>('carry');
  // Software update tab
  const [lineId, setLineId] = useState('');
  const [releasePick, setReleaseId] = useState('');
  const [targets, setTargets] = useState<OrderTarget[]>([]);
  // Order tab: transport and move name one robot between them.
  const [haulRobot, setHaulRobot] = useState<PickedRobot | null>(null); // null = no robot named (Fleet assigns one)
  // Move
  const [movePick, setMoveDest] = useState('');
  // Transport
  const [originPick, setCarryOrigin] = useState('');
  const [destPick, setCarryDest] = useState('');
  const [payloadPick, setCarryPayload] = useState('');
  // Job template tab
  const [templatePick, setJobTemplateId] = useState('');
  const [jobBindings, setJobBindings] = useState<Record<string, string>>({});
  const [jobRobot, setJobRobot] = useState<PickedRobot | null>(null); // null = no robot named (Fleet assigns one)
  // Shared
  const [rejects, setRejects] = useState<string[]>([]);
  const [submitting, setSubmitting] = useState(false);

  // What can be picked, as read for this opening; null until its read answers.
  const [lines, setLines] = useState<ReleaseLine[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [payloads, setPayloads] = useState<Payload[] | null>(null);
  const [jobTemplates, setJobTemplates] = useState<JobTemplate[] | null>(null);
  /** Why each list could not be read: an empty one then does not mean none are registered. */
  const [payloadsError, setPayloadsError] = useState<string | null>(null);
  const [templatesError, setTemplatesError] = useState<string | null>(null);
  const [recentTemplates, setRecentTemplates] = useState<string[]>(storedRecentTemplates);
  // Installed software on robot hosts, read only for the software update tab.
  const [robotSw, setRobotSw] = useState<SwInstance[]>([]);

  // Locations come from the live solution's overlay (the zones and equipment the map draws); a
  // dedicated location catalogue, once it exists, only changes the list source. Nothing is read while the dialog is closed, to avoid duplicating
  // the map's own read.
  const overlay = useOverlayDocument(open && solutionId ? solutionId : undefined);
  // The hook keeps the last document through a read that fails; no order goes out on that one.
  const locationsLoading = solutionId !== null && overlay.loading;
  const locationsUnread = locationsLoading || overlay.loadError !== null;
  const locations = useMemo<LocationOption[]>(() => {
    if (locationsUnread) return [];
    const zones = overlay.doc.zones.map((z) => ({
      id: z.id,
      label: `${t('order.loc.zone')} · ${z.id} ${z.name}`,
    }));
    const equips = overlay.doc.equipments.map((e) => ({
      id: e.id,
      label: `${t('order.loc.equipment')} · ${e.id} ${e.label ?? e.equipment_type}`,
    }));
    return [...zones, ...equips];
  }, [overlay.doc, locationsUnread, t]);
  const locationsError = overlay.loadError
    ? t('order.locationsError', { detail: overlay.loadError })
    : undefined;
  const locLabel = useCallback(
    (id: string) => locations.find((l) => l.id === id)?.label ?? id,
    [locations],
  );

  // Target candidates are robots with a known serial (an order names them by it), in roster order.
  const rosterNow = useMemo(
    () => robots.filter((r): r is NamedRobot => r.serialNumber !== null),
    [robots],
  );
  const roster = useStableValue(rosterNow, sameRosterView);
  const resolved = useMemo(() => targets.map((target) => resolveTarget(target, roster)), [targets, roster]);
  const checkedIds = useMemo(() => new Set(resolved.flatMap((r) => (r.robot ? [r.robot.robotId] : []))), [resolved]);
  const pickHaulRobot = useCallback((robot: NamedRobot | null) => {
    setHaulRobot(robot && pickOf(robot));
    setRejects([]);
  }, []);
  const pickJobRobot = useCallback((robot: NamedRobot | null) => {
    setJobRobot(robot && pickOf(robot));
    setRejects([]);
  }, []);

  // Read the release catalogue and the payload list once per opening. Each `/sw-releases` row carries
  // line (package), version and release_id, so the line list comes from here too. Payloads come from
  // master data `/payloads`.
  useEffect(() => {
    if (!open) return;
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
        setLoadError(null);
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setLines([]);
        setLoadError(err instanceof Error ? err.message : String(err));
      });
    fetchAllPages<Payload>('/payloads', { sort: 'name:asc' })
      .then((rows) => {
        if (!alive) return;
        setPayloads(rows);
        setPayloadsError(null);
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setPayloads([]);
        setPayloadsError(err instanceof Error ? err.message : String(err));
      });
    // Job template master data: each row carries its derived `placeholders` (extracted by the server;
    // the console never parses). One input appears per placeholder of the chosen template.
    fetchAllPages<JobTemplate>('/job-templates', { sort: 'name:asc' })
      .then((rows) => {
        if (!alive) return;
        setJobTemplates(rows);
        setTemplatesError(null);
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setJobTemplates([]);
        setTemplatesError(err instanceof Error ? err.message : String(err));
      });
    // Robot hosts' installed software, so the software update tab can find robots by version. A
    // failed read only loses the versions: the serial search and the order itself do not need them.
    if (canSw) {
      fetchAllPages<SwInstance>('/sw-instances', { sort: 'host_name:asc' })
        .then((rows) => {
          if (alive) setRobotSw(rows.filter((r) => r.robot_instance_id));
        })
        .catch(() => {
          if (alive) setRobotSw([]);
        });
    }
    return () => {
      alive = false;
    };
  }, [open, canSw]);

  const currentLine = useMemo(() => lines?.find((l) => l.id === lineId) ?? null, [lines, lineId]);

  // Choices of the typed pick fields.
  const lineOptions = useMemo(() => (lines ?? []).map((l) => ({ id: l.id, label: l.name })), [lines]);
  const versionOptions = useMemo(
    () => (currentLine?.versions ?? []).map((v) => ({ id: v.releaseId, label: v.version })),
    [currentLine],
  );
  const payloadOptions = useMemo(() => (payloads ?? []).map((p) => ({ id: p.name, label: p.name })), [payloads]);
  const templateOptions = useMemo(() => (jobTemplates ?? []).map((jt) => ({ id: jt.id, label: jt.name })), [jobTemplates]);

  // What is picked, as far as the lists read now hold it: an order names nothing else.
  const moveDest = stillListed(locations, movePick);
  const carryOrigin = stillListed(locations, originPick);
  const carryDest = stillListed(locations, destPick);
  const carryPayload = stillListed(payloadOptions, payloadPick);
  const jobTemplateId = stillListed(templateOptions, templatePick);
  const releaseId = stillListed(versionOptions, releasePick);

  // The versions the search finds robots by: the chosen line's once a line is chosen (another line's
  // version would find the wrong robots), every line's before. The chosen line's is drawn per row.
  const lineVersions = useMemo(() => {
    if (!currentLine) return undefined;
    const on = new Map<string, string>();
    for (const row of robotSw) {
      if (row.package_id === currentLine.id) on.set(row.robot_instance_id!, row.release_version);
    }
    return on;
  }, [robotSw, currentLine]);
  const searchVersions = useMemo(() => {
    const words = new Map<string, string[]>();
    if (lineVersions) {
      for (const [robotId, version] of lineVersions) words.set(robotId, [version]);
      return words;
    }
    for (const row of robotSw) {
      const robotId = row.robot_instance_id!;
      words.set(robotId, [...(words.get(robotId) ?? []), row.release_version]);
    }
    return words;
  }, [robotSw, lineVersions]);

  // Recent templates the master data still holds, newest first.
  const recentJobTemplates = useMemo(
    () => recentTemplates.flatMap((id) => (jobTemplates ?? []).filter((jt) => jt.id === id)),
    [recentTemplates, jobTemplates],
  );
  const pickJobTemplate = useCallback((id: string) => {
    setJobTemplateId(id);
    setJobBindings({});
    setJobRobot(null);
    setRejects([]);
  }, []);

  const currentJobTemplate = useMemo(
    () => jobTemplates?.find((jt) => jt.id === jobTemplateId) ?? null,
    [jobTemplates, jobTemplateId],
  );
  // Placeholders of the chosen template (server-derived); a template without any is submitted as is.
  const jobPlaceholders = useMemo(
    () => currentJobTemplate?.placeholders ?? [],
    [currentJobTemplate],
  );

  const toggleRobot = useCallback(
    (robot: NamedRobot) => {
      setRejects([]);
      setTargets((cur) => toggleTarget(cur, robot, roster));
    },
    [roster],
  );

  const addSerial = useCallback((raw: string) => {
    setRejects([]);
    setTargets((cur) => (cur.some((x) => 'typed' in x && x.typed === raw) ? cur : [...cur, { typed: raw }]));
  }, []);

  // Transport with origin = destination is caught inline before submitting; it never reaches the server.
  const carrySameLocation = carryOrigin !== '' && carryOrigin === carryDest;

  // Whether this opening is on screen when its order's answer comes. The dialog may be closed while
  // the order is out, as a fleet slow to answer must not hold the person off the monitoring screen.
  // A layout effect, as a passive one may be cleaned up only after the screen has gone: an answer in
  // between would be written into the removed form and lost.
  const onScreen = useRef(false);
  useLayoutEffect(() => {
    onScreen.current = open;
    return () => {
      onScreen.current = false;
    };
  }, [open]);

  const submit = useCallback(async () => {
    const what = kind === 'order' ? haul : kind;
    const local: string[] = [];

    // Per-kind screen-side validation and wire body assembly.
    let body: Parameters<typeof submitOrder>[0] | null = null;
    let sw: { line: ReleaseLine; version: string; robots: string[] } | null = null;

    // The serial the named robot goes by now; one that cannot be named now holds the order back.
    const serialOf = (picked: PickedRobot | null): string | undefined => {
      if (!picked) return undefined;
      const { robot, label } = resolveTarget(picked, roster);
      if (!robot) local.push(t('order.reject.pickGone', { serial: label }));
      return robot?.serialNumber;
    };

    if (what === 'sw') {
      const line = currentLine;
      if (!line || !releaseId) local.push(t('order.reject.releaseRequired'));
      if (targets.length === 0) local.push(t('order.reject.targetRequired'));
      // Targets with no robot now are known to the screen and caught per target.
      for (const { missing, label } of resolved) {
        if (missing) local.push(t(`order.reject.${missing}`, { serial: label }));
      }
      if (local.length === 0 && line) {
        sw = {
          line,
          version: line.versions.find((v) => v.releaseId === releaseId)?.version ?? '',
          // A set: a typed serial may have come to a robot that is checked as well.
          robots: [...new Set(resolved.flatMap((r) => (r.robot ? [r.robot.serialNumber] : [])))],
        };
      }
    } else if (what === 'move') {
      if (!moveDest) local.push(t('order.reject.destRequired'));
      const robot = serialOf(haulRobot);
      if (local.length === 0) {
        body = { kind: 'move', destination: moveDest, robot };
      }
    } else if (what === 'carry') {
      if (!carryOrigin) local.push(t('order.reject.originRequired'));
      if (!carryDest) local.push(t('order.reject.destRequired'));
      if (!carryPayload) local.push(t('order.reject.payloadRequired'));
      if (carrySameLocation) local.push(t('order.reject.sameLocation'));
      const robot = serialOf(haulRobot);
      if (local.length === 0) {
        body = {
          kind: 'transport',
          origin: carryOrigin,
          destination: carryDest,
          payload_type: carryPayload,
          robot,
        };
      }
    } else if (what === 'job') {
      if (!jobTemplateId) local.push(t('order.reject.templateRequired'));
      // Every placeholder needs a value; Fleet would reject an empty one as Unbound, so catch it first.
      for (const name of jobPlaceholders) {
        if (!(jobBindings[name] ?? '').trim()) local.push(t('order.reject.bindingRequired', { name }));
      }
      // Fleet refuses it as DropWithoutRobot; the screen already knows (ADR-035).
      if (currentJobTemplate?.starts_with_drop && !jobRobot) local.push(t('order.reject.dropWithoutRobot'));
      const robot = serialOf(jobRobot);
      if (local.length === 0) {
        const filled: Record<string, string> = {};
        for (const name of jobPlaceholders) filled[name] = jobBindings[name].trim();
        body = {
          kind: 'job_template',
          template_id: jobTemplateId,
          bindings: filled,
          robot,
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

    const ordered = sw
      ? t('order.named.sw', { line: sw.line.name, version: sw.version })
      : what === 'move'
        ? t('order.named.move', { dest: locLabel(moveDest) })
        : what === 'job'
          ? t('order.named.job', { template: currentJobTemplate?.name ?? '' })
          : t('order.named.carry', { origin: locLabel(carryOrigin), dest: locLabel(carryDest) });
    // Orders to one place differ by the robots they name; one that names none is said without.
    const named = sw ? sw.robots : body?.robot ? [body.robot] : [];
    const shown = named.slice(0, NAMED_ROBOTS_SHOWN).join(', ');
    const rest = named.length - NAMED_ROBOTS_SHOWN;
    const order =
      named.length === 0
        ? ordered
        : t('order.named.withRobots', {
            order: ordered,
            robots: rest > 0 ? t('order.named.moreRobots', { robots: shown, count: rest }) : shown,
          });
    // With the dialog gone there is no form to say it in, so a toast says which order and why.
    const refused = (reason: string) => {
      if (onScreen.current) setRejects([reason]);
      else dispatch(notificationEnqueued(t('order.refusedAway', { order, reason }), 'error'));
    };

    setSubmitting(true);
    try {
      const receipt = sw
        ? await submitSwUpdateOrder({ releaseId, robots: sw.robots }, token)
        : await submitOrder(body!, token);
      if (receipt.accepted) {
        if (sw) {
          onSubmitted(
            t('order.notice.sw', {
              line: sw.line.name,
              version: sw.version,
              count: receipt.missionCount ?? sw.robots.length,
            }),
          );
        } else if (what === 'move') {
          onSubmitted(t('order.notice.move', { dest: locLabel(moveDest) }));
        } else if (what === 'job') {
          setRecentTemplates((cur) => rememberTemplate(jobTemplateId, cur));
          onSubmitted(t('order.notice.job', { template: currentJobTemplate?.name ?? '' }));
        } else {
          onSubmitted(
            t('order.notice.carry', { origin: locLabel(carryOrigin), dest: locLabel(carryDest) }),
          );
        }
        if (onScreen.current) onClose();
      } else {
        refused(rejectionSentence(t, receipt.rejection));
      }
    } catch (e) {
      refused(t('order.reject.network', { detail: e instanceof Error ? e.message : '' }));
    } finally {
      setSubmitting(false);
    }
  }, [
    kind,
    haul,
    currentLine,
    releaseId,
    targets,
    resolved,
    roster,
    moveDest,
    haulRobot,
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
    dispatch,
    onClose,
    onSubmitted,
    t,
  ]);

  // The button is off while its order is out, and a button that goes off drops the focus; it gets
  // it back with a refusal, unless the focus has since gone to a control of its own.
  const submitRef = useRef<HTMLButtonElement>(null);
  const sent = useRef(false);
  useEffect(() => {
    const returned = sent.current && !submitting;
    sent.current = submitting;
    const button = submitRef.current;
    if (returned && open && button && document.activeElement?.contains(button)) button.focus();
  }, [submitting, open]);

  // Omissions and the server's verdict sit beside the submit button, in view however far a column
  // is scrolled.
  const rejectsBox = rejects.length > 0 && (
    <Stack
      data-order-rejects
      role="alert"
      spacing={0.5}
      sx={{
        maxHeight: 76,
        overflowY: 'auto',
        p: '8px 12px',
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

  const orderColumns = (
    <>
      <Column>
        <SourceChoice
          label={t('order.haulType')}
          value={haul}
          options={HAULS.map((k) => ({ key: k, label: t(`order.kind.${k}`) }))}
          onChange={(next) => {
            setHaul(next);
            setRejects([]);
          }}
        />
        {haul === 'carry' ? (
          <>
            <Field label={t('order.carry.origin')}>
              <LocationSelect
                value={carryOrigin}
                onChange={(id) => {
                  setCarryOrigin(id);
                  setRejects([]);
                }}
                options={locations}
                placeholder={t('order.carry.selectOrigin')}
                emptyHint={t('order.noLocations')}
                readError={locationsError}
                loading={locationsLoading}
                dataAttr="data-order-origin"
              />
            </Field>
            <Field label={t('order.carry.destination')}>
              <LocationSelect
                value={carryDest}
                onChange={(id) => {
                  setCarryDest(id);
                  setRejects([]);
                }}
                options={locations}
                placeholder={t('order.carry.selectDest')}
                emptyHint={t('order.noLocations')}
                readError={locationsError}
                loading={locationsLoading}
                dataAttr="data-order-dest"
              />
              {carrySameLocation && (
                <Stack direction="row" alignItems="center" spacing={0.75} data-order-same-location>
                  <WarnIcon sx={{ fontSize: 13, color: 'error.main', flex: 'none' }} />
                  <Typography sx={{ fontSize: fs.help, color: 'probe.errorText' }}>
                    {t('order.reject.sameLocation')}
                  </Typography>
                </Stack>
              )}
            </Field>
            <Field label={t('order.carry.payload')}>
              {/* A payload travels by name, so the name is the value. */}
              <PickField
                value={carryPayload}
                onChange={(name) => {
                  setCarryPayload(name);
                  setRejects([]);
                }}
                options={payloadOptions}
                name={t('order.carry.payload')}
                placeholder={t('order.carry.selectPayload')}
                noOptionsText={t(payloads === null ? 'order.listLoading' : 'order.noPick')}
                error={payloadsError !== null}
                helperText={
                  payloadsError !== null
                    ? t('order.carry.payloadsError', { detail: payloadsError })
                    : payloads?.length === 0
                      ? t('order.carry.noPayloads')
                      : undefined
                }
                dataAttr="data-order-payload"
              />
            </Field>
          </>
        ) : (
          <Field label={t('order.move.destination')}>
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
              readError={locationsError}
              loading={locationsLoading}
              dataAttr="data-order-dest"
            />
          </Field>
        )}
      </Column>
      <Column divided>
        <FieldLabel text={t('order.move.pin')} />
        <RobotPinList
          // Keyed apart from the job's list: what was typed in one is not carried to the other.
          key="haul"
          label={t('order.move.pin')}
          value={haulRobot?.robotId ?? ''}
          onChange={pickHaulRobot}
          roster={roster}
          alarms={alarms}
          dataAttr="data-order-robot"
        />
      </Column>
    </>
  );

  const jobColumns = (
    <>
      <Column>
        <Field label={t('order.job.template')}>
          <PickField
            value={jobTemplateId}
            onChange={pickJobTemplate}
            options={templateOptions}
            name={t('order.job.template')}
            placeholder={t('order.job.selectTemplate')}
            noOptionsText={t(jobTemplates === null ? 'order.listLoading' : 'order.noPick')}
            error={templatesError !== null}
            helperText={
              templatesError !== null
                ? t('order.job.templatesError', { detail: templatesError })
                : jobTemplates?.length === 0
                  ? t('order.job.noTemplates')
                  : undefined
            }
            dataAttr="data-order-template"
          />
        </Field>
        {/*
         * Placeholders: one input per {…} of the chosen template. The list is server-derived and the
         * console never parses; a template without placeholders is submitted as is.
         */}
        {currentJobTemplate &&
          (jobPlaceholders.length > 0 ? (
            <Field label={t('order.job.bindings')}>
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
            </Field>
          ) : (
            <Typography data-order-no-bindings sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
              {t('order.job.noBindings')}
            </Typography>
          ))}
        {/* The templates last ordered here, at the foot of the column: one click instead of the menu. */}
        {recentJobTemplates.length > 0 && (
          <>
            <Box sx={{ flex: 1 }} />
            <Stack spacing={0.875} data-order-recent-templates>
              <FieldLabel text={t('order.job.recent')} />
              <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 0.75 }}>
                {recentJobTemplates.map((jt) => {
                  const on = jt.id === jobTemplateId;
                  return (
                    <Chip
                      key={jt.id}
                      label={jt.name}
                      clickable
                      onClick={() => pickJobTemplate(jt.id)}
                      aria-pressed={on}
                      color={on ? 'primary' : 'default'}
                      variant="outlined"
                      data-order-recent-template={jt.id}
                      sx={{ height: 26, fontSize: fs.tag, maxWidth: '100%' }}
                    />
                  );
                })}
              </Box>
            </Stack>
          </>
        )}
      </Column>
      <Column divided>
        {/* A template whose first pick or drop is a drop carries a payload already aboard some robot,
            so naming it is required. */}
        <FieldLabel
          text={t('order.move.pin')}
          tag={
            currentJobTemplate
              ? t(currentJobTemplate.starts_with_drop ? 'order.job.pinRequired' : 'order.job.pinOptional')
              : undefined
          }
        />
        {currentJobTemplate ? (
          <RobotPinList
            key="job"
            label={t('order.move.pin')}
            value={jobRobot?.robotId ?? ''}
            onChange={pickJobRobot}
            roster={roster}
            alarms={alarms}
            noneBlocked={currentJobTemplate.starts_with_drop ? t('payload.pinRequired') : undefined}
            dataAttr="data-order-job-robot"
          />
        ) : (
          <EmptyState variant="line" title={t('order.job.pickTemplateFirst')} />
        )}
      </Column>
    </>
  );

  const swColumns = (
    <>
      <Column>
        {/* Release = line, then version */}
        <Field label={t('order.release')}>
          <Box sx={{ display: 'grid', gridTemplateColumns: '1.4fr 1fr', gap: 1 }}>
            <PickField
              value={lineId}
              onChange={(id) => {
                setLineId(id);
                setReleaseId('');
                setRejects([]);
              }}
              options={lineOptions}
              name={t('order.selectLine')}
              placeholder={t('order.selectLine')}
              noOptionsText={t(lines === null ? 'order.listLoading' : 'order.noPick')}
              error={loadError !== null}
              helperText={loadError !== null ? t('order.loadError', { detail: loadError }) : undefined}
              dataAttr="data-order-line"
            />
            <PickField
              value={releaseId}
              onChange={(id) => {
                setReleaseId(id);
                setRejects([]);
              }}
              options={versionOptions}
              name={t('order.selectVersion')}
              placeholder={t('order.selectVersion')}
              noOptionsText={t('order.noPick')}
              disabled={!currentLine}
              dataAttr="data-order-version"
            />
          </Box>
        </Field>
        {/* What the submit installs on, beside the release: the list scrolls the checked rows away. */}
        <Stack spacing={0.875}>
          <Stack direction="row" alignItems="center" spacing={0.875}>
            <FieldLabel text={t('order.targets')} />
            <Box
              data-order-target-count
              sx={{
                display: 'inline-flex',
                alignItems: 'center',
                height: 17,
                px: 0.75,
                borderRadius: '9px',
                fontSize: fs.badge,
                fontWeight: 700,
                bgcolor: targets.length ? alpha(theme.palette.primary.main, 0.14) : 'action.hover',
                color: targets.length ? 'primary.main' : 'text.secondary',
              }}
            >
              {t('order.targetCount', { count: targets.length })}
            </Box>
          </Stack>
          {targets.length === 0 ? (
            <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{t('order.noTargets')}</Typography>
          ) : (
            <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 0.75 }}>
              {resolved.map(({ key, label, missing }, i) => {
                return (
                  <Chip
                    key={key}
                    data-order-target={label}
                    label={label}
                    // A target with no robot to order now: a shape and words, not a colour alone.
                    icon={missing ? <WarnIcon /> : undefined}
                    title={missing ? t(`order.reject.${missing}`, { serial: label }) : undefined}
                    onDelete={() => {
                      setRejects([]);
                      setTargets(targets.filter((_, at) => at !== i));
                    }}
                    deleteIcon={<CloseSmIcon />}
                    variant="outlined"
                    sx={{ height: 24, fontSize: fs.tag, fontVariantNumeric: 'tabular-nums' }}
                  />
                );
              })}
            </Box>
          )}
        </Stack>
      </Column>
      <Column divided>
        <FieldLabel text={t('order.roster')} />
        <RobotCheckList
          label={t('order.targets')}
          selected={checkedIds}
          onToggle={toggleRobot}
          onAdd={addSerial}
          roster={roster}
          alarms={alarms}
          versions={searchVersions}
          lineVersions={currentLine && lineVersions ? { name: currentLine.name, byRobot: lineVersions } : undefined}
        />
      </Column>
    </>
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      // One size for every kind: the frame does not jump when a tab or a choice changes what is in it.
      slotProps={{ paper: { sx: { borderRadius: 2.75, width: 880, height: { sm: 'min(600px, calc(100% - 64px))' } } } }}
    >
      {/* Head */}
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        sx={{ px: 2.25, pt: 2, pb: 1.25, flex: 'none' }}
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

      {/* Body: what is ordered on the left, which robot on the right. */}
      <Box
        data-order-body
        sx={{
          flex: 1,
          minHeight: 0,
          display: 'grid',
          gridTemplateColumns: { xs: '1fr', sm: '1fr 1fr' },
          gridTemplateRows: { sm: 'minmax(0, 1fr)' },
          alignContent: 'start',
          overflowY: { xs: 'auto', sm: 'hidden' },
        }}
      >
        {kind === 'order' ? orderColumns : kind === 'job' ? jobColumns : swColumns}
      </Box>

      {/* Footer */}
      <Stack
        direction="row"
        alignItems="center"
        spacing={1}
        sx={{ px: 2.25, py: 1.5, borderTop: '1px solid', borderColor: 'divider', flex: 'none' }}
      >
        <Box sx={{ flex: 1, minWidth: 0 }}>{rejectsBox}</Box>
        <Button variant="outlined" color="inherit" onClick={onClose} sx={{ minWidth: 72, flex: 'none' }}>
          {t('order.cancel')}
        </Button>
        <Button ref={submitRef} data-order-submit variant="contained" onClick={submit} disabled={submitting} sx={{ flex: 'none' }}>
          {t('order.submit')}
        </Button>
      </Stack>
    </Dialog>
  );
}

/**
 * Each opening is a form of its own: nothing picked, and no list until this opening has read it. The
 * form of the last opening stays mounted while it closes, so the dialog fades out as it was.
 */
function OrderDialog(props: OrderDialogProps) {
  const [wasOpen, setWasOpen] = useState(props.open);
  const [opening, setOpening] = useState(0);
  if (props.open !== wasOpen) {
    setWasOpen(props.open);
    if (props.open) setOpening(opening + 1);
  }
  return <OrderForm key={opening} {...props} />;
}

/**
 * A closed dialog shows nothing, so the frames that arrive while it is closed do not render it; it
 * takes the current props again when it opens.
 */
export default memo(OrderDialog, (prev, next) => !prev.open && !next.open);
