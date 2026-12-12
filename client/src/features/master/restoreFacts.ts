import type { components } from '../../api/types';

type Counters = components['schemas']['RobotCountersView'];

/** Why a robot that waits for its counters to be restored cannot be restored just now. */
export type RestoreBlocked = 'not_connected' | 'needs_update';

/** What the counters view tells about restoring beyond whether it can be done. */
export interface RestoreFacts {
  blocked: RestoreBlocked | null;
  /** An earlier restore's result is not known: a restore now goes from the last copy the server holds. */
  previousUnknown: boolean;
  /** How many earlier restore requests of this robot still have no known result. */
  unknownRestores: number;
  /**
   * The earlier restore requests a later restore overlapped. What their controllers counted is not
   * worked out here: a person checks that controller's record.
   */
  overlapped: string[];
}

const BLOCKED = new Set<string>(['not_connected', 'needs_update']);

/**
 * Reads the restore facts off the counters view. A reason this console does not know is not shown as
 * one it does.
 */
export function restoreFacts(counters: Counters): RestoreFacts {
  const blocked = counters.restore_blocked;
  return {
    blocked: blocked && BLOCKED.has(blocked) ? (blocked as RestoreBlocked) : null,
    previousUnknown: counters.previous_restore_unknown || counters.unknown_restores > 0,
    unknownRestores: counters.unknown_restores,
    overlapped: counters.overlapped_restores,
  };
}
