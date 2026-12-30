import type { useTranslation } from 'react-i18next';

import { formatDateTime } from '../../lib/dateFormat';
import { ALARM_PREFIX } from './intake';
import { knownReason, nameKey, readPath } from '../master/robotSettingsForm';
import { refusalWords } from './poseRequest';

type FleetT = ReturnType<typeof useTranslation<'fleet'>>['t'];
type Params = Record<string, string> | null | undefined;

/**
 * Times inside sentence values arrive as the database writes them, in UTC
 * (`2026-11-16 10:19:22.689634+00`). A value named `*_at` reads in the viewer's local time like
 * every other time on screen; one that does not parse stays as sent.
 */
function localTimes(params: Params): Params {
  if (!params) return params;
  let out: Record<string, string> | null = null;
  for (const [key, value] of Object.entries(params)) {
    if (!key.endsWith('_at')) continue;
    // To ISO 8601: `T` between date and time, milliseconds only, and a `+hh:mm` offset.
    const iso = value
      .trim()
      .replace(' ', 'T')
      .replace(/(\.\d{3})\d+/, '$1')
      .replace(/([+-]\d{2})$/, '$1:00');
    const shown = formatDateTime(iso);
    if (shown === '—') continue;
    out ??= { ...params };
    out[key] = shown;
  }
  return out ?? params;
}

/** Why a charge cycle failed, as the fleet and the robot name it, worded under `alarm.chargeFailReason`. */
const CHARGE_FAIL_REASONS = new Set([
  'cancelled',
  'emergency_stop',
  'path_refused',
  'path_failed',
  'path_dropped',
  'soc_not_rising',
  'charge_ended',
]);

/** What failed in the handshake with a charger: `handshake:<cause>`. */
const HANDSHAKE_CAUSES = new Set(['no_signal', 'equipment_delay', 'pose_tolerance', 'interlock', 'robot_action']);

/** Reasons only whose start is fixed, followed by free words: the planner's, and the charger's setup. */
const CHARGE_FAIL_PREFIXES: ReadonlyArray<[string, string]> = [
  ['no route reaches the charger:', 'no_route'],
  ['equipment.protocol:', 'charger_setup'],
  ['equipment:', 'charger_setup'],
];

/**
 * A failed charge's `reason` in words: what happened (`reason`) and where to look
 * (`reason_check`). The value is free text from the fleet or the robot, so a known value or start
 * gets its words and anything else reads as sent, with the general places to look.
 */
function chargeFailReason(t: FleetT, params: Params): Params {
  const raw = params?.reason;
  if (raw === undefined) return params;
  let key = 'unknown';
  let detail = raw;
  if (CHARGE_FAIL_REASONS.has(raw)) {
    key = raw;
  } else if (raw.startsWith('handshake:')) {
    const cause = raw.slice('handshake:'.length);
    key = HANDSHAKE_CAUSES.has(cause) ? `handshake_${cause}` : 'handshake';
    detail = cause;
  } else {
    const prefixed = CHARGE_FAIL_PREFIXES.find(([start]) => raw.startsWith(start));
    if (prefixed) key = prefixed[1];
  }
  return {
    ...params,
    reason: t(`alarm.chargeFailReason.${key}.what`, { detail, defaultValue: raw }),
    reason_check: t(`alarm.chargeFailReason.${key}.check`, { detail, defaultValue: '' }),
  };
}

/**
 * The drain a late charge trip was judged with, in words (`drain`): the rate on its way and, once
 * the fleet sends it, the rate standing beside it. A standing rate read wrong (thousands of percent
 * an hour, from a charge set back at once) makes a trip late that is not, and a person sees it
 * only if the sentence says it. An alarm from a fleet that does not send it reads one rate.
 */
function tripDrain(t: FleetT, params: Params): Params {
  if (!isNumber(params?.drain_pct_h)) return params;
  const stand = isNumber(params.stand_pct_h) ? params.stand_pct_h : undefined;
  const drain = stand
    ? t('alarm.tripDrain.both', { drive: params.drain_pct_h, stand })
    : t('alarm.tripDrain.one', { drive: params.drain_pct_h });
  return { ...params, drain };
}

/**
 * The robots in the way that cannot be told to move (`stuck`), each with why in words. The fleet
 * writes them as `AMR-1 (silent), AMR-2 (alarm:MOTOR_STALL)`, by the reasons it gives for a robot
 * that takes no work; one this build has no words for reads as sent.
 */
function stuckRobots(t: FleetT, params: Params): Params {
  if (!params?.stuck) return params;
  const words = params.stuck.split(', ').map((entry) => {
    const [, robot, reason] = /^(.+) \(([^()]+)\)$/.exec(entry) ?? [];
    if (!robot || !reason) return entry;
    const code = reason.startsWith(ALARM_PREFIX) ? reason.slice(ALARM_PREFIX.length) : null;
    const why = code
      ? t('alarm.stuckByAlarm', { code })
      : (t as (key: string, options: { defaultValue: string }) => string)(`intake.reason.${reason}`, {
          defaultValue: reason,
        });
    return `${robot} — ${why}`;
  });
  // The reasons hold commas of their own.
  return { ...params, stuck: words.join(' · ') };
}

/**
 * What keeps a robot from getting on, in words. Behind robots that cannot be told to move: where it
 * stands (`at`, none when the fleet names no node or zone) and who is in its way (`in_way`), the
 * others in the way only where there are some, so a single robot is not named twice. For one that
 * moves and gets no nearer: the robot it last gave way to (`gave_way`), none when the fleet names none.
 */
function stallWords(t: FleetT, params: Params): Params {
  if (!params?.stuck) {
    return { ...params, gave_way: params?.holders ? t('alarm.lastGaveWay', { holders: params.holders }) : '' };
  }
  const { nodes, zones, holders = '' } = params;
  const stuck = stuckRobots(t, params)?.stuck ?? params.stuck;
  const at = nodes ? t('alarm.stuckAt.nodes', { nodes }) : zones ? t('alarm.stuckAt.zones', { zones }) : '';
  const others = holders.split(', ').length > params.stuck.split(', ').length;
  const in_way = others ? t('alarm.inWay.some', { holders, stuck }) : t('alarm.inWay.all', { stuck });
  return { ...params, at, in_way };
}

/**
 * The robots with nothing to do that stand on chargers this one could use, in words
 * (`on_chargers`): none when the fleet names no `holders`, so the sentence reads without them.
 * Those that cannot be told to move are named with why.
 */
function chargerHolders(t: FleetT, params: Params): Params {
  const holders = params?.holders;
  const stuck = stuckRobots(t, params)?.stuck;
  const words = holders ? t('alarm.onChargers', { holders }) : '';
  return { ...params, on_chargers: stuck ? `${words}${t('alarm.onChargersStuck', { stuck })}` : words };
}

/**
 * The orders whose work an alarm says is held back, in words (`waiting_orders`): the few the fleet
 * names of `order_count`, and how many more. None when it names no `orders`, as for work no order
 * asked for, so the sentence reads without them.
 */
function waitingOrders(t: FleetT, params: Params): Params {
  const orders = params?.orders;
  if (!orders) return { ...params, waiting_orders: '' };
  const more = Number(params.order_count) - orders.split(', ').length;
  const words = more > 0 ? t('alarm.waitingOrders.more', { orders, more }) : t('alarm.waitingOrders.all', { orders });
  return { ...params, waiting_orders: words };
}

/**
 * The settings an alarm lists (`path`) by their names on the robot model's card. The fleet writes them
 * as the contract does, each with its reason beside it where they differ, and counts the rest:
 * `fork (not_fitted), alarms.MOTOR_STALL.grade (stop_lowered), +3`.
 */
function settingNames(t: FleetT, params: Params): Params {
  if (!params?.path) return params;
  const word = t as unknown as (key: string, options: { ns: string }) => string;
  const tSolution = (key: string) => word(key, { ns: 'solution' });
  const words = params.path.split(', ').map((entry) => {
    const [, written, reason] = /^(\S+?)(?: \((\w+)\))?$/.exec(entry) ?? [];
    if (!written || written.startsWith('+')) return entry;
    const { path, code } = readPath(written);
    const name = path === 'unknown' ? written : tSolution(`robotSettings.name.${nameKey(path)}`);
    const named = code ? `${name} ${code}` : name;
    return reason ? `${named} (${tSolution(`robotSettings.reason.${knownReason(reason)}`)})` : named;
  });
  return { ...params, path: words.join(', ') };
}

/** Why work broke off, in words (`reason`); a code this build has no words for reads as sent. */
function breakReason(t: FleetT, params: Params): Params {
  if (!params?.reason) return params;
  return { ...params, reason: t(`held.causes.${params.reason}`, { defaultValue: params.reason }) };
}

/**
 * Who failed the work of an order that was given out too often, in words (`failed_by`): one robot
 * again and again, or several one after another, which is laid to the place they failed at.
 */
function failedBy(t: FleetT, params: Params): Params {
  if (!params?.robots) return params;
  const { robots, times } = params;
  const reason = breakReason(t, params)?.reason;
  const detail = [
    robots,
    ...(times ? [t('alarm.failedBy.times', { times })] : []),
    ...(reason ? [t('alarm.failedBy.last', { reason })] : []),
  ].join(' · ');
  const robot_count = robots.split(', ').length;
  const failed_by = robot_count > 1 ? t('alarm.failedBy.many', { robot_count, detail }) : t('alarm.failedBy.one', { detail });
  return { ...params, failed_by };
}

/**
 * The slots a robot and its model do not both name, in words (`apart`): each side only where it has
 * some, the fleet writing `-` for none.
 */
function slotsApart(t: FleetT, params: Params): Params {
  const named = (slots: string | undefined) => (slots && slots !== '-' ? slots : null);
  const robot = named(params?.robot_only);
  const model = named(params?.model_only);
  const apart = [
    ...(robot ? [t('alarm.deckApart.robot', { slots: robot })] : []),
    ...(model ? [t('alarm.deckApart.model', { slots: model })] : []),
  ].join(' · ');
  return { ...params, apart };
}

/** What robots are connected over, by its name (`medium`). */
function mediumName(t: FleetT, params: Params): Params {
  if (!params?.medium) return params;
  return { ...params, medium: t(`signalMap.media.${params.medium}`, { defaultValue: params.medium }) };
}

/** Codes with values the console puts into words before the sentence takes them. */
const WORDED_VALUES: Readonly<Record<string, (t: FleetT, params: Params) => Params>> = {
  fleet_order_behind_idle: waitingOrders,
  fleet_port_protocol_missing: waitingOrders,
  fleet_robot_pio_missing: waitingOrders,
  fleet_route_unavailable: waitingOrders,
  order_failed: failedBy,
  order_given_again: breakReason,
  order_keeps_breaking_off: breakReason,
  order_partially_completed: failedBy,
  robot_charge_failed: chargeFailReason,
  robot_charge_trip_late: tripDrain,
  robot_charge_waiting: chargerHolders,
  robot_deck_mismatch: slotsApart,
  robot_drive_stalled: stallWords,
  robot_settings_refused: settingNames,
  robot_settings_unsupported: settingNames,
  signal_dead_zone_found: mediumName,
};

/** A robot's id as the fleet writes it into a sentence value, alone or with a reason: `<id> (silent)`. */
const ROBOT_ID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}(?=$| \()/i;

/**
 * Robot ids among the values, as the robots' names: an id is not something a person reads. A key
 * does not tell an id apart (`robot` is an id on one code, a serial or a time zone on others), so
 * only a value shaped as an id is replaced, alone or in a list of robots (`AMR-1, <id>`), where the
 * fleet writes the id of one without a serial. One the roster does not know reads as its start, as
 * an alarm's subject does.
 */
function robotNames(params: Params, robotName: ((robotId: string) => string | null) | undefined): Params {
  if (!params) return params;
  let out: Record<string, string> | null = null;
  for (const [key, value] of Object.entries(params)) {
    const parts = value.split(', ');
    if (!parts.some((part) => ROBOT_ID.test(part))) continue;
    out ??= { ...params };
    out[key] = parts
      .map((part) => part.replace(ROBOT_ID, (id) => robotName?.(id) ?? id.slice(0, 8)))
      .join(', ');
  }
  return out ?? params;
}

/** Codes whose worded variant a value other than `variant` names: the code and that value's key. */
const VARIANT_KEYS: Readonly<Record<string, string>> = {
  robot_charge_trip_late: 'reason',
};

/**
 * A slot the values did not fill: i18next keeps `{{name}}` as written when the value is missing,
 * and a sentence with one in it says less than the server's own.
 */
const UNFILLED_SLOT = /\{\{[^}]*\}\}/;

/** A slot a percent sign follows, as a sentence's words write it: `{{battery}}%`, `{{to_pct}} %`. */
const PERCENT_SLOT = /\{\{(\w+)\}\}\s?%/g;

function isNumber(value: string | undefined): value is string {
  return value !== undefined && value.trim() !== '' && Number.isFinite(Number(value));
}

/**
 * The values without the empty ones. An empty value says nothing, as a missing one does, and
 * i18next would fill a slot with it silently; left out, the slot stays unfilled and shows.
 */
function withoutEmpty(params: Params): Params {
  if (!params || !Object.values(params).includes('')) return params;
  return Object.fromEntries(Object.entries(params).filter(([, value]) => value !== ''));
}

/**
 * Whether every slot `words` puts a percent sign after holds a number. The slots are read from the
 * words themselves, so a new sentence with a percent is checked without being listed here.
 */
function percentsHold(words: string, values: Params): boolean {
  return [...words.matchAll(PERCENT_SLOT)].every(([, key]) => isNumber(values?.[key]));
}

/**
 * Codes with a worded variant for when a count is above zero, named after that count's key. The
 * fleet sends the count on every raise, `0` included, so a zero keeps the code's own sentence.
 */
const NONZERO_VARIANTS: Readonly<Record<string, string>> = {
  fleet_stop_waiting: 'held',
  fleet_world_swap_waiting: 'moving',
};

/**
 * Codes with a worded variant for when a flag is `"true"`, named after that flag's key. The fleet
 * sends the flag on every raise, `"false"` included, which keeps the code's own sentence.
 */
const FLAG_VARIANTS: Readonly<Record<string, string>> = {
  fleet_counters_untaken: 'stale',
};

/**
 * Codes with a worded variant for when a value is there at all, named after that value's key: it
 * tells one alarm from another under the same code, whatever `variant` says beside it.
 */
const PRESENT_VARIANTS: Readonly<Record<string, string>> = {
  order_failed: 'robots',
  order_partially_completed: 'robots',
  robot_drive_stalled: 'stuck',
  robot_task_mismatch: 'moved_m',
};

/**
 * Codes with a worded variant for an alarm at a grade, where that grade asks something else of a
 * person and no value says so.
 */
const GRADE_VARIANTS: Readonly<Record<string, { grade: string; variant: string }>> = {
  robot_position_implausible: { grade: 'Danger', variant: 'lasting' },
};

/**
 * Codes whose worded variant is told apart again where a value is there, named after that value's key
 * behind it (`missing_slot`): the same disagreement, and a narrower place to look.
 */
const NARROWED_VARIANTS: Readonly<Record<string, string>> = {
  robot_payload_mismatch: 'slot',
};

/** The worded variant `params` and `grade` pick for `code`, as an i18next context. */
function variantOf(code: string, params: Params, grade: string | null | undefined): string | undefined {
  const present = PRESENT_VARIANTS[code];
  if (present && params?.[present]) return present;
  const graded = GRADE_VARIANTS[code];
  if (graded && graded.grade === grade) return graded.variant;
  const count = NONZERO_VARIANTS[code];
  if (count) return Number(params?.[count]) > 0 ? count : undefined;
  const flag = FLAG_VARIANTS[code];
  if (flag) return params?.[flag] === 'true' ? flag : undefined;
  const variant = params?.[VARIANT_KEYS[code] ?? 'variant'];
  const narrowed = NARROWED_VARIANTS[code];
  return variant && narrowed && params?.[narrowed] ? `${variant}_${narrowed}` : variant;
}

/**
 * The alarm sentence in the viewer's language: the console's words for `code` filled with
 * `params`, else `fallback` (the server's sentence). A robot's own alarm whose code has no words
 * here reads as the robot wrote it.
 *
 * `params.variant`, or the value `VARIANT_KEYS` names for the code, or a count `NONZERO_VARIANTS`
 * names being above zero, or a flag `FLAG_VARIANTS` names being `"true"`, picks a worded variant of
 * one code as an i18next context (`order_payload_held_restart_suspect`). Ahead of these, a value
 * `PRESENT_VARIANTS` names being there does, then `grade` as `GRADE_VARIANTS` says. A value
 * `NARROWED_VARIANTS` names being there narrows the variant picked. A variant without words
 * reads as the code's own sentence. Words that would leave a slot unfilled (an empty value counts as
 * none), or put a percent sign after a value that is not a number, give way to `fallback`.
 * `robotName` gives the names of the robots the values name by id. For an alarm that stands, use
 * {@link standingAlarmSentence}, which leaves none of these out.
 */
export function alarmSentence(
  t: FleetT,
  code: string | null | undefined,
  params: Params,
  fallback: string | null | undefined,
  robotName?: (robotId: string) => string | null,
  grade?: string | null,
): string | null {
  if (code) {
    const timed = robotNames(localTimes(withoutEmpty(params)), robotName);
    const values = WORDED_VALUES[code]?.(t, timed) ?? timed;
    const key = `alarm.message.${code}`;
    const context = variantOf(code, params, grade);
    // A code is only known as it comes, so its key is not checked against the bundle's.
    const word = t as unknown as (key: string, options: object) => string;
    // Asked without values, i18next hands back the words with their slots as written.
    const words = word(key, { context, defaultValue: '' });
    const worded = word(key, { ...values, context, defaultValue: '' });
    if (worded && !UNFILLED_SLOT.test(worded) && percentsHold(words, values)) return worded;
  }
  return fallback ?? null;
}

/** {@link alarmSentence} of an alarm that stands. */
export function standingAlarmSentence(
  t: FleetT,
  alarm: { code: string; params?: Params; message: string; grade: string },
  robotName: (robotId: string) => string | null,
): string | null {
  return alarmSentence(t, alarm.code, alarm.params, alarm.message, robotName, alarm.grade);
}

/**
 * Why an order or a mission ended, in the viewer's language; null for a code this console has no words
 * for, whose event then says its own detail. Work that failed after a person had it held was not
 * cancelled, though a record from before the fleet had a word for that says an operator's cancel.
 */
function endReason(t: FleetT, kind: string | undefined, code: string | null | undefined): string | null {
  if (!code) return null;
  if (code === 'operator_cancel' && kind?.endsWith('Failed')) return t('held.byPerson');
  return t(`held.causes.${code}`, { defaultValue: '' }) || null;
}

/**
 * A mission's name in the viewer's language, with why it ended after it when that is known: `ended`,
 * else the failure as the server wrote it. A name without words here reads as `fallback`, the server's
 * English line.
 */
export function missionName(
  t: FleetT,
  code: string,
  params: Params,
  fallback: string | null | undefined,
  ended: string | null = null,
): string | null {
  const name = t(`missionName.${code}`, { ...params, defaultValue: '' });
  if (!name) return fallback ?? null;
  const why = ended ?? params?.error;
  return why ? `${name} — ${why}` : name;
}

/** Locale key under `order.reject` per fleet `RejectionReason` name; the dialog's own wording where it has one. */
const REJECTION_KEYS = {
  FleetNotReady: 'fleetNotReady',
  ExternalIdConflict: 'externalIdConflict',
  QueueOverflow: 'queueOverflow',
  DestinationUnavailable: 'destinationUnavailable',
  NoRoute: 'noRoute',
  NoCapableRobot: 'noCapableRobot',
  PositionUnknown: 'positionUnknown',
  UnknownJobTemplate: 'unknownJobTemplate',
  UnboundTemplateBinding: 'unboundTemplateBinding',
  UnknownRobot: 'unknownRobotServer',
  NoServicePoint: 'noServicePoint',
  PortDirectionMismatch: 'portDirectionMismatch',
  DropWithoutRobot: 'dropWithoutRobot',
  MoveIntoDock: 'moveIntoDock',
  UnknownPayloadType: 'unknownPayloadType',
} as const;

/**
 * Why the fleet refused an order, in the viewer's language. The fleet sends the reason as its
 * discriminant name, on the submit receipt and on the `OrderRejected` event alike, and leaves the
 * wording to the console; a name this table does not know yet still shows, inside the generic line.
 */
export function rejectionSentence(t: FleetT, reason: string | null | undefined): string {
  const key = reason && reason in REJECTION_KEYS ? REJECTION_KEYS[reason as keyof typeof REJECTION_KEYS] : undefined;
  return key ? t(`order.reject.${key}`) : t('order.reject.refused', { reason: reason ?? '' });
}

/**
 * What a robot said to a position sent to it (`RobotPoseAnswered`): taken, refused and why, or no
 * answer; `null` for a word this console does not know.
 */
function poseAnswer(t: FleetT, params: Params, text: string | null | undefined): string | null {
  const count = (key: string) => (isNumber(params?.[key]) ? Number(params[key]) : null);
  switch (params?.state) {
    case 'taken':
      return t('poseSend.answer.taken');
    case 'no_answer':
      return t('poseSend.answer.noAnswer');
    case 'refused': {
      const refused = { refusal: params.refusal, off_mm: count('off_mm'), off_mrad: count('off_mrad'), robot_text: text };
      return `${t('poseSend.answer.refused')} · ${refusalWords(t, refused)}`;
    }
    default:
      return null;
  }
}

/** Why an emergency stop was set; one this console does not know reads as written. */
export function stopCause(t: FleetT, cause: string): string {
  return t(`estopStatus.cause.${cause}`, { defaultValue: cause });
}

/** What kind of actor set a stop, for one whose name is not known. */
export function stopActor(t: FleetT, kind: string | undefined): string {
  return t(`estopStatus.actor.${kind}`, { defaultValue: t('estopStatus.actor.unknown') });
}

/**
 * An event's detail line: a refused order's reason, why an order or a mission ended, a robot's answer
 * to a position sent to it, a mission event's name or an alarm's sentence in the viewer's language, else
 * the event's own detail.
 */
export function eventDetail(
  t: FleetT,
  event: {
    kind?: string;
    code?: string | null;
    params?: Params;
    detail?: string | null;
    severity?: string | null;
    end_reason?: string | null;
  },
  robotName?: (robotId: string) => string | null,
): string | null {
  if (event.kind === 'OrderRejected' && event.detail) return rejectionSentence(t, event.detail);
  const ended = endReason(t, event.kind, event.end_reason);
  if (ended && event.kind?.startsWith('Order')) {
    // A cancel's detail says whether a robot had the work already, which decides where to look.
    const reached = event.kind === 'OrderCancelled' && t(`cancelReached.${event.detail}`, { defaultValue: '' });
    return reached ? `${ended} · ${reached}` : ended;
  }
  if (event.kind === 'RobotPoseAnswered') return poseAnswer(t, event.params, event.detail) ?? event.detail ?? null;
  if (event.kind === 'EstopEngaged' && event.params?.cause) return stopCause(t, event.params.cause);
  if (event.kind === 'EstopReleased' && event.params?.scope === 'fleet') return t('estopStatus.wholeFleet');
  if (event.kind?.startsWith('Mission')) {
    // The server writes the name, and after a dash how it failed; the reason in words takes that place.
    const name = event.kind === 'MissionFailed' ? event.detail?.split(' — ', 1)[0] : event.detail;
    const line = ended ? [name, ended].filter(Boolean).join(' — ') : (event.detail ?? null);
    return event.code ? missionName(t, event.code, event.params, line, ended) : line;
  }
  if (!event.code) return event.detail ?? null;
  const sentence = alarmSentence(t, event.code, event.params, event.detail, robotName, event.severity);
  // The sentence is worded for an alarm that stands; one that cleared says that it was so.
  return event.kind === 'AlarmCleared' && sentence ? t('alarm.cleared', { sentence }) : sentence;
}

/**
 * An event's headline in the viewer's language. An alarm that does not stand, a one-off fact the
 * server files outside the alarm lane, reads as noted rather than raised.
 */
export function eventHeadline(t: FleetT, event: { kind: string; category?: string | null }): string {
  const key = event.kind === 'AlarmRaised' && event.category !== 'Alarm' ? 'AlarmNoted' : event.kind;
  return t(`event.${key}`, { defaultValue: event.kind });
}

/**
 * Who a standing alarm is about: a robot by its name, the fleet itself, or an order by the
 * upstream's id; else the start of the raw source.
 */
export function alarmSubject(
  t: FleetT,
  alarm: { source: string; params?: Params },
  robotName: (robotId: string) => string | null,
): string {
  const robot = robotName(alarm.source);
  if (robot) return robot;
  if (alarm.source === 'fleet') return t('alarm.subject.fleet');
  if (alarm.params?.order) return t('alarm.subject.order', { order: alarm.params.order });
  return alarm.source.slice(0, 8);
}

/** Elapsed time as `m:ss`; `—` when nowMs or raised_at is missing or the difference is negative. */
export function formatElapsed(nowMs: number | null, raisedAtMs: number): string {
  if (nowMs === null) return '—';
  const secs = Math.floor((nowMs - raisedAtMs) / 1000);
  if (secs < 0) return '—';
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${String(s).padStart(2, '0')}`;
}
