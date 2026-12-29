import type { components } from '../../api/generatedFleet';
import type { HeldMission } from './heldApi';
import type { FleetT } from './heldText';
import type { OnMismatch } from './useOnMismatch';

/** What an order says of which payload it moves, beside what was read or entered on site. See ADR-115. */
export type PayloadIdentity = components['schemas']['HeldPayloadIdentity'];

const STATES = ['not_scanned', 'match', 'mismatch', 'unreadable', 'person_confirmed'] as const;
export type IdentityState = (typeof STATES)[number];

/** The state this console has words for; null where there is nothing to compare or the word is new. */
export function identityState(identity: PayloadIdentity): IdentityState | null {
  return STATES.find((state) => state === identity.state) ?? null;
}

/** Whether the work stands until a person says which payload is aboard. */
export function awaitsPayloadId(row: Pick<HeldMission, 'waits_for'>): boolean {
  return row.waits_for === 'payload_id';
}

/**
 * Whether the robot took on another payload than the order's. Such an order never completes, wherever
 * the payload is put down, its own destination included.
 */
export function hasWrongPayload(row: Pick<HeldMission, 'cause' | 'outcome'>): boolean {
  return row.cause === 'payload_mismatch' || row.outcome === 'payload_mismatch';
}

/** What came of an identifier a person entered, as far as the console can tell. */
export type EnteredResult = 'match' | 'waits' | 'put_away' | 'carried' | 'mismatch';

/**
 * What came of an identifier just entered for `missionId`, by the rows held right after it; null where
 * they could not be read. The fleet's answer does not say: a payload that is not the order's either
 * waits for a place or, where `onMismatch` has it so, is put away or carried on and its row is gone.
 * One to be put away that still stands without a word on why may leave the next moment.
 */
export function enteredResult(
  ordered: boolean,
  missionId: string,
  held: readonly HeldMission[] | null,
  onMismatch: OnMismatch | null,
): EnteredResult {
  if (ordered) return 'match';
  if (held === null) return 'mismatch';
  const row = held.find((r) => r.mission_id === missionId);
  if (!row) return onMismatch === 'put_away' ? 'put_away' : onMismatch === 'carry_on' ? 'carried' : 'mismatch';
  if (onMismatch === 'put_away' && !row.not_put_away) return 'mismatch';
  return hasWrongPayload(row) ? 'waits' : 'mismatch';
}

/** The longest identifier the fleet takes, in characters. */
export const MAX_PAYLOAD_ID_CHARS = 100;

/** Why `typed` cannot be sent as an identifier, in words; null where it can. */
export function payloadIdRefusal(t: FleetT, typed: string): string | null {
  const id = typed.trim();
  if (id === '') return t('payloadId.enterFirst');
  if ([...id].length > MAX_PAYLOAD_ID_CHARS) return t('payloadId.tooLong', { max: MAX_PAYLOAD_ID_CHARS });
  // eslint-disable-next-line no-control-regex -- the fleet refuses these, and a label scanner may send them
  return /[\u0000-\u001f\u007f-\u009f]/.test(id) ? t('payloadId.badCharacter') : null;
}

/** Whether the fleet will take `typed` for the order's own payload: any will do where it names none. */
export function isOrdered(typed: string, identity: PayloadIdentity | null | undefined): boolean {
  return !identity?.expected || typed.trim() === identity.expected;
}
