import type { useTranslation } from 'react-i18next';

type FleetT = ReturnType<typeof useTranslation<'fleet'>>['t'];
type Params = Record<string, string> | null | undefined;

/**
 * The alarm sentence in the viewer's language: the console's words for `code` filled with
 * `params`, else `fallback` (the server's sentence). A robot's own alarm has no words here and
 * reads as written.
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
    const worded = t(`alarm.message.${code}`, { ...params, context: params?.variant, defaultValue: '' });
    if (worded) return worded;
  }
  return fallback ?? null;
}

/** An event's detail line: the worded sentence for an alarm, else the event's own detail. */
export function eventDetail(
  t: FleetT,
  event: { code?: string | null; params?: Params; detail?: string | null },
): string | null {
  return event.code ? alarmSentence(t, event.code, event.params, event.detail) : (event.detail ?? null);
}
