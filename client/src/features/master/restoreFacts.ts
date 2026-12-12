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
 * Reads the restore facts off the counters view. Read loosely: a view that does not carry one reads
 * as nothing to tell, and a reason this console does not know is not shown as one it does.
 */
export function restoreFacts(counters: Counters): RestoreFacts {
  const view = counters as Counters & {
    restore_blocked?: unknown;
    previous_restore_unknown?: unknown;
    unknown_restores?: unknown;
    overlapped_restores?: unknown;
  };
  const unknownRestores =
    typeof view.unknown_restores === 'number' && view.unknown_restores > 0 ? view.unknown_restores : 0;
  const blocked =
    typeof view.restore_blocked === 'string' && BLOCKED.has(view.restore_blocked)
      ? (view.restore_blocked as RestoreBlocked)
      : null;
  return {
    blocked,
    previousUnknown: view.previous_restore_unknown === true || unknownRestores > 0,
    unknownRestores,
    overlapped: Array.isArray(view.overlapped_restores)
      ? view.overlapped_restores.filter((id): id is string => typeof id === 'string')
      : [],
  };
}
