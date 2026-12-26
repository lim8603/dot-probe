import type { TFunction } from 'i18next';
import { driveLimits as kernelDriveLimits } from '../../wasm/probe-world/probe_world.js';
import type { components } from '../../api/types';

/**
 * Drive limits as the console declares, reads and previews them, through the motion kernel the
 * robot itself runs (`probe-motion` built to wasm): the preview's numbers are the robot's numbers,
 * and no formula lives here. See ADR-099.
 */

type RobotModel = components['schemas']['RobotModel'];
type Payload = components['schemas']['Payload'];
type PayloadTag = components['schemas']['PayloadTag'];

/** The seven axes in the kernel's order, with the unit each is entered and shown in. */
export const DRIVE_AXES = [
  { key: 'speed_mps', unit: 'm/s' },
  { key: 'accel_mps2', unit: 'm/s²' },
  { key: 'decel_mps2', unit: 'm/s²' },
  { key: 'angular_accel_radps2', unit: 'rad/s²' },
  { key: 'lateral_accel_mps2', unit: 'm/s²' },
  { key: 'jerk_mps3', unit: 'm/s³' },
  { key: 'lateral_jerk_mps3', unit: 'm/s³' },
] as const;

export type AxisKey = (typeof DRIVE_AXES)[number]['key'];
export type AxisValues = Partial<Record<AxisKey, number>>;

/** A speed range a payload shakes in, m/s, crossed at no less than `min_accel_mps2`. */
export interface VibrationBand {
  low_mps: number;
  high_mps: number;
  min_accel_mps2: number;
}

/** The kernel's `Declared`: limits and bands said at one place (a pair, a payload, a tag). */
export interface Declared {
  limits: AxisValues;
  bands: VibrationBand[];
}

export const EMPTY_DECLARED: Declared = { limits: {}, bands: [] };

function finite(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) ? value : undefined;
}

/** Axis values out of stored JSON; keys the kernel does not know are dropped, as are non-numbers. */
export function axesOf(raw: unknown): AxisValues {
  const out: AxisValues = {};
  if (raw && typeof raw === 'object') {
    for (const { key } of DRIVE_AXES) {
      const value = finite((raw as Record<string, unknown>)[key]);
      if (value !== undefined) out[key] = value;
    }
  }
  return out;
}

/** A stored `{ limits, bands }` as the console reads it; anything unreadable reads as nothing said. */
export function declaredOf(raw: unknown): Declared {
  if (!raw || typeof raw !== 'object') return EMPTY_DECLARED;
  const { limits, bands } = raw as { limits?: unknown; bands?: unknown };
  return {
    limits: axesOf(limits),
    bands: Array.isArray(bands)
      ? bands.flatMap((band: Record<string, unknown>) => {
          const low = finite(band?.low_mps);
          const high = finite(band?.high_mps);
          const accel = finite(band?.min_accel_mps2);
          return low !== undefined && high !== undefined && accel !== undefined
            ? [{ low_mps: low, high_mps: high, min_accel_mps2: accel }]
            : [];
        })
      : [],
  };
}

/** Whether `declared` says anything at all. */
export function isDeclaredEmpty(declared: Declared): boolean {
  return Object.keys(declared.limits).length === 0 && declared.bands.length === 0;
}

/** Text fields of a declaration being edited: one per axis, three per band. Empty = not said. */
export interface DeclaredDraft {
  limits: Record<AxisKey, string>;
  bands: { low: string; high: string; accel: string }[];
}

function axesDraftOf(values: AxisValues): Record<AxisKey, string> {
  return Object.fromEntries(DRIVE_AXES.map(({ key }) => [key, values[key] != null ? String(values[key]) : ''])) as Record<
    AxisKey,
    string
  >;
}

export function draftOf(declared: Declared): DeclaredDraft {
  return {
    limits: axesDraftOf(declared.limits),
    bands: declared.bands.map((band) => ({
      low: String(band.low_mps),
      high: String(band.high_mps),
      accel: String(band.min_accel_mps2),
    })),
  };
}

/** Where a draft breaks the kernel's rules, as locale keys under `driveLimits.validation`. */
export interface DraftErrors {
  limits: Partial<Record<AxisKey, 'limit'>>;
  /** Per band row; `null` = the row is fine. */
  bands: ('number' | 'order' | 'accel' | null)[];
}

const NUMBER_RE = /^\d+(\.\d+)?$/;

function parsed(raw: string): number | null | 'bad' {
  const s = raw.trim();
  if (!s) return null;
  return NUMBER_RE.test(s) ? Number(s) : 'bad';
}

/**
 * Axis values out of their text fields, as the kernel takes them: each finite and above zero.
 * Errors name the axes that are not.
 */
export function axesFromDraft(draft: Record<AxisKey, string>): { values: AxisValues; errors: Partial<Record<AxisKey, 'limit'>> } {
  const values: AxisValues = {};
  const errors: Partial<Record<AxisKey, 'limit'>> = {};
  for (const { key } of DRIVE_AXES) {
    const value = parsed(draft[key]);
    if (value === null) continue;
    if (value === 'bad' || value <= 0) errors[key] = 'limit';
    else values[key] = value;
  }
  return { values, errors };
}

/**
 * The declaration a draft says, checked by the kernel's rules: a limit is above zero, a band has
 * `0 ≤ low < high` and is crossed above zero. A band row left wholly empty is dropped.
 */
export function declaredFromDraft(draft: DeclaredDraft): { declared: Declared; errors: DraftErrors | null } {
  const { values, errors: limitErrors } = axesFromDraft(draft.limits);
  const bands: VibrationBand[] = [];
  const bandErrors = draft.bands.map((row) => {
    const [low, high, accel] = [parsed(row.low), parsed(row.high), parsed(row.accel)];
    if (low === null && high === null && accel === null) return null;
    if (low === null || high === null || accel === null || low === 'bad' || high === 'bad' || accel === 'bad') {
      return 'number' as const;
    }
    if (!(low < high)) return 'order' as const;
    if (!(accel > 0)) return 'accel' as const;
    bands.push({ low_mps: low, high_mps: high, min_accel_mps2: accel });
    return null;
  });
  const failed = Object.keys(limitErrors).length > 0 || bandErrors.some((e) => e !== null);
  return {
    declared: { limits: values, bands },
    errors: failed ? { limits: limitErrors, bands: bandErrors } : null,
  };
}

/** The kernel's account of where an axis's limit came from. */
export type LimitSource =
  | { kind: 'hardware' | 'site_tuning' | 'gross_mass' | 'battery' | 'slowing_held' | 'alarm_grade' | 'fleet_traffic' | 'unknown' }
  | { kind: 'pair' | 'pinned'; payload: string }
  | { kind: 'tag'; payload: string; tag: string }
  | { kind: 'calculated'; payload: string; rule: string };

export interface AxisLimit {
  value: number;
  source: LimitSource;
}

export interface DriveLimitsResult {
  axes: Partial<Record<AxisKey, AxisLimit | null>>;
  bands: VibrationBand[];
}

/** The calculated rules the kernel names; anything else reads as the rule word unknown. */
const RULES = ['vehicle_tipping', 'load_tipping', 'sliding'] as const;
type Rule = (typeof RULES)[number];

/** The words of a source chip; the payload's name is left to the caller when only one is carried. */
export function sourceLabel(t: TFunction<'solution'>, source: LimitSource): string {
  switch (source.kind) {
    case 'tag':
      return t('driveLimits.source.tag', { tag: source.tag });
    case 'calculated': {
      const rule = (RULES as readonly string[]).includes(source.rule) ? (source.rule as Rule) : 'unknown';
      return t('driveLimits.source.calculated', { rule: t(`driveLimits.rule.${rule}`) });
    }
    case 'hardware':
    case 'site_tuning':
    case 'gross_mass':
    case 'pair':
    case 'pinned':
    case 'battery':
    case 'slowing_held':
    case 'alarm_grade':
    case 'fleet_traffic':
      return t(`driveLimits.source.${source.kind}`);
    default:
      return t('driveLimits.source.unknown');
  }
}

/** Sources a load sets: the chip is filled for them, as the robot slows for what it carries. */
export function isLoadSource(source: LimitSource): boolean {
  return ['pair', 'pinned', 'tag', 'calculated'].includes(source.kind);
}

/** A robot model's part of the kernel's input. The console does not know the hardware ceiling. */
export function robotInputOf(model: RobotModel): Record<string, unknown> {
  return {
    tuned: axesOf(model.drive_profile),
    body_mass_kg: model.body_mass_kg ?? null,
    max_payload_kg: model.max_payload_kg ?? null,
    support_width_mm: model.support_width_mm ?? null,
    deck_height_mm: model.deck_height_mm ?? null,
    body_cog_height_mm: model.body_cog_height_mm ?? null,
    stability_margin: model.stability_margin ?? null,
  };
}

/** One payload type as a robot model carries it: its own numbers, its tags and the pair override. */
export function loadInputOf(payload: Payload, tags: readonly PayloadTag[], pair: Declared): Record<string, unknown> {
  const byId = new Map(tags.map((tag) => [tag.id, tag]));
  return {
    payload: payload.name,
    weight_kg: payload.weight_kg ?? null,
    pair,
    pinned: declaredOf(payload.drive_limits),
    tags: payload.tag_ids.flatMap((id) => {
      const tag = byId.get(id);
      return tag
        ? [{ name: tag.name, declared: declaredOf(tag.drive_limits), ...(tag.friction != null ? { friction: tag.friction } : {}) }]
        : [];
    }),
    ...(payload.length_mm != null ? { length_mm: payload.length_mm } : {}),
    ...(payload.width_mm != null ? { width_mm: payload.width_mm } : {}),
    ...(payload.height_mm != null ? { height_mm: payload.height_mm } : {}),
    ...(payload.cog_height_mm != null ? { cog_height_mm: payload.cog_height_mm } : {}),
  };
}

/** The share the motion kernel drives by when a model names none. */
export const DEFAULT_STABILITY_MARGIN = 0.5;

/**
 * A robot model's body facts tipping is worked out from, with the unit each is entered in, and the share
 * of the tipping and sliding limits to drive by, which has none.
 */
export const BODY_FIELDS = [
  { key: 'body_mass_kg', label: 'bodyMass', unit: 'kg' },
  { key: 'support_width_mm', label: 'supportWidth', unit: 'mm' },
  { key: 'deck_height_mm', label: 'deckHeight', unit: 'mm' },
  { key: 'body_cog_height_mm', label: 'bodyCog', unit: 'mm' },
  { key: 'stability_margin', label: 'stabilityMargin', unit: '' },
] as const;
export type BodyKey = (typeof BODY_FIELDS)[number]['key'];

type PayloadLimits = components['schemas']['PayloadLimits'];

/** A model's drive facts being edited: the tuned profile, the body, and its overrides by payload id. */
export interface RobotDriveDraft {
  profile: Record<AxisKey, string>;
  body: Record<BodyKey, string>;
  pairs: Record<string, Declared>;
}

export interface RobotDriveErrors {
  profile: Partial<Record<AxisKey, 'limit'>>;
  body: Partial<Record<BodyKey, true>>;
}

export function robotDriveDraftOf(model: RobotModel, pairs: readonly PayloadLimits[]): RobotDriveDraft {
  return {
    profile: axesDraftOf(axesOf(model.drive_profile)),
    body: Object.fromEntries(BODY_FIELDS.map(({ key }) => [key, model[key] != null ? String(model[key]) : ''])) as Record<
      BodyKey,
      string
    >,
    pairs: Object.fromEntries(pairs.map((pair) => [pair.payload_id, declaredOf(pair.drive_limits)])),
  };
}

const MM_RE = /^[1-9]\d*$/;

/** Whether the server takes `text` as this body field. */
function bodyFieldFits(key: BodyKey, text: string): boolean {
  switch (key) {
    case 'body_mass_kg':
      return NUMBER_RE.test(text);
    case 'stability_margin':
      return NUMBER_RE.test(text) && Number(text) > 0 && Number(text) <= 1;
    default:
      return MM_RE.test(text);
  }
}

/**
 * The model fields a draft writes, or the fields it cannot: the profile's axes are above zero, the
 * body mass is not negative, the lengths are whole millimetres above zero and the margin is above zero
 * and at most one, as the server and the kernel take them.
 */
export function robotDriveBody(draft: RobotDriveDraft): { body: Partial<RobotModel> } | { errors: RobotDriveErrors } {
  const { values, errors: profile } = axesFromDraft(draft.profile);
  const body: Partial<Record<BodyKey, number | null>> = {};
  const bodyErrors: Partial<Record<BodyKey, true>> = {};
  for (const { key } of BODY_FIELDS) {
    const s = draft.body[key].trim();
    if (!s) body[key] = null;
    else if (bodyFieldFits(key, s)) body[key] = Number(s);
    else bodyErrors[key] = true;
  }
  if (Object.keys(profile).length > 0 || Object.keys(bodyErrors).length > 0) {
    return { errors: { profile, body: bodyErrors } };
  }
  return { body: { ...body, drive_profile: values as unknown as RobotModel['drive_profile'] } };
}

/** What a save has to write of the overrides: those added or changed, and those removed. */
export function pairChanges(
  before: readonly PayloadLimits[],
  after: Record<string, Declared>,
): { put: [string, Declared][]; remove: string[] } {
  const was = new Map(before.map((pair) => [pair.payload_id, declaredOf(pair.drive_limits)]));
  return {
    put: Object.entries(after).filter(([id, declared]) => JSON.stringify(was.get(id)) !== JSON.stringify(declared)),
    remove: [...was.keys()].filter((id) => !(id in after)),
  };
}

export type DriveLimitsOutcome ={ ok: true; limits: DriveLimitsResult } | { ok: false; reason: string };

/** The limits `robot` drives by carrying `load`; the kernel's refusal names the value it cannot drive by. */
export function computeDriveLimits(robot: Record<string, unknown>, load: Record<string, unknown>): DriveLimitsOutcome {
  try {
    const limits = kernelDriveLimits(robot, { kind: 'loads', loads: [load] }) as DriveLimitsResult;
    return { ok: true, limits };
  } catch (error) {
    return { ok: false, reason: error instanceof Error ? error.message : String(error) };
  }
}
