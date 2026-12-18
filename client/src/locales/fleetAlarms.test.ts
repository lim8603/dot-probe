import { describe, expect, it } from 'vitest';
import coreSource from '../../../servers/fleet/src/fleet_core.rs?raw';
import ledgerSource from '../../../servers/fleet/src/ledger.rs?raw';
import ledgerRestoreSource from '../../../servers/fleet/src/ledger_restore.rs?raw';
import replicationSource from '../../../servers/fleet/src/replication.rs?raw';
import runtimeSource from '../../../servers/fleet/src/runtime.rs?raw';

import koFleet from './ko/fleet.json';
import enFleet from './en/fleet.json';
import zhFleet from './zh/fleet.json';

/**
 * Every alarm code the fleet declares has a sentence in every language.
 *
 * The fleet's alarm codes are `*_CODE` constants in these sources, read as text, so a code added
 * there fails here until it is worded rather than reaching the operator as its bare name.
 * `managed.rs` is left out on purpose: its one code names why a managed operation was refused, not
 * an alarm.
 */
function alarmCodes(...sources: string[]): string[] {
  const codes = sources.flatMap((s) => [...s.matchAll(/const [A-Z0-9_]+_CODE: &str = "([a-z0-9_]+)"/g)].map((m) => m[1]));
  return [...new Set(codes)];
}

describe('fleet alarm wording', () => {
  const codes = alarmCodes(coreSource, ledgerSource, ledgerRestoreSource, replicationSource, runtimeSource);

  it('reads the codes', () => {
    expect(codes.length).toBeGreaterThan(50);
    expect(codes).toContain('fleet_ledger_stalled');
  });

  for (const [lng, fleet] of [
    ['ko', koFleet],
    ['en', enFleet],
    ['zh', zhFleet],
  ] as const) {
    it(`words every fleet alarm code in ${lng}`, () => {
      const messages = fleet.alarm.message as Record<string, string>;
      expect(codes.filter((code) => !messages[code])).toEqual([]);
    });
  }
});
