import type { useTranslation } from 'react-i18next';

import { formatDateTime } from '../../lib/dateFormat';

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

/**
 * The alarm sentence in the viewer's language: the console's words for `code` filled with
 * `params`, else `fallback` (the server's sentence). A robot's own alarm whose code has no words
 * here reads as the robot wrote it.
 *
 * `params.variant` picks a worded variant of one code, as an i18next context
 * (`order_payload_held_restart_suspect`).
 */
export function alarmSentence(
  t: FleetT,
  code: string | null | undefined,
  params: Params,
  fallback: string | null | undefined,
): string | null {
  if (code) {
    const worded = t(`alarm.message.${code}`, {
      ...localTimes(params),
      context: params?.variant,
      defaultValue: '',
    });
    if (worded) return worded;
  }
  return fallback ?? null;
}

/**
 * A mission's name in the viewer's language, with the failure cause after it when there is one,
 * else `fallback` (the server's English line).
 */
export function missionName(
  t: FleetT,
  code: string,
  params: Params,
  fallback: string | null | undefined,
): string | null {
  const name = t(`missionName.${code}`, { ...params, defaultValue: '' });
  if (!name) return fallback ?? null;
  return params?.error ? `${name} — ${params.error}` : name;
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
 * An event's detail line: a refused order's reason, a mission event's name or an alarm's sentence
 * in the viewer's language, else the event's own detail.
 */
export function eventDetail(
  t: FleetT,
  event: { kind?: string; code?: string | null; params?: Params; detail?: string | null },
): string | null {
  if (event.kind === 'OrderRejected' && event.detail) return rejectionSentence(t, event.detail);
  if (!event.code) return event.detail ?? null;
  return event.kind?.startsWith('Mission')
    ? missionName(t, event.code, event.params, event.detail)
    : alarmSentence(t, event.code, event.params, event.detail);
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
