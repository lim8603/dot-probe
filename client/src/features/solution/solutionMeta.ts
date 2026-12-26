import type { ChipProps } from '@mui/material';
import type { TFunction } from 'i18next';

/**
 * Solution display metadata (ADR-020).
 *
 * The two state axes never share a badge:
 * - promotion axis `lifecycle`: draft -> live <-> retired
 * - run axis `state`: Created / Running(...) / Stopping / Stopped / Error
 */

/**
 * Promotion axis badge: live filled success, a draft (shown as "simulation") outlined primary,
 * retired filled grey.
 */
export function lifecycleChip(value: string): {
  color: ChipProps['color'];
  variant: ChipProps['variant'];
} {
  switch (value) {
    case 'live':
      return { color: 'success', variant: 'filled' };
    case 'retired':
      return { color: 'default', variant: 'filled' };
    default:
      return { color: 'primary', variant: 'outlined' };
  }
}

/** Whether the solution is running; the same test as the server's `is_running`. */
export function isRunning(state: string): boolean {
  return state.startsWith('Running');
}

type StateWord = 'created' | 'runningSimulation' | 'runningLive' | 'stopping' | 'stopped' | 'error';
type StateLabelKey = `solutions.state.${StateWord}` | `solutions.lifecycle.${'draft' | 'live' | 'retired'}`;

const STATE_KEYS: Record<string, StateWord> = {
  Created: 'created',
  'Running(Simulation)': 'runningSimulation',
  'Running(Live)': 'runningLive',
  Stopping: 'stopping',
  Stopped: 'stopped',
  Error: 'error',
};

/**
 * Raw run state or lifecycle value to a locale key (`solutions.state.*` /
 * `solutions.lifecycle.*`); a history entry's `from` and `to` carry either. Unknown values
 * give `null` and the caller shows the raw value.
 */
export function stateLabelKey(value: string): StateLabelKey | null {
  if (value in STATE_KEYS) return `solutions.state.${STATE_KEYS[value]}`;
  if (value === 'draft' || value === 'live' || value === 'retired') return `solutions.lifecycle.${value}`;
  return null;
}

/**
 * Number of assigned robots: the sum of each assignment's `instances`. Rows without
 * instances count zero; quantity-only rows are retired (ADR-073).
 */
export function robotCountOf(assignments: unknown): number {
  if (!Array.isArray(assignments)) return 0;
  return assignments.reduce<number>((sum, item) => {
    if (!item || typeof item !== 'object') return sum;
    const row = item as { instances?: unknown };
    return sum + (Array.isArray(row.instances) ? row.instances.length : 0);
  }, 0);
}

/**
 * Robots assigned in `before` that `after` assigns nowhere, in their order; one moved to another
 * model's row stays assigned.
 */
export function removedRobots(
  before: ReadonlyArray<{ instances: string[] }>,
  after: ReadonlyArray<{ instances: string[] }>,
): string[] {
  const kept = new Set(after.flatMap((row) => row.instances));
  return before.flatMap((row) => row.instances).filter((id) => !kept.has(id));
}

/**
 * "Update available": a newer background version number has been published than the pinned
 * one. A pin never moves by itself (ADR-020), so this is a notice, not a state.
 */
export function updateAvailable(row: {
  map_version_no?: number | null;
  map_latest_version_no?: number | null;
}): boolean {
  return (
    row.map_version_no != null &&
    row.map_latest_version_no != null &&
    row.map_latest_version_no > row.map_version_no
  );
}

/** Short world pack hash for background pin labels (`@a1b2c3d4`). */
export function shortHash(hash: string): string {
  return hash.length > 8 ? hash.slice(0, 8) : hash;
}

/** A message a server sends among another message's values (ADR-076). */
interface NestedMessage {
  code: string;
  params?: Record<string, unknown>;
  text: string;
}

function isNestedMessage(value: unknown): value is NestedMessage {
  const message = value as Partial<NestedMessage> | null;
  return typeof message?.code === 'string' && typeof message.text === 'string';
}

/**
 * Interpolation values for a coded server message (ADR-076): a list reads as a comma-separated run,
 * a message among the values in the operator's language (its English `text` for a code the console
 * does not know), anything else as it came.
 *
 * @param t - Bound to the `solution` namespace.
 */
export function messageParams(
  t: TFunction<'solution'>,
  params: Record<string, unknown> | null | undefined,
): Record<string, unknown> {
  const worded = (value: unknown): unknown => {
    if (Array.isArray(value)) return value.map(worded).join(', ');
    if (!isNestedMessage(value)) return value;
    return t(`server.${value.code}` as 'server.gate', {
      ...messageParams(t, value.params),
      defaultValue: value.text,
    });
  };
  return Object.fromEntries(Object.entries(params ?? {}).map(([name, value]) => [name, worded(value)]));
}

/**
 * Display order of the gate groups, one tile per group (ADR-075). The server catalogue
 * supplies the checks.
 */
export const GATE_GROUPS = [
  'composition',
  'route_graph',
  'geometry',
  'ports_instructions',
  'simulation',
] as const;
