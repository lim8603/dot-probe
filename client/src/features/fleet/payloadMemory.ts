import type { components } from '../../api/generatedFleet';
import type { ProblemDetail } from '../../api/types';
import type { AlarmLive, Robot, SlotLive } from './fleetTypes';
import { FleetRequestError, fleetRequest as send } from './fleetRest';

/**
 * The payload the fleet remembers aboard a robot between orders (ADR-035), and a
 * person's settlement of it. A robot so remembered takes only work pinned to it and does not leave
 * for a charger; the memory is the fleet's, the load sensor the robot's.
 */

/** Alarm the fleet raises while a robot's load sensor disagrees with its memory. */
export const PAYLOAD_MISMATCH_CODE = 'robot_payload_mismatch';

/** `unexpected` = a payload the fleet does not know of · `missing` = none where it remembers one. */
export type PayloadMismatch = 'unexpected' | 'missing';

/** The payloads of a robot that works its slots by name, slot by slot. See ADR-115. */
export interface RobotDeck {
  /** Every slot, in the order of the robot model's deck. */
  slots: readonly SlotLive[];
  /** How many hold a payload, and how many may: no sensor says, or the two disagree. */
  laden: number;
  unknown: number;
  /** The fleet remembers a payload aboard and in no slot, so nobody knows where it is. */
  unplaced: boolean;
}

export interface RobotPayload {
  /** What the fleet remembers aboard. */
  aboard: boolean;
  /** The robot's load sensor; `null` = it has none, so the fleet runs on its memory alone. */
  sensor: boolean | null;
  /** The fleet's standing mismatch on this robot, or `null`. */
  mismatch: PayloadMismatch | null;
  /** Slot by slot; `null` for a robot of one slot, whose payload the rest says all of. */
  deck: RobotDeck | null;
}

function deckOf(robot: Pick<Robot, 'payloadAboard' | 'deck'>): RobotDeck | null {
  const slots = robot.deck;
  if (!slots?.length) return null;
  const count = (carrying: SlotLive['carrying']) => slots.filter((slot) => slot.carrying === carrying).length;
  return {
    slots,
    laden: count('present'),
    unknown: count('unknown'),
    unplaced: robot.payloadAboard === true && !slots.some((slot) => slot.payload_aboard),
  };
}

/** Whether anything is, or may be, aboard: what a person has to see without opening the details. */
export function deckHolds(deck: RobotDeck): boolean {
  return deck.laden > 0 || deck.unknown > 0 || deck.unplaced;
}

/**
 * A robot's payload as the fleet sees it, or `null` on a rewind frame recorded before the fleet sent
 * its memory.
 *
 * The mismatch is read from the fleet's alarm, not from comparing memory and sensor here: the fleet
 * judges only a robot with no work under way, where the sensor of a working robot reads ahead of the
 * step it is on.
 */
export function robotPayload(
  robot: Pick<Robot, 'robotId' | 'payloadAboard' | 'load' | 'deck'>,
  alarms: readonly AlarmLive[],
): RobotPayload | null {
  if (robot.payloadAboard === undefined) return null;
  const alarm = alarms.find((a) => a.source === robot.robotId && a.code === PAYLOAD_MISMATCH_CODE);
  let mismatch: PayloadMismatch | null = null;
  if (alarm) {
    const variant = alarm.params?.variant;
    mismatch =
      variant === 'unexpected' || variant === 'missing'
        ? variant
        : robot.payloadAboard
          ? 'missing'
          : 'unexpected';
  }
  return { aboard: robot.payloadAboard, sensor: robot.load ?? null, mismatch, deck: deckOf(robot) };
}

/**
 * The mark a robot carries on the map and in lists: a mismatch outranks a payload. A robot with a deck
 * is marked by what its slots hold now; one with only slots nobody knows of is not, as a deck without
 * sensors reads so whenever it is empty.
 */
export function payloadMark(payload: RobotPayload | null): 'laden' | 'mismatch' | null {
  if (!payload) return null;
  if (payload.mismatch) return 'mismatch';
  return payload.aboard || (payload.deck?.laden ?? 0) > 0 ? 'laden' : null;
}

/** What a person says is aboard: in one `slot` of a robot, or of the whole robot where none is named. */
export interface PayloadWord {
  aboard: boolean;
  slot?: string;
}

/**
 * Whether the fleet remembers a payload aboard the robot once `word` is taken; `null` where only its
 * answer tells. A slot said to be empty leaves what is remembered of the others, and a payload in no
 * known slot beside one that is known does not show in the frame.
 */
export function carriesAfter({ deck }: RobotPayload, { aboard, slot }: PayloadWord): boolean | null {
  if (aboard || slot === undefined || !deck) return aboard;
  return deck.unplaced || deck.slots.some((other) => other.slot !== slot && other.payload_aboard) || null;
}

/** Which payload a slot holds, by its type and its identifier; empty where neither is known. */
export function slotWords(slot: SlotLive): string {
  return [slot.payload_type, slot.payload_id].filter(Boolean).join(' · ');
}

/** What a slot's sensor reads where that is not what the fleet judges of the slot; else `null`. */
export function sensorApart(slot: SlotLive): boolean | null {
  const judged = slot.carrying === 'unknown' ? null : slot.carrying === 'present';
  return typeof slot.load === 'boolean' && slot.load !== judged ? slot.load : null;
}

/** How many of a robot's slots hold a payload, as `1/2`; `null` for a robot of one slot, or with none placed. */
export function ladenSlots(payload: RobotPayload | null): string | null {
  const deck = payload?.deck;
  return deck && deck.laden > 0 ? `${deck.laden}/${deck.slots.length}` : null;
}

/**
 * How a person's settlement ended. Taken, it is `laden` or `clear`: whether the fleet remembers a
 * payload aboard the robot now, in whichever slot. A refusal names the robot's work that says where its payload is,
 * so the person settles it there: `held` = a held mission, settled on the hold · `under_way` = work
 * under way · `refused` = a reason this console does not know.
 */
export type PayloadSettleResult = 'laden' | 'clear' | 'held' | 'under_way' | 'refused';

/**
 * Which work a 409 names. A body that is not the fleet's JSON (a proxy's page, an empty body) names
 * none: the write was still refused, so it reads as a refusal rather than a failure.
 */
function refusalOf(problem: ProblemDetail | undefined): PayloadSettleResult {
  const code = problem?.reason_code;
  return code === 'held' || code === 'under_way' ? code : 'refused';
}

/**
 * A person says what is aboard `robotId`, or in a slot of it; recorded with who did it.
 *
 * @returns `laden` or `clear`, or the refusal the fleet answered when the robot's own work says where its
 *   payload is.
 * @throws `Error` with the server's reason for anything else (404 = the fleet holds no such robot,
 *   400 = the robot has no such slot).
 */
export async function settleRobotPayload(
  robotId: string,
  word: PayloadWord,
  token: string,
): Promise<PayloadSettleResult> {
  try {
    const taken = await send(`/robots/${encodeURIComponent(robotId)}/payload`, token, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(word),
    });
    const { aboard } = (await taken.json()) as components['schemas']['RobotPayloadSettled'];
    return aboard ? 'laden' : 'clear';
  } catch (err) {
    if (err instanceof FleetRequestError && err.status === 409) return refusalOf(err.problem);
    throw err;
  }
}
