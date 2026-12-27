import type { FleetConfig, FleetConfigPart, FleetConfigUpdate } from './fleetTypes';

/** Names one field on the screen (`data-settings-field`) and in what was typed. */
export type FieldKey =
  | 'hist'
  | 'rec'
  | 'orderRetention'
  | 'maxLiveOrders'
  | 'takeLimit'
  | 'fetchesAtOnce'
  | 'worldSwapPark'
  | 'offline'
  | 'danger'
  | 'restartClaim'
  | 'newPlaceWait'
  | 'swUpdate'
  | 'driveStall'
  | 'driveDanger'
  | 'offGraphFactor'
  | 'offGraphDistance'
  | 'clockWarn'
  | 'clockError'
  | 'weakWifi'
  | 'weakCellular'
  | 'weakAfter'
  | 'linkDropGap';

/** One setting of the dialog, and where it stands in the fleet's contract. */
export interface SettingField {
  key: FieldKey;
  /** Its words under `fleetSettings`, where they are not named by the key. */
  words?: 'history' | 'recording' | 'comms' | 'commsDanger';
  part: FleetConfigPart;
  /** The value's name in the part; its bounds and default are named after it. */
  name: string;
  unit: 'days' | 'hours' | 'minutes' | 'seconds' | 'ms' | 'robots' | 'orders' | 'times' | 'metres' | 'dBm';
  /** How far one press of a stepper moves the value. */
  step: number;
  /** Takes a fraction; the others are whole numbers. */
  decimal?: boolean;
  /**
   * Sent only when changed. The fleet keeps such a value as it is when left out, and a value sent
   * replaces the one the fleet's host set for good. The others are sent with their part, as the
   * contract requires them.
   */
  onlyChanged?: boolean;
  /** May be left empty, which is a choice of its own and is sent as `null`. */
  emptyable?: boolean;
  /** Making it smaller deletes records the fleet holds, which do not come back. */
  shrinkDeletes?: boolean;
  /** Bounds the reply does not carry under the value's own name. */
  bounds?: (config: HeldConfig) => Bounds;
}

export interface Bounds {
  min: number;
  max: number;
  def: number;
}

/** The parts as read. Retention is `null` on a fleet that records nothing. */
export type HeldConfig = Omit<FleetConfig, 'retention'> & { retention: FleetConfig['retention'] | null };

/** What was typed since the last read or save, by field; a field not in it shows the value in force. */
export type Typed = Partial<Record<FieldKey, string>>;

/** The parts in the order they are read and saved. */
export const CONFIG_PARTS: readonly FleetConfigPart[] = [
  'retention',
  'intake',
  'layout-rollout',
  'comms',
  'sw-update',
  'drive-stall',
  'network',
  'clock-tolerance',
];

const clockBounds =
  (def: 'default_warn_ms' | 'default_error_ms') =>
  (config: HeldConfig): Bounds => ({
    min: config['clock-tolerance'].min_ms,
    max: config['clock-tolerance'].max_ms,
    def: config['clock-tolerance'][def],
  });

export type SectionKey = 'records' | 'intake' | 'layoutRollout' | 'alarms' | 'robotClock' | 'wirelessLink';

/** The dialog's fields: two columns of sections, each field in the order it is shown. */
export const SETTING_COLUMNS: readonly (readonly { section: SectionKey; fields: readonly SettingField[] }[])[] = [
  [
    {
      section: 'records',
      fields: [
        {
          key: 'hist',
          words: 'history',
          part: 'retention',
          name: 'ops_history_retention_days',
          unit: 'days',
          step: 1,
          shrinkDeletes: true,
          bounds: () => ({ min: 1, max: Infinity, def: 30 }),
        },
        {
          key: 'rec',
          words: 'recording',
          part: 'retention',
          name: 'rewind_retention_hours',
          unit: 'hours',
          step: 1,
          shrinkDeletes: true,
          bounds: () => ({ min: 1, max: Infinity, def: 24 }),
        },
        {
          key: 'orderRetention',
          part: 'retention',
          name: 'order_retention_days',
          unit: 'days',
          step: 1,
          onlyChanged: true,
          shrinkDeletes: true,
        },
      ],
    },
    {
      section: 'intake',
      fields: [
        { key: 'maxLiveOrders', part: 'intake', name: 'max_live_orders', unit: 'orders', step: 10, emptyable: true },
      ],
    },
    {
      section: 'layoutRollout',
      fields: [
        { key: 'takeLimit', part: 'layout-rollout', name: 'take_limit_s', unit: 'seconds', step: 1 },
        { key: 'fetchesAtOnce', part: 'layout-rollout', name: 'fetches_at_once', unit: 'robots', step: 1 },
        {
          key: 'worldSwapPark',
          part: 'network',
          name: 'world_swap_park_limit_m',
          unit: 'metres',
          step: 1,
          decimal: true,
          onlyChanged: true,
        },
      ],
    },
    {
      section: 'wirelessLink',
      fields: [
        { key: 'weakWifi', part: 'comms', name: 'weak_wifi_dbm', unit: 'dBm', step: 1, onlyChanged: true },
        { key: 'weakCellular', part: 'comms', name: 'weak_cellular_dbm', unit: 'dBm', step: 1, onlyChanged: true },
        { key: 'weakAfter', part: 'comms', name: 'weak_after_secs', unit: 'seconds', step: 1, onlyChanged: true },
        { key: 'linkDropGap', part: 'comms', name: 'link_drop_gap_secs', unit: 'seconds', step: 1, onlyChanged: true },
      ],
    },
  ],
  [
    {
      section: 'alarms',
      fields: [
        { key: 'offline', words: 'comms', part: 'comms', name: 'offline_after_secs', unit: 'seconds', step: 1 },
        {
          key: 'danger',
          words: 'commsDanger',
          part: 'comms',
          name: 'danger_after_mins',
          unit: 'minutes',
          step: 1,
          onlyChanged: true,
        },
        {
          key: 'restartClaim',
          part: 'comms',
          name: 'restart_claim_secs',
          unit: 'seconds',
          step: 10,
          onlyChanged: true,
        },
        {
          key: 'newPlaceWait',
          part: 'comms',
          name: 'new_place_wait_secs',
          unit: 'seconds',
          step: 10,
          onlyChanged: true,
        },
        { key: 'swUpdate', part: 'sw-update', name: 'timeout_mins', unit: 'minutes', step: 1 },
        { key: 'driveStall', part: 'drive-stall', name: 'timeout_s', unit: 'seconds', step: 1 },
        {
          key: 'driveDanger',
          part: 'drive-stall',
          name: 'danger_after_s',
          unit: 'seconds',
          step: 10,
          onlyChanged: true,
        },
        {
          key: 'offGraphFactor',
          part: 'network',
          name: 'off_graph_size_factor',
          unit: 'times',
          step: 0.1,
          decimal: true,
          onlyChanged: true,
        },
        {
          key: 'offGraphDistance',
          part: 'network',
          name: 'off_graph_tolerance_m',
          unit: 'metres',
          step: 0.1,
          decimal: true,
          onlyChanged: true,
        },
      ],
    },
    {
      section: 'robotClock',
      fields: [
        {
          key: 'clockWarn',
          part: 'clock-tolerance',
          name: 'warn_ms',
          unit: 'ms',
          step: 100,
          bounds: clockBounds('default_warn_ms'),
        },
        {
          key: 'clockError',
          part: 'clock-tolerance',
          name: 'error_ms',
          unit: 'ms',
          step: 100,
          bounds: clockBounds('default_error_ms'),
        },
      ],
    },
  ],
];

export const SETTING_FIELDS: readonly SettingField[] = SETTING_COLUMNS.flat().flatMap((s) => s.fields);

/**
 * Fields the fleet refuses for how they stand to another of the same part, and that other. Where
 * either of a pair may be the one a person changed, each has words that name the other.
 */
export const ORDERED_AGAINST = {
  clockError: 'clockWarn',
  linkDropGap: 'offline',
  offline: 'linkDropGap',
  driveDanger: 'driveStall',
  driveStall: 'driveDanger',
} as const satisfies Partial<Record<FieldKey, FieldKey>>;

/**
 * Pairs the fleet takes only in order, a value kept as it is judged like a new one. The problem is
 * told at the first of `told` that was changed, or at the first when none of them was.
 */
const ORDERS: readonly {
  low: FieldKey;
  high: FieldKey;
  /** The two may not be equal either. */
  apart?: boolean;
  told: readonly [keyof typeof ORDERED_AGAINST, ...(keyof typeof ORDERED_AGAINST)[]];
}[] = [
  { low: 'clockWarn', high: 'clockError', told: ['clockError'] },
  { low: 'linkDropGap', high: 'offline', told: ['linkDropGap', 'offline'] },
  { low: 'driveStall', high: 'driveDanger', apart: true, told: ['driveDanger', 'driveStall'] },
];

function partOf(config: HeldConfig, field: SettingField): Record<string, number | null> | null {
  return config[field.part] as unknown as Record<string, number | null> | null;
}

/** The value the fleet goes by now; `null` where it was left empty. */
export function appliedOf(config: HeldConfig, field: SettingField): number | null {
  return partOf(config, field)?.[field.name] ?? null;
}

/** The range the fleet accepts and the value it uses when none was set. */
export function boundsOf(config: HeldConfig, field: SettingField): Bounds {
  if (field.bounds) return field.bounds(config);
  const part = partOf(config, field);
  const at = (prefix: string) => part?.[`${prefix}_${field.name}`] ?? NaN;
  return { min: at('min'), max: at('max'), def: at('default') };
}

/** What the field shows: what was typed, or else the value in force. */
export function textOf(config: HeldConfig, typed: Typed, field: SettingField): string {
  const applied = appliedOf(config, field);
  return typed[field.key] ?? (applied === null ? '' : String(applied));
}

/** The value typed: `null` = left empty where that is a choice, `NaN` = nothing that can be sent. */
function valueOf(text: string, field: SettingField): number | null {
  const trimmed = text.trim();
  if (trimmed === '') return field.emptyable ? null : NaN;
  return Number(trimmed);
}

/** The text after one press of a stepper; one that holds no number starts from the default. */
export function stepped(config: HeldConfig, typed: Typed, field: SettingField, direction: 1 | -1): string {
  const { min, max, def } = boundsOf(config, field);
  const typedValue = valueOf(textOf(config, typed, field), field) ?? def;
  const from = Number.isFinite(typedValue) ? typedValue : def;
  // A step of 0.1 must not show the binary remainder of the sum.
  const next = Math.round((from + direction * field.step) * 1000) / 1000;
  if (field.decimal) return String(Math.min(max, Math.max(min, next)));
  // From a fraction, a press stops at the last whole number on its way.
  const whole = direction > 0 ? Math.floor(next) : Math.ceil(next);
  return String(Math.min(max, Number.MAX_SAFE_INTEGER, Math.max(min, whole)));
}

/** One part to save, its body already in the shape its `PUT` takes. */
export type PartUpdate = { [P in FleetConfigPart]: { part: P; body: FleetConfigUpdate[P] } }[FleetConfigPart];

/**
 * What a save of `part` sends: what was typed, over `config` for the values the contract requires
 * beside it. Read just before it is sent, `config` leaves alone what another person saved since.
 */
export function updateOf(config: HeldConfig, typed: Typed, part: FleetConfigPart): PartUpdate {
  const sent = SETTING_FIELDS.filter((f) => f.part === part && (!f.onlyChanged || typed[f.key] !== undefined));
  const body = Object.fromEntries(sent.map((f) => [f.name, valueOf(textOf(config, typed, f), f)]));
  return { part, body } as unknown as PartUpdate;
}

/** What was typed, without what comes to the value in force. */
export function changedOnly(typed: Typed, changed: ReadonlySet<FieldKey>): Typed {
  return Object.fromEntries(Object.entries(typed).filter(([key]) => changed.has(key as FieldKey)));
}

export interface SettingsReading {
  changed: ReadonlySet<FieldKey>;
  /** Why a field holds the save: outside its range, or out of order with another (`ORDERED_AGAINST`). */
  problems: Partial<Record<FieldKey, 'range' | 'order'>>;
  /** What a save sends, one per part with a change; meant for sending only without `problems`. */
  updates: PartUpdate[];
  /** Fields whose new value deletes records, with the value before and after. */
  deletes: { field: SettingField; from: number; to: number }[];
}

/**
 * Reads what was typed against the values in force.
 *
 * Only a changed value is judged: the fleet's host may have set one outside the range, which must
 * not hold the save of another.
 */
export function readSettings(config: HeldConfig, typed: Typed): SettingsReading {
  const changed = new Set<FieldKey>();
  const problems: SettingsReading['problems'] = {};
  const deletes: SettingsReading['deletes'] = [];
  const values = new Map<FieldKey, number | null>();
  for (const field of SETTING_FIELDS) {
    if (!partOf(config, field)) continue;
    const applied = appliedOf(config, field);
    const value = valueOf(textOf(config, typed, field), field);
    values.set(field.key, value);
    if (value === applied) continue;
    changed.add(field.key);
    if (value === null) continue;
    const { min, max } = boundsOf(config, field);
    if (!(field.decimal ? Number.isFinite(value) : Number.isSafeInteger(value)) || value < min || value > max) {
      problems[field.key] = 'range';
    } else if (field.shrinkDeletes && applied !== null && value < applied) {
      deletes.push({ field, from: applied, to: value });
    }
  }
  for (const { low, high, apart, told } of ORDERS) {
    if (!(changed.has(low) || changed.has(high)) || problems[low] || problems[high]) continue;
    const [under, over] = [Number(values.get(low)), Number(values.get(high))];
    if (under > over || (apart && under === over)) problems[told.find((key) => changed.has(key)) ?? told[0]] = 'order';
  }
  const updates = CONFIG_PARTS.filter((part) =>
    SETTING_FIELDS.some((f) => f.part === part && changed.has(f.key)),
  ).map((part) => updateOf(config, changedOnly(typed, changed), part));
  return { changed, problems, updates, deletes };
}

/** What was typed, without the fields of a part just saved. */
export function withoutPart(typed: Typed, part: FleetConfigPart): Typed {
  const next = { ...typed };
  for (const field of SETTING_FIELDS) if (field.part === part) delete next[field.key];
  return next;
}
