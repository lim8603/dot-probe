import { describe, expect, it } from 'vitest';
import alarmsSource from '../../../servers/fleet/src/fleet_core/alarms.rs?raw';
import coreSource from '../../../servers/fleet/src/fleet_core.rs?raw';
import givenAgainSource from '../../../servers/fleet/src/fleet_core/given_again.rs?raw';
import scansSource from '../../../servers/fleet/src/fleet_core/scans.rs?raw';
import ledgerSource from '../../../servers/fleet/src/ledger.rs?raw';
import ledgerRestoreSource from '../../../servers/fleet/src/ledger_restore.rs?raw';
import otherRunSource from '../../../servers/fleet/src/other_run.rs?raw';
import replicationSource from '../../../servers/fleet/src/replication.rs?raw';
import runtimeSource from '../../../servers/fleet/src/runtime.rs?raw';
import signalSource from '../../../servers/fleet/src/signal_map/keeper.rs?raw';

import koFleet from './ko/fleet.json';
import enFleet from './en/fleet.json';
import zhFleet from './zh/fleet.json';
import { withoutComments } from './rustSource';

/**
 * The code each arm of a `match` body returns: a one-line arm (`=> "…"`), or a block arm whose last
 * expression is the code (`=> { …; "…" }`). An arm whose code cannot be read throws, so a code in a
 * form not read here fails the test rather than leaving that code unchecked.
 */
function armCodes(body: string): string[] {
  const codes: string[] = [];
  for (let at = body.indexOf('=>'); at >= 0; at = body.indexOf('=>', at + 2)) {
    const after = body.slice(at + 2).trimStart();
    const line = /^"([a-z0-9_]+)"/.exec(after);
    let block: RegExpExecArray | null = null;
    if (!line && after.startsWith('{')) {
      let depth = 0;
      let k = 0;
      for (; k < after.length; k += 1) {
        if (after[k] === '"') {
          k += 1;
          while (k < after.length && after[k] !== '"') k += after[k] === '\\' ? 2 : 1;
        } else if (after[k] === '{') depth += 1;
        else if (after[k] === '}' && --depth === 0) break;
      }
      block = /"([a-z0-9_]+)"\s*$/.exec(after.slice(1, k));
    }
    const code = (line ?? block)?.[1];
    if (!code) throw new Error(`HistorySink::code has an arm whose code cannot be read: ${after.slice(0, 40)}`);
    codes.push(code);
  }
  return codes;
}

/**
 * The fleet alarm codes declared in these sources have a sentence in every language.
 *
 * The sources are read as text, without their comments: the `*_CODE` constants of every source, the
 * sinks' one included and however rustfmt wraps them, and the codes of the history sinks named in
 * `HistorySink::code`. A code added in either form fails here until it is worded, rather than
 * reaching the operator as its bare name. A code spelled anywhere else is not seen. `code` is looked
 * for only inside `impl HistorySink`, up to its closing brace; a sink source where it cannot be
 * found, or an arm whose code cannot be read, throws rather than reading fewer codes, another impl's
 * or the rest of the file. `managed.rs` is left out on purpose: its one code names why a managed
 * operation was refused, not an alarm.
 */
function alarmCodes(sinkSource: string, ...sourceTexts: string[]): string[] {
  const sinks = withoutComments(sinkSource);
  const sources = sourceTexts.map(withoutComments);
  const constants = [sinks, ...sources].flatMap((s) =>
    [...s.matchAll(/const\s+[A-Z0-9_]+_CODE\s*:\s*&str\s*=\s*"([a-z0-9_]+)"/g)].map((m) => m[1]),
  );
  const impl = sinks.indexOf('impl HistorySink {');
  const implEnd = impl < 0 ? -1 : sinks.indexOf('\n}\n', impl);
  const start = implEnd < 0 ? -1 : sinks.indexOf('pub fn code(self)', impl);
  const end = start < 0 || start > implEnd ? -1 : sinks.indexOf('\n    }\n', start);
  if (end < 0 || end > implEnd) throw new Error('HistorySink::code not found in the sink source');
  const sinkCodes = armCodes(sinks.slice(start, end));
  if (sinkCodes.length === 0) throw new Error('HistorySink::code names no codes');
  return [...new Set([...constants, ...sinkCodes])];
}

describe('fleet alarm wording', () => {
  const codes = alarmCodes(
    alarmsSource,
    coreSource,
    givenAgainSource,
    ledgerSource,
    ledgerRestoreSource,
    otherRunSource,
    replicationSource,
    runtimeSource,
    scansSource,
    signalSource,
  );

  it('reads the codes', () => {
    expect(codes.length).toBeGreaterThan(50);
    expect(codes).toContain('fleet_ledger_stalled');
    expect(codes).toContain('fleet_recording_stalled');
    expect(codes).toContain('order_given_again');
    expect(codes).toContain('signal_dead_zone_found');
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

  it('reads a block arm whose code follows a comment or a statement', () => {
    const sinks = sink(
      '            Self::A => "fleet_a",\n' +
        '            Self::B => {\n                // why it is a block\n                "fleet_b"\n            }\n' +
        '            Self::C => {\n                let _ = 1;\n                "fleet_c"\n            }\n',
    );
    expect(alarmCodes(sinks).sort()).toEqual(['fleet_a', 'fleet_b', 'fleet_c']);
  });

  it('reads no code from a comment, in the sink or in a source', () => {
    const sinks = sink(
      '            Self::A => "fleet_a",\n            // Self::Old => "fleet_old",\n' +
        '            /* Self::Older => "fleet_older", */\n',
    );
    const commented = '// const OLD_CODE: &str = "fleet_old_const";\n/* const OLDER_CODE: &str = "fleet_older_const"; */\n';
    expect(alarmCodes(sinks, commented)).toEqual(['fleet_a']);
  });

  it('reads past a raw string holding quotes and slashes', () => {
    const raw = 'const Q: &str = r#"a "//" b /* c"#;\npub const AFTER_CODE: &str = "fleet_after";\n';
    expect(alarmCodes(sink('            Self::A => "fleet_a",\n'), raw).sort()).toEqual(['fleet_a', 'fleet_after']);
  });

  it('fails on an arm whose code cannot be read rather than leaving it out', () => {
    expect(() => alarmCodes(sink('            Self::A => "fleet_a",\n            Self::B => other(),\n'))).toThrow();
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
  // Stale counts are those the fleet could not take this tick: a count that failed, or a ledger gone
  // with earlier counts carried over. The variant names neither cause, only that the rows cannot be
  // counted now and the figures may be incomplete or out of date, beside every count.
  it('words the counters alarm the fleet cannot count now as such, with every count', () => {
    const counts = { robots: '7', most: '4321', at_cap: '3' };
    const stale = { ko: '셀 수 없어', en: 'cannot count the rows', zh: '无法统计' } as const;
    const failed = { ko: /실패/, en: /fail/i, zh: /失败/ } as const;
    for (const [lng, fleet] of [
      ['ko', koFleet],
      ['en', enFleet],
      ['zh', zhFleet],
    ] as const) {
      const text = (fleet.alarm.message as Record<string, string>).fleet_counters_untaken_stale;
      expect(text, lng).toContain(stale[lng]);
      expect(text, lng).not.toMatch(failed[lng]);
      for (const key of Object.keys(counts)) expect(text, lng).toContain(`{{${key}}}`);
    }
  });
});
