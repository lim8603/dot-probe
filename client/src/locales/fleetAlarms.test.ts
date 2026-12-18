import { describe, expect, it } from 'vitest';
import alarmsSource from '../../../servers/fleet/src/fleet_core/alarms.rs?raw';
import coreSource from '../../../servers/fleet/src/fleet_core.rs?raw';
import ledgerSource from '../../../servers/fleet/src/ledger.rs?raw';
import ledgerRestoreSource from '../../../servers/fleet/src/ledger_restore.rs?raw';
import replicationSource from '../../../servers/fleet/src/replication.rs?raw';
import runtimeSource from '../../../servers/fleet/src/runtime.rs?raw';

import koFleet from './ko/fleet.json';
import enFleet from './en/fleet.json';
import zhFleet from './zh/fleet.json';

/**
 * The fleet alarm codes declared in these sources have a sentence in every language.
 *
 * The sources are read as text: the `*_CODE` constants, and the codes of the history sinks named in
 * `HistorySink::code`. A code added in either form fails here until it is worded, rather than
 * reaching the operator as its bare name. A code spelled anywhere else is not seen. `managed.rs` is
 * left out on purpose: its one code names why a managed operation was refused, not an alarm.
 */
function alarmCodes(sinks: string, ...sources: string[]): string[] {
  const constants = sources.flatMap((s) =>
    [...s.matchAll(/const [A-Z0-9_]+_CODE: &str = "([a-z0-9_]+)"/g)].map((m) => m[1]),
  );
  const start = sinks.indexOf('pub fn code(self)');
  const body = start < 0 ? '' : sinks.slice(start, sinks.indexOf('\n    }\n', start));
  const sinkCodes = [...body.matchAll(/=> "([a-z0-9_]+)"/g)].map((m) => m[1]);
  return [...new Set([...constants, ...sinkCodes])];
}

describe('fleet alarm wording', () => {
  const codes = alarmCodes(alarmsSource, coreSource, ledgerSource, ledgerRestoreSource, replicationSource, runtimeSource);

  it('reads the codes', () => {
    expect(codes.length).toBeGreaterThan(50);
    expect(codes).toContain('fleet_ledger_stalled');
    expect(codes).toContain('fleet_recording_stalled');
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
