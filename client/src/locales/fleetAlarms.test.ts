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
 * The sources are read as text: the `*_CODE` constants of every source, the sinks' one included and
 * however rustfmt wraps them, and the codes of the history sinks named in `HistorySink::code`. A code
 * added in either form fails here until it is worded, rather than reaching the operator as its bare
 * name. A code spelled anywhere else is not seen. A sink code is read from a one-line arm
 * (`=> "…"`) or a block arm (`=> { "…" }`). `code` is looked for only inside `impl HistorySink`, up
 * to its closing brace; a sink source where it cannot be found throws rather than reading no codes,
 * another impl's or the rest of the file. `managed.rs` is left out on purpose: its one code names why
 * a managed operation was refused, not an alarm.
 */
function alarmCodes(sinks: string, ...sources: string[]): string[] {
  const constants = [sinks, ...sources].flatMap((s) =>
    [...s.matchAll(/const\s+[A-Z0-9_]+_CODE\s*:\s*&str\s*=\s*"([a-z0-9_]+)"/g)].map((m) => m[1]),
  );
  const impl = sinks.indexOf('impl HistorySink {');
  const implEnd = impl < 0 ? -1 : sinks.indexOf('\n}\n', impl);
  const start = implEnd < 0 ? -1 : sinks.indexOf('pub fn code(self)', impl);
  const end = start < 0 || start > implEnd ? -1 : sinks.indexOf('\n    }\n', start);
  if (end < 0 || end > implEnd) throw new Error('HistorySink::code not found in the sink source');
  const arms = sinks.slice(start, end).matchAll(/=>\s*(?:\{\s*)?"([a-z0-9_]+)"/g);
  const sinkCodes = [...arms].map((m) => m[1]);
  if (sinkCodes.length === 0) throw new Error('HistorySink::code names no codes');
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

  // The rows are taken by the Solution server, named as the handover alarms name it; the alarm
  // clears once every robot holds fewer rows than the threshold, so reaching it is not "below".
  it('names the Solution server and the clearing bound of the counters alarm', () => {
    const untaken = (fleet: { alarm: { message: Record<string, string> } }) => fleet.alarm.message.fleet_counters_untaken;
    expect(untaken(koFleet)).toContain('솔루션 서버');
    expect(untaken(enFleet)).toContain('Solution server');
    expect(untaken(enFleet)).toContain('below');
    expect(untaken(enFleet)).not.toMatch(/\bover the alarm/);
    expect(untaken(zhFleet)).toContain('Solution 服务器');
    expect(untaken(zhFleet)).not.toContain('方案');
  });
});

describe('fleet alarm code reading', () => {
  const sink = (arms: string) =>
    `impl HistorySink {\n    pub fn code(self) -> &'static str {\n        match self {\n${arms}        }\n    }\n}\n`;

  it('reads constants in the sink source and constants rustfmt wrapped', () => {
    const sinks = `${sink('            Self::A => "fleet_a",\n')}pub const SINK_FOO_CODE: &str = "fleet_sink_foo";\n`;
    const wrapped = 'pub const A_VERY_LONG_NAME_CODE: &str =\n    "fleet_wrapped";\n';
    expect(alarmCodes(sinks, wrapped).sort()).toEqual(['fleet_a', 'fleet_sink_foo', 'fleet_wrapped']);
  });

  it('reads a sink code returned from a block arm beside one-line arms', () => {
    const sinks = sink('            Self::A => "fleet_a",\n            Self::B => {\n                "fleet_b"\n            }\n');
    expect(alarmCodes(sinks).sort()).toEqual(['fleet_a', 'fleet_b']);
  });

  it('fails rather than reading on when the sink codes cannot be found', () => {
    expect(() => alarmCodes('pub fn code(self) -> &str { "fleet_a" }')).toThrow();
    expect(() => alarmCodes('struct Nothing;')).toThrow();
  });

  it('reads `code` only inside `impl HistorySink`, not from another impl after it', () => {
    const elsewhere =
      'impl HistorySink {\n    fn message(self) -> &\'static str {\n        "x"\n    }\n}\n\n' +
      'impl Other {\n    pub fn code(self) -> &\'static str {\n        match self {\n' +
      '            Self::A => "fleet_other",\n        }\n    }\n}\n';
    expect(() => alarmCodes(elsewhere)).toThrow();
  });
});

describe('fleet alarm variants', () => {
  // A count that failed keeps the last counts that succeeded, and the alarm is judged on them until
  // one succeeds again: the stale variant says so beside every count.
  it('words the counters alarm from a failed count as such, with every count', () => {
    const counts = { robots: '7', most: '4321', at_cap: '3' };
    const stale = { ko: '마지막으로 성공한 집계', en: 'last count that succeeded', zh: '最后一次成功的统计' } as const;
    for (const [lng, fleet] of [
      ['ko', koFleet],
      ['en', enFleet],
      ['zh', zhFleet],
    ] as const) {
      const text = (fleet.alarm.message as Record<string, string>).fleet_counters_untaken_stale;
      expect(text, lng).toContain(stale[lng]);
      for (const key of Object.keys(counts)) expect(text, lng).toContain(`{{${key}}}`);
    }
  });
});
