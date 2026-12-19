import type { components } from '../../api/generatedFleet';

type BootPhase = components['schemas']['BootPhase'];
type FleetRunStatus = components['schemas']['FleetRunStatus'];

/**
 * Why a fleet that answers takes no orders, named after its `live.*` line (and `…NoOrders`): it
 * waits for its solution's handover, or it is a standby. A standby that cannot take over on its own
 * reads apart from one that waits its turn, as a person has to act: an incompatible one (its build
 * and the fleet database's schema do not match, either way) or one held for a person to promote.
 */
export type NotTaking = 'awaitingHandover' | 'standby' | 'standbyIncompatible' | 'standbyManual';

const NOT_TAKING: Readonly<Record<BootPhase, NotTaking | null>> = {
  standby: 'standby',
  standby_incompatible: 'standbyIncompatible',
  standby_manual: 'standbyManual',
  awaiting_handover: 'awaitingHandover',
  reclaiming: null,
  serving: null,
  stopping: null,
};

/** The line for `phase`; null while the fleet takes orders, stops (said apart), or is not read. */
export function notTakingOf(phase: BootPhase | null | undefined): NotTaking | null {
  return phase ? (NOT_TAKING[phase] ?? null) : null;
}

/**
 * How long the oldest order event may wait for the event stream before the console says so. The
 * fleet sends events within a poll of their commit, retries a failing stream at most 10 s apart and
 * measures the wait every 5 s; 30 s is three of its longest retries, so a passing stream error is
 * not shown and a stream that is not taking events is.
 */
export const STREAM_BEHIND_AFTER_MS = 30_000;

/** Order events the ledger holds and the event stream has not taken: how many, the oldest's wait. */
export interface StreamBehind {
  unsent: number;
  /** Whole seconds. */
  oldestS: number;
}

/**
 * Order events held back from the event stream past {@link STREAM_BEHIND_AFTER_MS}, from the fleet's
 * `/status`; null otherwise. Nothing measured (`null` counts) is neither zero nor a backlog, and
 * shows nothing: a standby or a fleet without a stream has nothing to send, the first measurement
 * comes within moments, and a ledger that does not answer stands as its own band.
 */
export function streamBehindOf(
  status: Pick<FleetRunStatus, 'unsent_order_events' | 'oldest_unsent_order_event_age_ms'> | null,
): StreamBehind | null {
  const unsent = status?.unsent_order_events;
  const age = status?.oldest_unsent_order_event_age_ms;
  if (unsent == null || age == null || unsent < 1 || age < STREAM_BEHIND_AFTER_MS) return null;
  return { unsent, oldestS: Math.floor(age / 1000) };
}
