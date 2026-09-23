import type { TFunction } from 'i18next';
import { type components } from '../../api/types';

export type EquipmentPort = components['schemas']['EquipmentPort'];
export type PortOffset = components['schemas']['PortOffset'];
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
export function offsetOf(raw: unknown): PortOffset | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const o = raw as Record<string, unknown>;
  const ints = [o.x, o.y, o.z].map((v) => (typeof v === 'number' && Number.isFinite(v) ? Math.trunc(v) : null));
  if (ints.some((v) => v === null)) return null;
  return { x: ints[0] as number, y: ints[1] as number, z: ints[2] as number };
}

/** "250, 0, 1200 mm"; tables, read rows and tooltips share this text. */
export function formatOffset(offset: PortOffset | null | undefined): string | null {
  return offset ? `${offset.x}, ${offset.y}, ${offset.z} mm` : null;
}

/** First unused key: `A1`, `A2`, ... */
export function nextPortKey(ports: EquipmentPort[]): string {
  const used = new Set(ports.map((p) => p.id));
  for (let i = 1; ; i += 1) {
    const key = `A${i}`;
    if (!used.has(key)) return key;
  }
}

/** "n ports, m disabled"; shared by the instance table's port column and the port section header. */
export function summarizePorts(ports: EquipmentPort[], t: TFunction<'solution'>): string {
  if (ports.length === 0) return t('equipments.instances.ports.none');
  const off = ports.filter((p) => p.enabled === false).length;
  const head = t('equipments.instances.ports.count', { count: ports.length });
  return off > 0 ? `${head} · ${t('equipments.instances.ports.disabledCount', { count: off })}` : head;
}

/** Timeout of one protocol stage: the protocol default and this port's value (falls back to the default). */
export interface StageTimeout {
  index: number;
  name: string;
  base: number;
  current: number | undefined;
}

/**
 * One timeout line per stage, shared by the equipment port editor and the layout editor's
 * read rows. `overrides` is the contract field `timeout_overrides`.
 */
export function stageTimeouts(
  stages: ReadonlyArray<{ name: string; timeout_s: number }>,
  overrides: Record<string, number> | null | undefined,
): StageTimeout[] {
  return stages.map((stage, index) => ({
    index,
    name: stage.name,
    base: stage.timeout_s,
    current: overrides?.[String(index)],
  }));
}

/** `Equipment.ports` as a list; typed by the server, but defended because it is open JSON. */
export function portsOf(raw: unknown): EquipmentPort[] {
  if (!Array.isArray(raw)) return [];
  return raw.filter((p): p is EquipmentPort => typeof p === 'object' && p !== null && typeof (p as EquipmentPort).id === 'string');
}
