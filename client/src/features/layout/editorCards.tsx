/**
 * Editor property cards: node, link, zone, port and equipment share one frame, and so does the
 * layout card that holds whole-layout values while nothing is picked.
 *
 * Frame = header (kind word, id input, `trash` at the right end) → error and warning lines (only
 * when there is a problem) → property rows (label on the left, value on the right) → identity →
 * kind → geometry → traffic → enabled. With several of one kind selected, the same card switches
 * the header to "n selected" and shows only shared values: fields meaningful for one item only
 * (id, label, position, from, to, name, vertex count) are hidden, and differing values show as
 * mixed. Several nodes add an align row.
 *
 * The mockup's node type combo is not built: there is no contract for it yet. The editor computes
 * no reachability or background-crossing warnings, so the only error line is a duplicate id; port
 * cards add warning lines.
 */
import { type ReactNode, useState } from 'react';
import { Link as RouterLink } from 'react-router-dom';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Chip,
  Divider,
  IconButton,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';

import {
  DeleteOutline as DeleteOutlineIcon,
  ErrorOutline as ErrorOutlineIcon,
  Info as InfoIcon,
  MyLocation as MyLocationIcon,
  WarningAmber as WarningAmberIcon,
} from '../../components/icons';
import { CardRow, CardValue } from '../../components/master/CardRow';
import { COMBO_CHEVRON_LEFT_SX, PICK_CHEVRON_LEFT_SX } from '../../components/master/fieldStyles';
import NumberField from '../../components/master/NumberField';
import { type CellArray, listGeometryOf } from '../../components/master/cellArray';
import { directionOf, type StageTimeout } from '../../components/master/equipmentPortList';
import PortLayout from '../../components/master/PortLayout';
import { PortDirectionField, PortOffsetField } from '../../components/master/portFields';
import PickField from '../../components/master/PickField';
import { equipmentTypeName } from '../../lib/systemNames';
import {
  type EditorCommand,
  type LinkEnd,
  linkEndPatch,
  portsOnNode,
} from './editorCommands';
import { contactCommand, ownerCommand } from './dockMarks';
import { cornerPairs, freeCurveCommand, joinCommand, straightenCommand } from './curveTools';
import { curveFactsOf } from './linkCurves';
import RoundCornerDialog from './RoundCornerDialog';
import { ALIGN_HOWS, ALIGN_ICONS, type AlignHow, alignNodesCommand } from './nodeAlignment';
import {
  DEFAULT_ARRIVAL_RADIUS_M,
  ZONE_TAXONOMY,
  type OverlayDocument,
  type OverlayEquipment,
  type OverlayLink,
  type OverlayLinkDrive,
  type OverlayNode,
  type OverlayPort,
  type OverlayPose,
  type OverlayTrajectory,
  type OverlayZone,
  type ZoneTaxonomy,
  isUnitPort,
  layoutArrivalRadius,
  portEnabled,
} from './overlayTypes';
import { type EquipmentTypeNames } from './useEquipmentTypes';
import { useRobotModels } from './useRobotModels';
import { isWaitNode, nodesWithOwnWaitModels, type WaitModelsInForce, waitModelsInForce } from './waitModels';
import { MONO_FONT } from '../../theme/theme';

/** Label column width, in px. */
const LABEL = 84;

/**
 * Well-known values of probe-world `node_constraint`; freeSolo, so values outside the list are
 * allowed. Screen words come from the locale keys `layoutEditor.properties.constraint.*`; values
 * outside the list show as is.
 */
const NODE_CONSTRAINT_OPTIONS = ['charging-only', 'no-stop', 'dock', 'no-rotation'];

/** The way a robot faces along a link, as the link card offers it. */
type Attitude = 'forward' | 'backward' | 'left' | 'right' | 'angle' | 'global';
const ATTITUDES: readonly Attitude[] = ['forward', 'backward', 'left', 'right', 'angle', 'global'];
const TANGENTIAL_DEG: Partial<Record<Attitude, number>> = { forward: 0, backward: 180, left: 90, right: -90 };

/** Degrees in (-180, 180], so 180 and -180 read as one heading. */
const wrapDeg = (deg: number) => {
  const d = ((((deg + 180) % 360) + 360) % 360) - 180;
  return d === -180 ? 180 : d;
};

function attitudeOf(drive: OverlayLinkDrive | undefined): { attitude: Attitude; deg: number } {
  const deg = wrapDeg(degOf(drive?.orientation ?? 0));
  if (drive?.orientation_type === 'global') return { attitude: 'global', deg };
  const named = (Object.entries(TANGENTIAL_DEG) as [Attitude, number][]).find(([, d]) => d === deg);
  return { attitude: named ? named[0] : 'angle', deg };
}

/** A link's drive with the defaults left out; `undefined` when nothing differs from them. */
function driveOf(next: OverlayLinkDrive): OverlayLinkDrive | undefined {
  const out: OverlayLinkDrive = {
    ...(next.orientation ? { orientation: next.orientation } : {}),
    ...(next.orientation_type === 'global' ? { orientation_type: 'global' as const } : {}),
    ...(next.rotation_allowed === false ? { rotation_allowed: false } : {}),
    ...(next.precise ? { precise: true } : {}),
  };
  return Object.keys(out).length > 0 ? out : undefined;
}

type Run = (command: EditorCommand, options?: { canvasAlreadyUpdated?: boolean }) => void;

const degOf = (theta: number) => Math.round(((theta * 180) / Math.PI) * 10) / 10;
const radOf = (deg: number) => (deg * Math.PI) / 180;
/** The contract is in metres, the screen in whole millimetres; the conversion happens here. */
const mmOf = (meters: number) => Math.round(meters * 1000);
const metersOf = (mm: number) => mm / 1000;

/** Shared value of several items: the value when all are equal, else `mixed`. */
function commonValue<T>(values: readonly T[]): { value: T; mixed: false } | { mixed: true } {
  if (values.length === 0) return { mixed: true };
  return values.every((v) => v === values[0]) ? { value: values[0], mixed: false } : { mixed: true };
}

function Row({ label, children, testId }: { label: ReactNode; children: ReactNode; testId?: string }) {
  return (
    <CardRow label={label} labelWidth={LABEL} testId={testId}>
      {children}
    </CardRow>
  );
}

/* ───────────────────────── Frame ───────────────────────── */

/**
 * Card header plus error and warning lines. With `idValue` an id input stands in the header; with
 * `count` of two or more, an "n selected" text takes its place. `readId` is a non-editable
 * identifier (e.g. a port key).
 */
function CardFrame({
  kind,
  idValue,
  onRename,
  idTaken,
  readId,
  count = 1,
  onDelete,
  readOnly,
  testId,
  warnings = [],
  children,
}: {
  kind: 'zone' | 'node' | 'link' | 'port' | 'equipment' | 'layout';
  idValue?: string;
  onRename?: (next: string) => boolean;
  /** Whether the id just typed already exists: red border on the field and a duplicate id line. */
  idTaken?: (candidate: string) => boolean;
  readId?: ReactNode;
  count?: number;
  onDelete?: () => void;
  readOnly: boolean;
  testId?: string;
  /** One line under the header per current problem, as a short phrase (e.g. no contact node). */
  warnings?: string[];
  children: ReactNode;
}) {
  const { t } = useTranslation('solution');
  // The duplicate flag is tied to the id typed at that moment, so it clears itself once the id
  // actually changes (another item selected, or the rename applied).
  const [duplicateFor, setDuplicateFor] = useState<string | null>(null);
  const duplicate = duplicateFor !== null && duplicateFor === idValue;
  const setDuplicate = (on: boolean) => setDuplicateFor(on ? (idValue ?? null) : null);
  return (
    <Stack spacing={0.5} data-testid={testId}>
      <Stack direction="row" alignItems="center" spacing={1} sx={{ minHeight: 32 }}>
        <Typography variant="body2" fontWeight={700} sx={{ flex: 'none' }}>
          {t(`layoutEditor.status.kind.${kind}`)}
        </Typography>
        {count > 1 ? (
          <Typography variant="body2" color="text.secondary" noWrap sx={{ flex: 1 }} data-testid="card-multi-count">
            {t('layoutEditor.properties.multiSelected', { count })}
          </Typography>
        ) : idValue !== undefined && onRename ? (
          <IdField
            value={idValue}
            readOnly={readOnly}
            error={duplicate}
            onCommit={(next) => {
              if (next === idValue) return;
              if (idTaken?.(next)) {
                setDuplicate(true);
                return;
              }
              setDuplicate(false);
              onRename(next);
            }}
          />
        ) : (
          <Typography
            variant="body2"
            color="text.secondary"
            noWrap
            sx={{ flex: 1 }}
            data-testid="card-read-id"
          >
            {readId}
          </Typography>
        )}
        {onDelete && (
          <Tooltip title={t('layoutEditor.properties.delete')}>
            <span>
              <IconButton
                color="error"
                aria-label={t('layoutEditor.properties.delete')}
                disabled={readOnly}
                onClick={onDelete}
                sx={{ width: 28, height: 28 }}
              >
                <DeleteOutlineIcon fontSize="small" />
              </IconButton>
            </span>
          </Tooltip>
        )}
      </Stack>
      {duplicate && (
        <Stack direction="row" alignItems="center" spacing={0.5} sx={{ color: 'probe.errorText' }} data-testid="card-id-duplicate">
          <ErrorOutlineIcon sx={{ fontSize: 14 }} />
          <Typography variant="caption" fontWeight={700} color="inherit">
            {t('layoutEditor.properties.duplicateId')}
          </Typography>
        </Stack>
      )}
      {warnings.map((warning) => (
        <Stack key={warning} direction="row" alignItems="center" spacing={0.5} sx={{ color: 'probe.warningText' }} data-testid="card-warning">
          <WarningAmberIcon sx={{ fontSize: 14 }} />
          <Typography variant="caption" fontWeight={700} color="inherit">
            {warning}
          </Typography>
        </Stack>
      ))}
      {children}
    </Stack>
  );
}

/**
 * Id input: a draft while typing, committed once on Enter or blur (an empty value is discarded,
 * Escape drops the draft).
 */
function IdField({
  value,
  readOnly,
  error,
  onCommit,
}: {
  value: string;
  readOnly: boolean;
  error: boolean;
  onCommit: (next: string) => void;
}) {
  const { t } = useTranslation('solution');
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    if (draft === null) return;
    const next = draft.trim();
    setDraft(null);
    if (next) onCommit(next);
  };
  return (
    <TextField
      value={draft ?? value}
      disabled={readOnly}
      error={error}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit();
        else if (event.key === 'Escape') setDraft(null);
      }}
      slotProps={{
        htmlInput: { 'aria-label': t('layoutEditor.properties.id'), 'data-testid': 'card-id', sx: { py: 0.5 } },
      }}
      sx={{ flex: 1, minWidth: 0 }}
    />
  );
}

/**
 * Single text field, right-aligned, committed on every keystroke (labels and names are short and
 * need no draft).
 */
function TextValueField({
  value,
  onChange,
  readOnly,
  ariaLabel,
  testId,
  placeholder,
  error,
  mono,
  endAdornment,
}: {
  value: string;
  onChange: (next: string) => void;
  readOnly: boolean;
  ariaLabel: string;
  testId?: string;
  placeholder?: string;
  error?: boolean;
  mono?: boolean;
  endAdornment?: ReactNode;
}) {
  return (
    <TextField
      fullWidth
      value={value}
      disabled={readOnly}
      error={error}
      placeholder={placeholder}
      onChange={(event) => onChange(event.target.value)}
      slotProps={{
        htmlInput: {
          sx: { textAlign: 'right', ...(mono ? { fontFamily: MONO_FONT } : {}) },
          'aria-label': ariaLabel,
          'data-testid': testId,
        },
        input: endAdornment ? { endAdornment } : undefined,
      }}
    />
  );
}

/**
 * Enabled row: when on, only the switch; when off, an "off" word appears too (only off needs
 * words, which keeps colour from being the only cue). Mixed values show as mixed. `children` =
 * extra text inside the row (a port's note that it differs from the instance value).
 */
function UseRow({
  checked,
  mixed = false,
  disabled,
  onChange,
  children,
}: {
  checked: boolean;
  mixed?: boolean;
  disabled: boolean;
  onChange: (next: boolean) => void;
  children?: ReactNode;
}) {
  const { t } = useTranslation('solution');
  return (
    <Row label={t('port.use')} testId="use-row">
      {children}
      {mixed ? (
        <Typography variant="caption" color="text.secondary" fontWeight={700}>
          {t('layoutEditor.properties.mixed')}
        </Typography>
      ) : (
        !checked && (
          <Typography variant="caption" fontWeight={700} color="text.secondary">
            {t('port.useOff')}
          </Typography>
        )
      )}
      <Switch
        checked={checked && !mixed}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
        // `role` is spelled out: MUI 7 `Switch` puts `{ role: 'switch' }` into its input slot;
        // `inputProps` is overwritten by that object (the name is lost) and `slotProps.input` replaces it
        // (the role is lost). Either way E2E could not find the switch.
        slotProps={{ input: { role: 'switch', 'aria-label': t('port.use') } }}
      />
    </Row>
  );
}

/**
 * Edits the enabled design value; on is stored as no value (absent = on, see `Switchable`).
 * Several items become a batch.
 */
function enabledCommands(
  collection: 'zones' | 'nodes' | 'links' | 'equipments',
  items: readonly { id: string; enabled?: boolean }[],
  next: boolean,
): EditorCommand {
  const commands = items.map(
    (item) =>
      // Collection and item type match at the call site; the cast narrows the union.
      ({
        kind: 'edit',
        collection,
        id: item.id,
        before: { enabled: item.enabled },
        after: { enabled: next ? undefined : false },
      }) as EditorCommand,
  );
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/** Align row for several nodes, right under the card header: six 28×28 icon buttons. */
function AlignRow({ readOnly, onAlign }: { readOnly: boolean; onAlign: (how: AlignHow) => void }) {
  const { t } = useTranslation('solution');
  return (
    <Row label={t('layoutEditor.properties.align')} testId="align-row">
      <Stack direction="row" spacing={0.5}>
        {ALIGN_HOWS.map((how) => {
          const Icon = ALIGN_ICONS[how];
          const label = t(`layoutEditor.properties.alignHow.${how}`);
          return (
            <Tooltip key={how} title={label}>
              <span>
                <IconButton
                  aria-label={label}
                  disabled={readOnly}
                  onClick={() => onAlign(how)}
                  sx={{ width: 28, height: 28, border: 1, borderColor: 'divider', borderRadius: 1 }}
                >
                  <Icon sx={{ fontSize: 16 }} />
                </IconButton>
              </span>
            </Tooltip>
          );
        })}
      </Stack>
    </Row>
  );
}

/* ───────────────────────── Wait models ───────────────────────── */

/**
 * The robot models that may wait on the selected wait nodes or wait zones, one chip per model:
 * filled where every item lists it, dashed where some do. `onToggle` adds the model to every item
 * or takes it from every item. Empty is not "every model ticked": a list left empty follows what
 * lies under it, and a model added later is let in too. Ids stored but missing from the master
 * data show as they are. See ADR-104.
 */
function WaitModelsRow({
  lists,
  readOnly,
  hint,
  testId,
  onToggle,
}: {
  lists: readonly (readonly string[] | undefined)[];
  readOnly: boolean;
  hint: string;
  testId: string;
  onToggle: (model: string, on: boolean) => void;
}) {
  const { t } = useTranslation('solution');
  const models = useRobotModels();
  const names = new Map(models.map((m) => [m.id, m.name]));
  const ids = [...new Set([...models.map((m) => m.id), ...lists.flatMap((list) => list ?? [])])];
  return (
    <Row
      label={
        <Tooltip title={hint}>
          <span>{t('layoutEditor.properties.waitModels')}</span>
        </Tooltip>
      }
      testId={testId}
    >
      <Stack direction="row" spacing={0.5} useFlexGap flexWrap="wrap" justifyContent="flex-end">
        {ids.map((id) => {
          const count = lists.filter((list) => list?.includes(id)).length;
          const all = count === lists.length;
          const some = count > 0 && !all;
          return (
            <Chip
              key={id}
              clickable
              disabled={readOnly}
              label={names.get(id) ?? id}
              color={all ? 'primary' : 'default'}
              variant={all ? 'filled' : 'outlined'}
              aria-pressed={all ? 'true' : some ? 'mixed' : 'false'}
              onClick={() => onToggle(id, !all)}
              sx={some ? { borderStyle: 'dashed' } : undefined}
            />
          );
        })}
      </Stack>
    </Row>
  );
}

/**
 * The command that adds `model` to or takes it from each item's list, an emptied list dropped;
 * `null` where no list changes.
 */
function waitModelsCommand(
  collection: 'zones' | 'nodes',
  items: readonly { id: string; wait_models?: string[] }[],
  model: string,
  on: boolean,
): EditorCommand | null {
  const commands = items.flatMap((item) => {
    const list = item.wait_models ?? [];
    if (list.includes(model) === on) return [];
    const next = on ? [...list, model] : list.filter((m) => m !== model);
    return [
      // Collection and item type match at the call site; the cast narrows the union.
      {
        kind: 'edit',
        collection,
        id: item.id,
        before: { wait_models: item.wait_models },
        after: { wait_models: next.length > 0 ? next : undefined },
      } as EditorCommand,
    ];
  });
  if (commands.length === 0) return null;
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/**
 * The model list the selected wait nodes follow, as the fleet reads it, with where it comes from:
 * the node, or the wait zones it stands in. No list = every model, with no source.
 */
function WaitInForceRow({ doc, nodes }: { doc: OverlayDocument; nodes: OverlayNode[] }) {
  const { t } = useTranslation('solution');
  const models = useRobotModels();
  const name = (id: string) => models.find((m) => m.id === id)?.name ?? id;
  const inForce = nodes.map((node) => waitModelsInForce(doc, node));
  const keyOf = (w: WaitModelsInForce) =>
    w.source === 'all' ? 'all' : `${w.source}|${w.source === 'zones' ? w.zones.map((z) => z.id).join(',') : ''}|${w.models.join(',')}`;
  const shared = commonValue(inForce.map(keyOf));
  const first = inForce[0];
  const source =
    shared.mixed || first.source === 'all'
      ? null
      : first.source === 'node'
        ? t('layoutEditor.properties.waitSourceNode')
        : t('layoutEditor.properties.waitSourceZone', { names: first.zones.map((z) => z.name || z.id).join(', ') });
  return (
    <Row label={t('layoutEditor.properties.waitModelsInForce')} testId="node-wait-in-force">
      <Stack direction="row" spacing={0.5} alignItems="center" justifyContent="flex-end" sx={{ minWidth: 0 }}>
        <CardValue>
          {shared.mixed
            ? t('layoutEditor.properties.mixed')
            : first.source === 'all'
              ? t('layoutEditor.properties.waitModelsAll')
              : first.models.map(name).join(' · ')}
        </CardValue>
        {source && (
          <Typography variant="caption" color="text.secondary" noWrap sx={{ flex: 'none' }}>
            {source}
          </Typography>
        )}
      </Stack>
    </Row>
  );
}

/* ───────────────────────── Node ───────────────────────── */

export function NodeCard({
  nodes,
  doc,
  readOnly,
  run,
  onRename,
  idTaken,
  onDelete,
  onSelectPort,
  nodeName,
  onSelectLink,
}: {
  nodes: OverlayNode[];
  doc: OverlayDocument;
  readOnly: boolean;
  run: Run;
  onRename: (next: string) => boolean;
  idTaken: (candidate: string) => boolean;
  onDelete: () => void;
  onSelectPort: (portId: string) => void;
  nodeName: (id: string) => string;
  /** Selects a link, as the curve a rounding has just drawn. */
  onSelectLink: (linkId: string) => void;
}) {
  const { t } = useTranslation('solution');
  const single = nodes.length === 1 ? nodes[0] : null;
  const [rounding, setRounding] = useState(false);
  const corners = single ? cornerPairs(doc, single.id) : [];
  const enabled = commonValue(nodes.map((n) => n.enabled !== false));
  const servicePoint = commonValue(nodes.map((n) => n.service_point === true));
  const setServicePoint = (next: boolean) => {
    const commands = nodes.flatMap((node): EditorCommand[] =>
      (node.service_point === true) === next
        ? []
        : [{ kind: 'edit', collection: 'nodes', id: node.id, before: { service_point: node.service_point }, after: { service_point: next || undefined } }],
    );
    if (commands.length === 0) return;
    run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
  };
  const move = (node: OverlayNode, after: OverlayPose) =>
    run({ kind: 'move', collection: 'nodes', id: node.id, before: node.position, after });
  const radius = commonValue(nodes.map((n) => n.arrival_radius ?? null));
  const layoutRadius = layoutArrivalRadius(doc);
  const setRadius = (next: number | null) => {
    const commands = nodes.map(
      (node): EditorCommand => ({
        kind: 'edit',
        collection: 'nodes',
        id: node.id,
        before: { arrival_radius: node.arrival_radius },
        after: { arrival_radius: next && next > 0 ? next : undefined },
      }),
    );
    run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
  };

  // Constraints: for one node, a chip combo with free input (values outside the list allowed); for
  // several, one chip per candidate with three states (all, some, none; some = dashed). Clicking
  // adds it to all or removes it from all.
  const constraintOptions = [...new Set([...NODE_CONSTRAINT_OPTIONS, ...nodes.flatMap((n) => n.constraints)])];
  const constraintLabel = (value: string) => t(`layoutEditor.properties.constraint.${value}`, { defaultValue: value });
  const toggleConstraint = (value: string, on: boolean) => {
    const commands = nodes.flatMap((node): EditorCommand[] => {
      const has = node.constraints.includes(value);
      if (has === on) return [];
      const constraints = on ? [...node.constraints, value] : node.constraints.filter((c) => c !== value);
      return [{ kind: 'edit', collection: 'nodes', id: node.id, before: { constraints: node.constraints }, after: { constraints } }];
    });
    if (commands.length === 0) return;
    run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
  };

  return (
    <CardFrame
      kind="node"
      idValue={single?.id}
      onRename={onRename}
      idTaken={idTaken}
      count={nodes.length}
      onDelete={onDelete}
      readOnly={readOnly}
      testId="node-card"
    >
      {!single && (
        <AlignRow
          readOnly={readOnly}
          onAlign={(how) => {
            const command = alignNodesCommand(nodes, how);
            if (command) run(command);
          }}
        />
      )}
      {single && (
        <>
          <Row label={t('layoutEditor.properties.label')}>
            <TextValueField
              value={single.label ?? ''}
              readOnly={readOnly}
              ariaLabel={t('layoutEditor.properties.label')}
              testId="node-label"
              onChange={(next) =>
                run({
                  kind: 'edit',
                  collection: 'nodes',
                  id: single.id,
                  before: { label: single.label },
                  after: { label: next || undefined },
                })
              }
            />
          </Row>
          <Row label={t('layoutEditor.properties.posX')}>
            <NumberField
              key={`${single.id}-x`}
              value={mmOf(single.position.x)}
              unit="mm"
              readOnly={readOnly}
              testId="node-pos-x"
              ariaLabel={t('layoutEditor.properties.posX')}
              onCommit={(mm) => mm !== null && move(single, { ...single.position, x: metersOf(mm) })}
            />
          </Row>
          <Row label={t('layoutEditor.properties.posY')}>
            <NumberField
              key={`${single.id}-y`}
              value={mmOf(single.position.y)}
              unit="mm"
              readOnly={readOnly}
              testId="node-pos-y"
              ariaLabel={t('layoutEditor.properties.posY')}
              onCommit={(mm) => mm !== null && move(single, { ...single.position, y: metersOf(mm) })}
            />
          </Row>
        </>
      )}
      <Row label={t('layoutEditor.properties.constraints')}>
        {single ? (
          <Autocomplete
            multiple
            freeSolo
            fullWidth
            options={NODE_CONSTRAINT_OPTIONS}
            getOptionLabel={constraintLabel}
            value={single.constraints}
            disabled={readOnly}
            onChange={(_, value) =>
              run({
                kind: 'edit',
                collection: 'nodes',
                id: single.id,
                before: { constraints: single.constraints },
                after: { constraints: [...new Set(value)] },
              })
            }
            renderTags={(value, getTagProps) =>
              value.map((option, index) => (
                <Chip label={constraintLabel(option)} {...getTagProps({ index })} key={option} />
              ))
            }
            renderInput={(params) => (
              <TextField
                {...params}
                slotProps={{ htmlInput: { ...params.inputProps, 'aria-label': t('layoutEditor.properties.constraints') } }}
              />
            )}
          />
        ) : (
          <Stack direction="row" spacing={0.5} useFlexGap flexWrap="wrap" justifyContent="flex-end">
            {constraintOptions.map((option) => {
              const count = nodes.filter((n) => n.constraints.includes(option)).length;
              const all = count === nodes.length;
              const some = count > 0 && !all;
              return (
                <Chip
                  key={option}
                  clickable
                  disabled={readOnly}
                  label={constraintLabel(option)}
                  color={all ? 'primary' : 'default'}
                  variant={all ? 'filled' : 'outlined'}
                  aria-pressed={all ? 'true' : some ? 'mixed' : 'false'}
                  onClick={() => toggleConstraint(option, !all)}
                  sx={some ? { borderStyle: 'dashed' } : undefined}
                />
              );
            })}
          </Stack>
        )}
      </Row>
      {/*
       * Service point: a node flag the editor must round-trip, or a save would drop it. With several
       * nodes, mixed shows as off.
       */}
      <Row label={t('layoutEditor.properties.servicePoint')} testId="node-service-point">
        <Tooltip title={t('layoutEditor.properties.servicePointHint')}>
          <Switch
            checked={!servicePoint.mixed && servicePoint.value}
            disabled={readOnly}
            onChange={(event) => setServicePoint(event.target.checked)}
            slotProps={{ input: { role: 'switch', 'aria-label': t('layoutEditor.properties.servicePoint') } }}
          />
        </Tooltip>
      </Row>
      {/* Only where every selected node is a wait node: elsewhere no robot waits, whatever the list. */}
      {nodes.every((node) => isWaitNode(doc, node)) && (
        <>
          <WaitModelsRow
            lists={nodes.map((n) => n.wait_models)}
            readOnly={readOnly}
            hint={t('layoutEditor.properties.waitModelsNodeHint')}
            testId="node-wait-models"
            onToggle={(model, on) => {
              const command = waitModelsCommand('nodes', nodes, model, on);
              if (command) run(command);
            }}
          />
          <WaitInForceRow doc={doc} nodes={nodes} />
        </>
      )}
      {/* Empty = the layout's radius, shown as the placeholder (a global default with a per-node override). */}
      <Row label={t('layoutEditor.properties.arrivalRadius')}>
        <Tooltip title={t('layoutEditor.properties.arrivalRadiusHint')}>
          <span>
            <NumberField
              key={`${nodes.map((n) => n.id).join('|')}-radius`}
              value={radius.mixed ? null : radius.value}
              placeholder={
                radius.mixed
                  ? t('layoutEditor.properties.mixed')
                  : t('layoutEditor.properties.arrivalRadiusDefault', { value: layoutRadius.toFixed(2) })
              }
              unit="m"
              min={0}
              readOnly={readOnly}
              testId="node-arrival-radius"
              ariaLabel={t('layoutEditor.properties.arrivalRadius')}
              onCommit={setRadius}
            />
          </span>
        </Tooltip>
      </Row>
      <UseRow
        checked={!enabled.mixed && enabled.value}
        mixed={enabled.mixed}
        disabled={readOnly}
        onChange={(next) => run(enabledCommands('nodes', nodes, next))}
      />
      {single && (
        <Tooltip title={corners.length === 0 ? t('layoutEditor.curveTools.reason.notACorner') : ''}>
          <span>
            <Button
              fullWidth
              variant="outlined"
              color="inherit"
              disabled={readOnly || corners.length === 0}
              onClick={() => setRounding(true)}
              data-testid="node-round-corner"
            >
              {t('layoutEditor.curveTools.roundCorner')}
            </Button>
          </span>
        </Tooltip>
      )}
      {single && rounding && (
        <RoundCornerDialog
          open
          doc={doc}
          nodeId={single.id}
          nodeName={nodeName}
          onClose={() => setRounding(false)}
          onApply={(command, link) => {
            setRounding(false);
            run(command);
            onSelectLink(link);
          }}
        />
      )}
      {/*
       * Selecting a node lists the ports stacked on it by level: the map shows only the count, this
       * says which level.
       */}
      {single && portsOnNode(doc, single.id).length > 0 && (
        <>
          <Divider />
          <Typography variant="caption" color="text.secondary">
            {t('layoutEditor.properties.portsOnNode', { count: portsOnNode(doc, single.id).length })}
          </Typography>
          <Stack spacing={0.5}>
            {portsOnNode(doc, single.id).map((port) => (
              <Button
                key={port.id}
                variant="outlined" color="inherit"
                sx={{ justifyContent: 'flex-start' }}
                onClick={() => onSelectPort(port.id)}
              >
                {port.level === undefined
                  ? (port.label ?? port.id.slice(0, 8))
                  : `${port.level} · ${port.label ?? port.id.slice(0, 8)}`}
              </Button>
            ))}
          </Stack>
        </>
      )}
    </CardFrame>
  );
}

/* ───────────────────────── Link ───────────────────────── */

/**
 * What the kernel measures of a curved link (ADR-096), read-only: its length and tightest radius,
 * or, for a curve the kernel cannot read, the rule it breaks (the save refuses it for the same).
 */
function CurveRows({ trajectory }: { trajectory: OverlayTrajectory }) {
  const { t } = useTranslation('solution');
  const facts = curveFactsOf(trajectory);
  if (!facts.ok) {
    return (
      <Row label={t('layoutEditor.properties.curve')} testId="link-curve-invalid">
        <Tooltip title={facts.reason}>
          <Typography variant="body2" noWrap color="error" sx={{ minWidth: 0 }}>
            {t('layoutEditor.properties.curveInvalid', { reason: facts.reason })}
          </Typography>
        </Tooltip>
      </Row>
    );
  }
  return (
    <>
      <Row label={t('layoutEditor.properties.curveLength')} testId="link-curve-length">
        <CardValue>{`${facts.length.toFixed(2)} m`}</CardValue>
      </Row>
      <Row label={t('layoutEditor.properties.curveMinRadius')} testId="link-curve-radius">
        <CardValue>
          {facts.minRadius === null ? t('layoutEditor.properties.curveStraight') : `${facts.minRadius.toFixed(2)} m`}
        </CardValue>
      </Row>
    </>
  );
}

/**
 * A link's shape tools: an S that leaves and arrives along the lanes at its ends; for a straight link,
 * a free curve bent by dragging its control points on the map; for a curved one, straight again. Each
 * changes the link's reverse twin with it.
 */
function ShapeRow({ link, doc, readOnly, run }: { link: OverlayLink; doc: OverlayDocument; readOnly: boolean; run: Run }) {
  const { t } = useTranslation('solution');
  const join = joinCommand(doc, link.id);
  return (
    <Row label={t('layoutEditor.curveTools.shape')} testId="link-shape">
      <Stack direction="row" spacing={0.5}>
        <Tooltip title={join.ok ? t('layoutEditor.curveTools.joinHint') : t(`layoutEditor.curveTools.reason.${join.reason}`)}>
          <span>
            <Button
              size="small"
              variant="outlined"
              color="inherit"
              disabled={readOnly || !join.ok}
              onClick={() => join.ok && run(join.command)}
              data-testid="link-join"
            >
              {t('layoutEditor.curveTools.join')}
            </Button>
          </span>
        </Tooltip>
        {!link.trajectory && (
          <Tooltip title={t('layoutEditor.curveTools.freeHint')}>
            <span>
              <Button
                size="small"
                variant="outlined"
                color="inherit"
                disabled={readOnly}
                onClick={() => {
                  const free = freeCurveCommand(doc, link.id);
                  if (free.ok) run(free.command);
                }}
                data-testid="link-free"
              >
                {t('layoutEditor.curveTools.free')}
              </Button>
            </span>
          </Tooltip>
        )}
        {link.trajectory && (
          <Button
            size="small"
            variant="outlined"
            color="inherit"
            disabled={readOnly}
            onClick={() => {
              const straight = straightenCommand(doc, link.id);
              if (straight.ok) run(straight.command);
            }}
            data-testid="link-straighten"
          >
            {t('layoutEditor.curveTools.straighten')}
          </Button>
        )}
      </Stack>
    </Row>
  );
}

export function LinkCard({
  links,
  doc,
  nodeName,
  readOnly,
  run,
  onRename,
  idTaken,
  onDelete,
  pickEnd,
  onPickEnd,
}: {
  links: OverlayLink[];
  doc: OverlayDocument;
  nodeName: (id: string) => string;
  readOnly: boolean;
  run: Run;
  onRename: (next: string) => boolean;
  idTaken: (candidate: string) => boolean;
  onDelete: () => void;
  /** Link end waiting for pick-from-map; the next node click becomes that end. */
  pickEnd: LinkEnd | null;
  onPickEnd: (end: LinkEnd | null) => void;
}) {
  const { t } = useTranslation('solution');
  const single = links.length === 1 ? links[0] : null;
  const enabled = commonValue(links.map((l) => l.enabled !== false));
  const speed = commonValue(links.map((l) => l.speed_limit ?? null));
  const cost = commonValue(links.map((l) => l.cost ?? null));
  const width = commonValue(links.map((l) => l.width ?? null));
  const attitude = commonValue(links.map((l) => attitudeOf(l.drive).attitude));
  const attitudeDeg = commonValue(links.map((l) => attitudeOf(l.drive).deg));
  const turnInPlace = commonValue(links.map((l) => l.drive?.rotation_allowed !== false));
  const precise = commonValue(links.map((l) => l.drive?.precise === true));

  /** Rewrites each picked link's drive with `change`, keeping what it does not touch. */
  const setDrive = (change: (drive: OverlayLinkDrive) => OverlayLinkDrive) => {
    const commands = links.map(
      (link): EditorCommand => ({
        kind: 'edit',
        collection: 'links',
        id: link.id,
        before: { drive: link.drive },
        after: { drive: driveOf(change({ ...link.drive })) },
      }),
    );
    run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
  };
  const setAttitude = (next: Attitude) =>
    setDrive((drive) => {
      const keep = attitudeOf(drive).deg;
      const deg = TANGENTIAL_DEG[next] ?? keep;
      return { ...drive, orientation: radOf(deg), orientation_type: next === 'global' ? 'global' : 'tangential' };
    });

  const setNumber = (key: 'speed_limit' | 'cost' | 'width', next: number | null) => {
    const patch = (value: number | undefined): Partial<OverlayLink> => ({ [key]: value });
    const commands = links.map(
      (link): EditorCommand => ({
        kind: 'edit',
        collection: 'links',
        id: link.id,
        before: patch(link[key]),
        after: patch(next ?? undefined),
      }),
    );
    run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
  };

  const endRow = (end: LinkEnd) => {
    if (!single) return null;
    const other = end === 'from' ? single.to : single.from;
    const pending = pickEnd === end;
    return (
      <Row label={t(`layoutEditor.properties.${end}`)}>
        {/* A map has hundreds of nodes, so the end is typed into (or picked on the map beside it). */}
        <PickField
          value={single[end]}
          disabled={readOnly}
          onChange={(id) => {
            if (!id) return;
            run({
              kind: 'edit',
              collection: 'links',
              id: single.id,
              before: linkEndPatch(end, single[end]),
              after: linkEndPatch(end, id),
            });
          }}
          options={doc.nodes.filter((node) => node.id !== other).map((node) => ({ id: node.id, label: nodeName(node.id) }))}
          name={t(`layoutEditor.properties.${end}`)}
          dataAttr={`data-link-${end}`}
          sx={PICK_CHEVRON_LEFT_SX}
        />
        <Tooltip title={t('layoutEditor.properties.pickFromMap')}>
          <span>
            <IconButton
              color={pending ? 'primary' : 'default'}
              aria-label={t('layoutEditor.properties.pickFromMap')}
              aria-pressed={pending}
              disabled={readOnly}
              onClick={() => onPickEnd(pending ? null : end)}
              data-testid={`link-pick-${end}`}
              sx={{ width: 28, height: 28, ml: 0.5, border: 1, borderColor: pending ? 'primary.main' : 'divider', borderRadius: 1 }}
            >
              <MyLocationIcon sx={{ fontSize: 16 }} />
            </IconButton>
          </span>
        </Tooltip>
      </Row>
    );
  };

  return (
    <CardFrame
      kind="link"
      idValue={single?.id}
      onRename={onRename}
      idTaken={idTaken}
      count={links.length}
      onDelete={onDelete}
      readOnly={readOnly}
      testId="link-card"
    >
      {endRow('from')}
      {endRow('to')}
      {single?.trajectory && <CurveRows trajectory={single.trajectory} />}
      {single && <ShapeRow link={single} doc={doc} readOnly={readOnly} run={run} />}
      <Row label={t('layoutEditor.properties.speedLimit')}>
        <NumberField
          key={`${links.map((l) => l.id).join('|')}-speed`}
          value={speed.mixed ? null : speed.value}
          placeholder={speed.mixed ? t('layoutEditor.properties.mixed') : undefined}
          unit="m/s"
          min={0}
          readOnly={readOnly}
          testId="link-speed-limit"
          ariaLabel={t('layoutEditor.properties.speedLimit')}
          onCommit={(next) => setNumber('speed_limit', next)}
        />
      </Row>
      <Row label={t('layoutEditor.properties.cost')}>
        <NumberField
          key={`${links.map((l) => l.id).join('|')}-cost`}
          value={cost.mixed ? null : cost.value}
          placeholder={cost.mixed ? t('layoutEditor.properties.mixed') : undefined}
          min={0}
          readOnly={readOnly}
          testId="link-cost"
          ariaLabel={t('layoutEditor.properties.cost')}
          onCommit={(next) => setNumber('cost', next)}
        />
      </Row>
      {/* Measured lane width; left empty, the promotion gate measures from the background walls. */}
      <Row label={t('layoutEditor.properties.width')}>
        <NumberField
          key={`${links.map((l) => l.id).join('|')}-width`}
          value={width.mixed ? null : width.value}
          placeholder={width.mixed ? t('layoutEditor.properties.mixed') : t('layoutEditor.properties.widthAuto')}
          unit="m"
          min={0}
          readOnly={readOnly}
          testId="link-width"
          ariaLabel={t('layoutEditor.properties.width')}
          onCommit={(next) => setNumber('width', next)}
        />
      </Row>
      <Row label={t('layoutEditor.properties.attitude')}>
        <TextField
          select
          fullWidth
          value={attitude.mixed ? '' : attitude.value}
          disabled={readOnly}
          onChange={(event) => setAttitude(event.target.value as Attitude)}
          slotProps={{
            htmlInput: { 'data-testid': 'link-attitude' },
            select: {
              displayEmpty: true,
              renderValue: (value) => (value ? t(`layoutEditor.properties.attitudeOption.${value as Attitude}`) : t('layoutEditor.properties.mixed')),
              SelectDisplayProps: { 'aria-label': t('layoutEditor.properties.attitude') },
            },
          }}
          sx={COMBO_CHEVRON_LEFT_SX}
        >
          {ATTITUDES.map((option) => (
            <MenuItem key={option} value={option}>
              {t(`layoutEditor.properties.attitudeOption.${option}`)}
            </MenuItem>
          ))}
        </TextField>
      </Row>
      {/* The angle stands only for the two choices that need one. */}
      {!attitude.mixed && (attitude.value === 'angle' || attitude.value === 'global') && (
        <Row label={t('layoutEditor.properties.attitudeAngle')}>
          <NumberField
            key={`${links.map((l) => l.id).join('|')}-attitude-deg`}
            value={attitudeDeg.mixed ? null : attitudeDeg.value}
            placeholder={attitudeDeg.mixed ? t('layoutEditor.properties.mixed') : undefined}
            unit="°"
            readOnly={readOnly}
            testId="link-attitude-deg"
            ariaLabel={t('layoutEditor.properties.attitudeAngle')}
            onCommit={(next) => setDrive((drive) => ({ ...drive, orientation: radOf(wrapDeg(next ?? 0)) }))}
          />
        </Row>
      )}
      <Row label={t('layoutEditor.properties.turnInPlace')} testId="link-turn-in-place">
        <Tooltip title={t('layoutEditor.properties.turnInPlaceHint')}>
          <Switch
            checked={!turnInPlace.mixed && turnInPlace.value}
            disabled={readOnly}
            onChange={(event) => setDrive((drive) => ({ ...drive, rotation_allowed: event.target.checked }))}
            slotProps={{ input: { role: 'switch', 'aria-label': t('layoutEditor.properties.turnInPlace') } }}
          />
        </Tooltip>
      </Row>
      <Row label={t('layoutEditor.properties.precise')} testId="link-precise">
        <Tooltip title={t('layoutEditor.properties.preciseHint')}>
          <Switch
            checked={!precise.mixed && precise.value}
            disabled={readOnly}
            onChange={(event) => setDrive((drive) => ({ ...drive, precise: event.target.checked }))}
            slotProps={{ input: { role: 'switch', 'aria-label': t('layoutEditor.properties.precise') } }}
          />
        </Tooltip>
      </Row>
      <UseRow
        checked={!enabled.mixed && enabled.value}
        mixed={enabled.mixed}
        disabled={readOnly}
        onChange={(next) => run(enabledCommands('links', links, next))}
      />
    </CardFrame>
  );
}

/* ───────────────────────── Zone ───────────────────────── */

export function ZoneCard({
  zones,
  doc,
  readOnly,
  run,
  onRename,
  idTaken,
  onDelete,
  onSelectNodes,
}: {
  zones: OverlayZone[];
  doc: OverlayDocument;
  readOnly: boolean;
  run: Run;
  onRename: (next: string) => boolean;
  idTaken: (candidate: string) => boolean;
  onDelete: () => void;
  /** Selects these nodes together, as the nodes of a wait zone set apart from its list. */
  onSelectNodes: (ids: string[]) => void;
}) {
  const { t } = useTranslation('solution');
  const single = zones.length === 1 ? zones[0] : null;
  const enabled = commonValue(zones.map((z) => z.enabled !== false));
  const taxonomy = commonValue(zones.map((z) => z.taxonomy));
  const waitZones = zones.every((z) => z.taxonomy === 'wait');
  const setApart = single && waitZones ? nodesWithOwnWaitModels(doc, single) : [];

  return (
    <CardFrame
      kind="zone"
      idValue={single?.id}
      onRename={onRename}
      idTaken={idTaken}
      count={zones.length}
      onDelete={onDelete}
      readOnly={readOnly}
      testId="zone-card"
    >
      {single && (
        <Row label={t('layoutEditor.properties.name')}>
          <TextValueField
            value={single.name}
            readOnly={readOnly}
            ariaLabel={t('layoutEditor.properties.name')}
            testId="zone-name"
            onChange={(next) =>
              run({ kind: 'edit', collection: 'zones', id: single.id, before: { name: single.name }, after: { name: next } })
            }
          />
        </Row>
      )}
      <Row label={t('layoutEditor.properties.taxonomy')}>
        <TextField
          select
          fullWidth
          value={taxonomy.mixed ? '' : taxonomy.value}
          disabled={readOnly}
          onChange={(event) => {
            const next = event.target.value as ZoneTaxonomy;
            const commands = zones.map(
              (zone): EditorCommand => ({
                kind: 'edit',
                collection: 'zones',
                id: zone.id,
                before: { taxonomy: zone.taxonomy },
                after: { taxonomy: next },
              }),
            );
            run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
          }}
          slotProps={{
            htmlInput: { 'data-testid': 'zone-taxonomy' },
            select: {
              // Accessible name on the div with the combobox role; on the hidden native input there would be
              // two names.
              SelectDisplayProps: { 'aria-label': t('layoutEditor.properties.taxonomy') },
              displayEmpty: true,
              renderValue: (value) =>
                value ? t(`layoutEditor.taxonomy.${value as ZoneTaxonomy}`) : t('layoutEditor.properties.mixed'),
            },
          }}
          sx={COMBO_CHEVRON_LEFT_SX}
        >
          {ZONE_TAXONOMY.map((value) => (
            <MenuItem key={value} value={value}>
              {t(`layoutEditor.taxonomy.${value}`)}
            </MenuItem>
          ))}
        </TextField>
      </Row>
      {waitZones && (
        <WaitModelsRow
          lists={zones.map((z) => z.wait_models)}
          readOnly={readOnly}
          hint={t('layoutEditor.properties.waitModelsZoneHint')}
          testId="zone-wait-models"
          onToggle={(model, on) => {
            const command = waitModelsCommand('zones', zones, model, on);
            if (command) run(command);
          }}
        />
      )}
      {setApart.length > 0 && (
        <Row label={t('layoutEditor.properties.waitOwnNodes')} testId="zone-wait-own-nodes">
          <Stack direction="row" spacing={1} alignItems="center" justifyContent="flex-end">
            <CardValue>{t('layoutEditor.properties.waitOwnNodesCount', { count: setApart.length })}</CardValue>
            <Button size="small" variant="outlined" color="inherit" onClick={() => onSelectNodes(setApart.map((n) => n.id))}>
              {t('layoutEditor.properties.waitOwnNodesPick')}
            </Button>
          </Stack>
        </Row>
      )}
      {single && (
        <Row label={t('layoutEditor.properties.vertices')}>
          <CardValue>{String(single.polygon.length)}</CardValue>
        </Row>
      )}
      <UseRow
        checked={!enabled.mixed && enabled.value}
        mixed={enabled.mixed}
        disabled={readOnly}
        onChange={(next) => run(enabledCommands('zones', zones, next))}
      />
    </CardFrame>
  );
}

/* ───────────────────────── Port ───────────────────────── */

export function PortCard({
  port,
  doc,
  readOnly,
  run,
  nodeName,
  equipmentName,
  ownerMedium,
  protocolText,
  timeoutRows,
  onDelete,
}: {
  port: OverlayPort;
  doc: OverlayDocument;
  readOnly: boolean;
  run: Run;
  nodeName: (id: string) => string;
  equipmentName: (equipId: string | undefined) => string;
  ownerMedium: string | undefined;
  protocolText: string;
  timeoutRows: StageTimeout[];
  /** Deletes only physical-only ports (legacy overlays); unit ports go with their placement. */
  onDelete: () => void;
}) {
  const { t } = useTranslation('solution');
  const unit = isUnitPort(port);
  const setCount = timeoutRows.filter((row) => row.current !== undefined).length;
  // Warnings cover only a problem present now: an enabled port without a contact node, or a
  // physical port without an owning equipment.
  const warnings = [
    ...(!port.node_id && port.enabled !== false ? [t('layoutEditor.properties.contactNodeMissing')] : []),
    ...(!unit && !port.equip_id ? [t('layoutEditor.properties.portOwnerMissingShort')] : []),
  ];

  const commIdRow = (
    <Row label={t('layoutEditor.properties.portCommId')}>
      <TextValueField
        value={port.comm_id ?? ''}
        readOnly={readOnly}
        error={!port.comm_id}
        mono
        placeholder={t('layoutEditor.properties.portCommIdPlaceholder')}
        ariaLabel={t('layoutEditor.properties.portCommId')}
        testId="port-comm-id"
        endAdornment={
          <Tooltip title={t('layoutEditor.properties.portCommIdHint')}>
            <InfoIcon fontSize="small" color="disabled" aria-label={t('layoutEditor.properties.portCommIdHint')} />
          </Tooltip>
        }
        onChange={(next) =>
          run({
            kind: 'edit',
            collection: 'ports',
            id: port.id,
            before: { comm_id: port.comm_id },
            after: { comm_id: next.trim() || undefined },
          })
        }
      />
    </Row>
  );

  return (
    <CardFrame
      kind="port"
      readId={
        <span data-testid="port-unit-card">
          {unit ? port.equipment_port_id : (port.label ?? port.id.slice(0, 8))}
          {unit && port.label ? ` · ${port.label}` : ''}
          {port.level === undefined ? '' : ` · ${port.level}`}
        </span>
      }
      onDelete={unit ? undefined : onDelete}
      readOnly={readOnly}
      testId="port-card"
      warnings={warnings}
    >
      {unit ? (
        <>
          {/*
           * Instance values, stored on the equipment instance (ADR-066). Offset and comm id can be edited
           * here too and are written to the instance on editor save; the rest is read-only.
           */}
          <Row label={t('layoutEditor.properties.portOwner')}>
            <CardValue>{equipmentName(port.equip_id)}</CardValue>
          </Row>
          <Row label={t('port.direction')}>
            <CardValue>{t(`port.directionOption.${directionOf(port.direction)}`)}</CardValue>
          </Row>
          <PortOffsetField
            layout="stacked"
            labelWidth={LABEL}
            value={port.contact_offset ?? null}
            disabled={readOnly}
            onChange={(next) =>
              run({
                kind: 'edit',
                collection: 'ports',
                id: port.id,
                before: { contact_offset: port.contact_offset },
                after: { contact_offset: next ?? undefined },
              })
            }
          />
          <Row label={t('port.protocol')}>
            <CardValue>{protocolText}</CardValue>
          </Row>
          {port.direct_comm && (
            <Row label={t('port.executor')}>
              <CardValue>
                {port.direct_comm.executor === 'fleet' ? t('port.executorFleet') : t('port.executorRobot')}
              </CardValue>
            </Row>
          )}
          {port.direct_comm?.retries ? (
            <Row label={t('port.retries')}>
              <CardValue dim={false}>{t('port.retriesCount', { count: port.direct_comm.retries })}</CardValue>
            </Row>
          ) : null}
          {port.direct_comm?.pause_limit_s ? (
            <Row label={t('port.pauseLimit')}>
              <CardValue dim={false}>{`${port.direct_comm.pause_limit_s}s`}</CardValue>
            </Row>
          ) : null}
          {/* The comm id matters only with an RF protocol; with IR, facing each other is the address. */}
          {ownerMedium === 'RF' && commIdRow}
          {timeoutRows.length > 0 && (
            <>
              <Row label={t('port.timeout')}>
                <CardValue>{setCount > 0 ? t('port.timeoutSetCount', { count: setCount }) : t('port.timeoutDefault')}</CardValue>
              </Row>
              {timeoutRows
                .filter((row) => row.current !== undefined)
                .map((row) => (
                  <Row key={row.index} label={<Box sx={{ pl: 1.5 }}>{row.name}</Box>}>
                    <CardValue dim={false}>{`${row.current}s`}</CardValue>
                  </Row>
                ))}
            </>
          )}
          {/* From here on, values of this layout, set apart from the instance values by a section heading. */}
          <Divider />
          <Typography variant="caption" fontWeight={700} color="text.secondary">
            {t('layoutEditor.properties.thisLayout')}
          </Typography>
        </>
      ) : (
        <>
          {/* Physical-only port (legacy overlay): with no instance, this placement owns the values. */}
          <Row label={t('layoutEditor.properties.name')}>
            <TextValueField
              value={port.label ?? ''}
              readOnly={readOnly}
              ariaLabel={t('layoutEditor.properties.name')}
              onChange={(next) =>
                run({ kind: 'edit', collection: 'ports', id: port.id, before: { label: port.label }, after: { label: next || undefined } })
              }
            />
          </Row>
          <Row label={t('layoutEditor.properties.level')}>
            <NumberField
              value={port.level ?? null}
              readOnly={readOnly}
              ariaLabel={t('layoutEditor.properties.level')}
              onCommit={(next) =>
                run({
                  kind: 'edit',
                  collection: 'ports',
                  id: port.id,
                  before: { level: port.level },
                  after: { level: next === null ? undefined : Math.trunc(next) },
                })
              }
            />
          </Row>
          {/*
           * Owning equipment: the "which equipment" half of "which port of which equipment" (ADR-060).
           * Candidates are equipment placements of this overlay, each row with its port count. Left empty,
           * the port is saved as physical-only.
           */}
          <Row label={t('layoutEditor.properties.portOwner')}>
            <Tooltip title={port.equip_id ? t('layoutEditor.properties.portOwnerHint') : t('layoutEditor.properties.portOwnerMissing')}>
              <PickField
                value={port.equip_id && doc.equipments.some((e) => e.id === port.equip_id) ? port.equip_id : ''}
                disabled={readOnly}
                error={!port.equip_id}
                name={t('layoutEditor.properties.portOwner')}
                noneLabel={t('layoutEditor.properties.portOwnerNone')}
                testId="port-owner-select"
                onChange={(id) => run(ownerCommand(doc, port, id || undefined))}
                options={doc.equipments.map((equipment) => ({
                  id: equipment.id,
                  label: t('layoutEditor.properties.portOwnerOption', {
                    name: equipment.label ?? equipmentTypeName(t, equipment),
                    count: doc.ports.filter((p) => p.equip_id === equipment.id).length,
                  }),
                }))}
                sx={PICK_CHEVRON_LEFT_SX}
              />
            </Tooltip>
          </Row>
          {ownerMedium === 'RF' && commIdRow}
          {/*
           * Only physical-only ports set their direction here; a unit port's direction is held by
           * equipment master data (ADR-066).
           */}
          <Row label={t('port.direction')}>
            <PortDirectionField
              value={port.direction}
              disabled={readOnly}
              fullWidth
              bare
              onChange={(next) =>
                run({
                  kind: 'edit',
                  collection: 'ports',
                  id: port.id,
                  // `Both` is the canonical default and is not stored in the overlay (empty = both ways).
                  before: { direction: port.direction },
                  after: { direction: next ?? undefined },
                })
              }
            />
          </Row>
          {/* On equipment, the offset from the contact node is this placement's too (ADR-094). */}
          {port.equip_id && (
            <PortOffsetField
              layout="stacked"
              labelWidth={LABEL}
              value={port.contact_offset ?? null}
              disabled={readOnly}
              onChange={(next) =>
                run({
                  kind: 'edit',
                  collection: 'ports',
                  id: port.id,
                  before: { contact_offset: port.contact_offset },
                  after: { contact_offset: next ?? undefined },
                })
              }
            />
          )}
        </>
      )}
      {/*
       * Contact node: unit ports arrive without one, so it is set here (ADR-066; type to search).
       * Empty means the tray (no contact node); the promotion gate rejects an enabled port without
       * one.
       */}
      <Row label={t('layoutEditor.properties.contactNode')}>
        <Autocomplete
          fullWidth
          options={doc.nodes.map((node) => node.id)}
          getOptionLabel={(id) => nodeName(id)}
          value={port.node_id && doc.nodes.some((n) => n.id === port.node_id) ? port.node_id : null}
          disabled={readOnly}
          onChange={(_, next) =>
            run(contactCommand(doc, port, next ?? undefined))
          }
          renderInput={(params) => (
            <TextField
              {...params}
              error={!port.node_id && port.enabled !== false}
              placeholder={t('layoutEditor.properties.contactNodeNone')}
              slotProps={{
                htmlInput: {
                  ...params.inputProps,
                  'aria-label': t('layoutEditor.properties.contactNode'),
                  'data-testid': 'port-contact-node',
                  sx: { textAlign: 'right' },
                },
              }}
            />
          )}
        />
      </Row>
      {/*
       * Enabled = the value this placement overrides (ADR-066). Effective value = placement ?? instance
       * design value. Setting it back to the instance value removes the override: a frozen copy of
       * the same value would stop following later instance changes.
       */}
      <UseRow
        checked={portEnabled(port)}
        disabled={readOnly}
        onChange={(next) => {
          const unitValue = port.equipment_enabled ?? true;
          run({
            kind: 'edit',
            collection: 'ports',
            id: port.id,
            before: { enabled: port.enabled },
            after: { enabled: next === unitValue ? undefined : next },
          });
        }}
      >
        {/* Shows the difference and a way back only when it differs from the instance value. */}
        {port.enabled !== undefined && unit && (
          <>
            <Typography variant="caption" color="probe.warningText" fontWeight={700}>
              {t('port.useOverride', { unit: t(port.equipment_enabled === false ? 'port.useOff' : 'port.useOn') })}
            </Typography>
            <Button
              variant="text"
              disabled={readOnly}
              sx={{ minWidth: 0, px: 0.5 }}
              onClick={() =>
                run({ kind: 'edit', collection: 'ports', id: port.id, before: { enabled: port.enabled }, after: { enabled: undefined } })
              }
            >
              {t('port.useRevert')}
            </Button>
          </>
        )}
      </UseRow>
    </CardFrame>
  );
}

/* ───────────────────────── Equipment ───────────────────────── */

export function EquipmentCard({
  equipment,
  doc,
  readOnly,
  run,
  equipmentTypes,
  unitGeometry,
  portFilter,
  onPortFilter,
  nodeName,
  onSelectPort,
  onDelete,
}: {
  equipment: OverlayEquipment;
  doc: OverlayDocument;
  readOnly: boolean;
  run: Run;
  /** Kind list for legacy placements (from the IR); a stored value outside the list is kept as is. */
  equipmentTypes: EquipmentTypeNames;
  unitGeometry: Map<string, CellArray>;
  portFilter: 'all' | 'noContact';
  onPortFilter: (next: 'all' | 'noContact') => void;
  nodeName: (id: string) => string;
  onSelectPort: (portId: string) => void;
  onDelete: () => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const unitRef = !!equipment.equipment_id;
  const move = (after: OverlayPose) =>
    run({ kind: 'move', collection: 'equipments', id: equipment.id, before: equipment.pose, after });
  const typeText = equipment.type_is_system
    ? t('layoutEditor.properties.instanceGeneric')
    : (equipment.type_name ?? '');

  const unitPorts = doc.ports.filter((p) => p.equip_id === equipment.id && isUnitPort(p));
  const unplaced = unitPorts.filter((p) => !p.node_id && p.enabled !== false);
  const shown = portFilter === 'noContact' ? unplaced : unitPorts;
  const keyOf = (p: OverlayPort) => p.equipment_port_id ?? p.id;

  return (
    // The header holds an editable id. An equipment instance's id is owned by master data
    // (ADR-062), so it is not edited here; the name row below already identifies the instance.
    // Nodes, links and zones edit their id in place, so it stays in their header.
    <CardFrame kind="equipment" onDelete={onDelete} readOnly={readOnly} testId="equipment-card">
      {unitRef ? (
        <>
          {/* Instance reference placement: name, type and properties are owned by master data (read-only). */}
          <Row label={t('layoutEditor.properties.name')}>
            <CardValue>{equipment.label ?? '—'}</CardValue>
          </Row>
          <Row label={t('layoutEditor.properties.equipmentType')}>
            <CardValue>{`${typeText} · ${equipment.equipment_type}`}</CardValue>
          </Row>
          <Row label={t('layoutEditor.properties.masterData')}>
            <Button
              component={RouterLink}
              to="/master/equipments"
              variant="text"
              sx={{ minWidth: 0, px: 0.5 }}
            >
              {t('layoutEditor.properties.instanceOpen')}
            </Button>
          </Row>
        </>
      ) : (
        <>
          {/* Legacy placement (from the IR) with only a kind string; it keeps the old editing. */}
          <Row label={t('layoutEditor.properties.name')}>
            <TextValueField
              value={equipment.label ?? ''}
              readOnly={readOnly}
              ariaLabel={t('layoutEditor.properties.name')}
              onChange={(next) =>
                run({
                  kind: 'edit',
                  collection: 'equipments',
                  id: equipment.id,
                  before: { label: equipment.label },
                  after: { label: next || undefined },
                })
              }
            />
          </Row>
          <Row label={t('layoutEditor.properties.equipmentType')}>
            <TextField
              select
              fullWidth
              value={equipment.equipment_type}
              disabled={readOnly}
              slotProps={{ select: { SelectDisplayProps: { 'aria-label': t('layoutEditor.properties.equipmentType') } } }}
              onChange={(event) =>
                run({
                  kind: 'edit',
                  collection: 'equipments',
                  id: equipment.id,
                  before: { equipment_type: equipment.equipment_type },
                  after: { equipment_type: event.target.value },
                })
              }
              sx={COMBO_CHEVRON_LEFT_SX}
            >
              {[...new Set([...equipmentTypes.names, equipment.equipment_type])].map((value) => (
                <MenuItem key={value} value={value}>
                  {value}
                </MenuItem>
              ))}
            </TextField>
          </Row>
          {equipmentTypes.error !== null && (
            <Alert
              severity="error"
              data-testid="equipment-kinds-failed"
              action={
                <Button color="inherit" size="small" onClick={equipmentTypes.retry} sx={{ whiteSpace: 'nowrap' }}>
                  {tc('error.retry')}
                </Button>
              }
            >
              {tc('crud.failed', { detail: equipmentTypes.error })}
            </Alert>
          )}
        </>
      )}
      {/*
       * Position is one row and one input per axis: people do not follow a format typed into one
       * string. The unit tag carries the unit.
       */}
      <Row label={t('layoutEditor.properties.posX')}>
        <NumberField
          key={`${equipment.id}-x`}
          value={mmOf(equipment.pose.x)}
          unit="mm"
          readOnly={readOnly}
          testId="equipment-pos-x"
          ariaLabel={t('layoutEditor.properties.posX')}
          onCommit={(mm) => mm !== null && move({ ...equipment.pose, x: metersOf(mm) })}
        />
      </Row>
      <Row label={t('layoutEditor.properties.posY')}>
        <NumberField
          key={`${equipment.id}-y`}
          value={mmOf(equipment.pose.y)}
          unit="mm"
          readOnly={readOnly}
          testId="equipment-pos-y"
          ariaLabel={t('layoutEditor.properties.posY')}
          onCommit={(mm) => mm !== null && move({ ...equipment.pose, y: metersOf(mm) })}
        />
      </Row>
      <Row label={t('layoutEditor.properties.theta')}>
        <NumberField
          key={`${equipment.id}-theta`}
          value={degOf(equipment.pose.theta)}
          unit="°"
          readOnly={readOnly}
          testId="equipment-pos-theta"
          ariaLabel={t('layoutEditor.properties.theta')}
          onCommit={(deg) => deg !== null && move({ ...equipment.pose, theta: radOf(deg) })}
        />
      </Row>
      <UseRow
        checked={equipment.enabled !== false}
        disabled={readOnly}
        onChange={(next) => run(enabledCommands('equipments', [equipment], next))}
      />
      {/*
       * This instance's ports (references). The placement owns only each port's contact node and
       * enabled override (ADR-066). Clicking a cell selects that port. The chips are the two filters
       * used for wiring: all, and no contact node.
       */}
      {unitRef && unitPorts.length > 0 && (
        <>
          <Divider />
          <Stack direction="row" spacing={0.5} alignItems="center">
            <Chip
              clickable
              label={t('layoutEditor.properties.portFilterAll', { count: unitPorts.length })}
              color={portFilter === 'all' ? 'primary' : 'default'}
              variant={portFilter === 'all' ? 'filled' : 'outlined'}
              onClick={() => onPortFilter('all')}
            />
            <Chip
              clickable
              label={t('layoutEditor.properties.unitPortsUnplaced', { count: unplaced.length })}
              color={portFilter === 'noContact' ? 'warning' : 'default'}
              variant={portFilter === 'noContact' ? 'filled' : 'outlined'}
              onClick={() => onPortFilter('noContact')}
              data-testid="unit-ports-no-contact"
            />
          </Stack>
          {/*
           * Displayed with the same piece as type and equipment properties: a grid for cell-structured
           * types, else a row list whose tail shows the contact node. A grid cannot drop cells, so cells
           * outside the filter are dimmed.
           */}
          <PortLayout
            geometry={
              (equipment.equipment_id && unitGeometry.get(equipment.equipment_id)) || listGeometryOf(unitPorts.map(keyOf))
            }
            viewOf={(key) => {
              const port = unitPorts.find((p) => keyOf(p) === key);
              return port
                ? { label: port.label, enabled: portEnabled(port), direction: directionOf(port.direction), contact_offset: port.contact_offset }
                : undefined;
            }}
            // Picking here navigates: a cell click opens that port's card. So nothing stays selected (always
            // an empty array), and with several keys the first one wins.
            selectedIds={[]}
            onSelectionChange={(keys) => {
              const port = unitPorts.find((p) => keyOf(p) === keys[0]);
              if (port) onSelectPort(port.id);
            }}
            tailOf={(key) => {
              const port = unitPorts.find((p) => keyOf(p) === key);
              if (!port) return null;
              return (
                <Typography variant="caption" color={port.node_id ? 'text.secondary' : 'probe.warningText'}>
                  {port.node_id ? nodeName(port.node_id) : t('layoutEditor.properties.contactNodeNone')}
                </Typography>
              );
            }}
            dimOf={(key) => !shown.some((p) => keyOf(p) === key)}
            testId="equipment-unit-ports"
          />
        </>
      )}
    </CardFrame>
  );
}

/* ───────────────────────── Layout ───────────────────────── */

/**
 * Whole-layout values, shown while nothing is picked. The arrival radius here is the default every
 * node without its own uses; the node card shows it as that node's placeholder (a global default
 * with a per-node override). Empty falls back to the world default, and zero or less clears it,
 * as the save refuses a radius that is not positive.
 */
export function LayoutCard({ doc, readOnly, run }: { doc: OverlayDocument; readOnly: boolean; run: Run }) {
  const { t } = useTranslation('solution');
  const own = doc.preserved.node_arrival_radius;
  const radius = typeof own === 'number' ? own : undefined;
  const setRadius = (next: number | null) => {
    const after = next && next > 0 ? next : undefined;
    if (after === radius) return;
    run({ kind: 'layout', before: { node_arrival_radius: radius }, after: { node_arrival_radius: after } });
  };
  return (
    <CardFrame kind="layout" readOnly={readOnly} testId="layout-card">
      <Row label={t('layoutEditor.properties.arrivalRadius')}>
        <Tooltip title={t('layoutEditor.properties.layoutArrivalRadiusHint')}>
          <span>
            <NumberField
              value={radius ?? null}
              placeholder={t('layoutEditor.properties.arrivalRadiusDefault', { value: DEFAULT_ARRIVAL_RADIUS_M.toFixed(2) })}
              unit="m"
              min={0}
              readOnly={readOnly}
              testId="layout-arrival-radius"
              ariaLabel={t('layoutEditor.properties.arrivalRadius')}
              onCommit={setRadius}
            />
          </span>
        </Tooltip>
      </Row>
    </CardFrame>
  );
}
