import { describe, expect, it } from 'vitest';

import type { components } from '../../api/generatedFleet';
import koFleet from '../../locales/ko/fleet.json';
import enFleet from '../../locales/en/fleet.json';
import zhFleet from '../../locales/zh/fleet.json';
import { notTakingOf, STREAM_BEHIND_AFTER_MS, streamBehindOf, type NotTaking } from './fleetRunState';

type BootPhase = components['schemas']['BootPhase'];

/** Every boot phase, typed so a phase the fleet adds fails the type check here until it is placed. */
const PHASES: Record<BootPhase, NotTaking | null> = {
  standby: 'standby',
  standby_incompatible: 'standbyIncompatible',
  standby_manual: 'standbyManual',
  awaiting_handover: 'awaitingHandover',
  reclaiming: null,
  serving: null,
  stopping: null,
};

describe('notTakingOf', () => {
  it('names why a fleet that answers takes no orders, per boot phase', () => {
    for (const [phase, line] of Object.entries(PHASES)) expect(notTakingOf(phase as BootPhase), phase).toBe(line);
    expect(notTakingOf(null)).toBeNull();
  });

  // A standby that cannot take over on its own needs a person; its line says so rather than reading
  // as a standby that waits its turn.
  it('words each line it names in every language, short and with no orders', () => {
    for (const [lng, fleet] of [
      ['ko', koFleet],
      ['en', enFleet],
      ['zh', zhFleet],
    ] as const) {
      const live = fleet.live as Record<string, string>;
      for (const line of new Set(Object.values(PHASES).filter((l) => l !== null))) {
        expect(live[line], `${lng} ${line}`).toBeTruthy();
        expect(live[`${line}NoOrders`], `${lng} ${line}NoOrders`).toBeTruthy();
      }
      expect(live.standbyIncompatible, lng).not.toBe(live.standby);
      expect(live.standbyManual, lng).not.toBe(live.standby);
    }
  });
});

describe('streamBehindOf', () => {
  const status = (unsent: number | null | undefined, ageMs: number | null | undefined) => ({
    unsent_order_events: unsent,
    oldest_unsent_order_event_age_ms: ageMs,
  });

  it('shows order events held back from the stream past the bound, with their count and wait', () => {
    expect(streamBehindOf(status(3, STREAM_BEHIND_AFTER_MS))).toEqual({ unsent: 3, oldestS: 30 });
    expect(streamBehindOf(status(1, 95_400))).toEqual({ unsent: 1, oldestS: 95 });
  });

  it('shows nothing for events on their way, none waiting, or nothing measured', () => {
    expect(streamBehindOf(status(5, STREAM_BEHIND_AFTER_MS - 1))).toBeNull();
    expect(streamBehindOf(status(0, null))).toBeNull();
    // Not measured is not zero, and not a backlog either: a standby or a fleet without a stream has
    // nothing to send, and a ledger that does not answer stands as its own band.
    expect(streamBehindOf(status(null, null))).toBeNull();
    expect(streamBehindOf(status(undefined, undefined))).toBeNull();
    expect(streamBehindOf(status(null, 60_000))).toBeNull();
    expect(streamBehindOf(null)).toBeNull();
  });

  it('words the band in every language with the count and the wait', () => {
    for (const fleet of [koFleet, enFleet, zhFleet]) {
      const words = (fleet.live as Record<string, string>).streamBehind;
      expect(words).toContain('{{count}}');
      expect(words).toContain('{{s}}');
    }
  });
});
