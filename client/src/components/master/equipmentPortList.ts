import type { TFunction } from 'i18next';
import { type components } from '../../api/types';

export type EquipmentPort = components['schemas']['EquipmentPort'];
export type ContactOffset = components['schemas']['ContactOffset'];
export type PortProtocol = components['schemas']['PortProtocol'];

/**
 * Side a load passes through a port; the wire form of probe-world `PortDirection`.
 * Owned by the equipment instance: it shares an axis with the protocol's direction, and a
 * separate placement value could contradict it. The layout editor reads the same vocabulary
 * (re-exported by `overlayTypes`) so saved directions round-trip through the IR. See ADR-066.
 */
export const PORT_DIRECTIONS = ['In', 'Out', 'Both'] as const;

export type PortDirection = (typeof PORT_DIRECTIONS)[number];

export function isPortDirection(value: unknown): value is PortDirection {
  return typeof value === 'string' && (PORT_DIRECTIONS as readonly string[]).includes(value);
}

/** Missing means `Both`, the canonical default the server also assumes. */
export function directionOf(value: unknown): PortDirection {
  return isPortDirection(value) ? value : 'Both';
}

/**
 * An offset (mm) exists only when all three axes are integers; anything less is "never
 * measured". `0, 0, 0` is a real measurement at the equipment origin.
 */
export function offsetOf(raw: unknown): ContactOffset | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const o = raw as Record<string, unknown>;
  const ints = [o.x, o.y, o.z].map((v) => (typeof v === 'number' && Number.isFinite(v) ? Math.trunc(v) : null));
  if (ints.some((v) => v === null)) return null;
  return { x: ints[0] as number, y: ints[1] as number, z: ints[2] as number };
}

/** "250, 0, 1200 mm"; tables, read rows and tooltips share this text. */
export function formatOffset(offset: ContactOffset | null | undefined): string | null {
  return offset ? `${offset.x}, ${offset.y}, ${offset.z} mm` : null;
}

/** "n ports, m disabled" summary. */
export function summarizePorts(ports: EquipmentPort[], t: TFunction<'solution'>): string {
  if (ports.length === 0) return t('equipments.instances.ports.none');
  const off = ports.filter((p) => p.enabled === false).length;
  const head = t('equipments.instances.ports.count', { count: ports.length });
  return off > 0 ? `${head} · ${t('equipments.instances.ports.disabledCount', { count: off })}` : head;
}

/** Timeout of one protocol stage: the protocol default and this port's value (falls back to the default). */
export interface StageTimeout {
  index: number;
  /** The stage, or past the fork the branch's first one at this place. */
  name: string;
  base: number;
  /** Past the fork, every branch's stage at this place: one timeout is set for them all. */
  branches?: { branch: string; name: string; base: number }[];
  current: number | undefined;
}

type TimedStage = { name: string; timeout_s: number };

/**
 * One timeout line per stage number a port may set. `overrides` is the contract field
 * `timeout_overrides`.
 *
 * Stages are numbered from 0 through the shared ones and on into each branch, so a number past the
 * shared stages names that place in every branch and sets them all alike. See ADR-085.
 */
export function stageTimeouts(
  body: { stages: readonly TimedStage[]; branches?: readonly { name: string; stages: readonly TimedStage[] }[] } | undefined,
  overrides: Record<string, number> | null | undefined,
): StageTimeout[] {
  if (!body) return [];
  const { stages, branches = [] } = body;
  const shared = stages.map(
    (stage, index): StageTimeout => ({
      index,
      name: stage.name,
      base: stage.timeout_s,
      current: overrides?.[String(index)],
    }),
  );
  const longest = Math.max(0, ...branches.map((branch) => branch.stages.length));
  const forked = Array.from({ length: longest }, (_, place): StageTimeout => {
    const index = stages.length + place;
    const at = branches.flatMap((branch) => {
      const stage = branch.stages[place];
      return stage ? [{ branch: branch.name, name: stage.name, base: stage.timeout_s }] : [];
    });
    return { index, name: at[0].name, base: at[0].base, branches: at, current: overrides?.[String(index)] };
  });
  return [...shared, ...forked];
}

/**
 * A line's stages for reading, each branch by its name past the fork, and the timeouts the protocol
 * gives them. Branches that agree at this place read once.
 */
export function stageTimeoutText(row: StageTimeout, name: (stage: string) => string): { names: string[]; base: string } {
  if (!row.branches) return { names: [name(row.name)], base: String(row.base) };
  const alike = new Set(row.branches.map((b) => b.name)).size === 1;
  return {
    names: alike ? [name(row.name)] : row.branches.map((b) => `${name(b.branch)} · ${name(b.name)}`),
    base: [...new Set(row.branches.map((b) => b.base))].join(' / '),
  };
}

/** `Equipment.ports` as a list; typed by the server, but defended because it is open JSON. */
export function portsOf(raw: unknown): EquipmentPort[] {
  if (!Array.isArray(raw)) return [];
  return raw.filter((p): p is EquipmentPort => typeof p === 'object' && p !== null && typeof (p as EquipmentPort).id === 'string');
}

/**
 * The port's protocol after picking `protocolId` (empty = none). A new protocol changes what stage
 * indices mean, so set timeouts are cleared; who runs the handshake, how often it may start over and
 * how long one of its pauses may last follow from the equipment, not the protocol, so they stay.
 */
export function pickProtocol(value: PortProtocol | null | undefined, protocolId: string): PortProtocol | null {
  if (!protocolId) return null;
  return {
    protocol_id: protocolId,
    ...(value?.executor ? { executor: value.executor } : {}),
    ...(value?.retries ? { retries: value.retries } : {}),
    ...(value?.pause_limit_s ? { pause_limit_s: value.pause_limit_s } : {}),
  };
}

/**
 * The port's protocol with `overrides` as its stage timeouts (empty = none). Rebuilt from the
 * value, so a key the timeout rows do not edit survives the save.
 */
export function withStageTimeouts(value: PortProtocol, overrides: Record<string, number>): PortProtocol {
  const next: PortProtocol = { ...value };
  delete next.timeout_overrides;
  return Object.keys(overrides).length ? { ...next, timeout_overrides: overrides } : next;
}

/** Most times a port's transfer may start over; the robot refuses an equipment block above it. */
export const MAX_PORT_RETRIES = 255;

/** The port's protocol run by `executor`; the robot is the default and is never written. */
export function withExecutor(value: PortProtocol, executor: NonNullable<PortProtocol['executor']>): PortProtocol {
  const next: PortProtocol = { ...value };
  delete next.executor;
  return executor === 'robot' ? next : { ...next, executor };
}

/**
 * The port's protocol with the retry count typed in `raw`: a whole number capped at
 * `MAX_PORT_RETRIES`. Zero is the default and, like an empty or unreadable field, is not written.
 */
export function withRetries(value: PortProtocol, raw: string): PortProtocol {
  const next: PortProtocol = { ...value };
  delete next.retries;
  const count = Math.min(Math.floor(Number(raw)), MAX_PORT_RETRIES);
  return raw.trim() && Number.isFinite(count) && count > 0 ? { ...next, retries: count } : next;
}

/** Longest pause limit the contract can hold: an unsigned 32-bit count of seconds. */
export const MAX_PAUSE_LIMIT_S = 4_294_967_295;

/**
 * The port's protocol with the pause limit typed in `raw`, in whole seconds capped at
 * `MAX_PAUSE_LIMIT_S`. An empty or unreadable field leaves it unset, so the robot keeps its own
 * limit; zero is not written either, as it would fail every pause the moment it began.
 */
export function withPauseLimit(value: PortProtocol, raw: string): PortProtocol {
  const next: PortProtocol = { ...value };
  delete next.pause_limit_s;
  const seconds = Math.min(Math.floor(Number(raw)), MAX_PAUSE_LIMIT_S);
  return raw.trim() && Number.isFinite(seconds) && seconds > 0 ? { ...next, pause_limit_s: seconds } : next;
}
