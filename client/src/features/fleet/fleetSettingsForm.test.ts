import { describe, expect, it } from 'vitest';
import fleetApi from '../../../../servers/fleet/openapi.json' with { type: 'json' };
import ko from '../../locales/ko/fleet.json' with { type: 'json' };
import en from '../../locales/en/fleet.json' with { type: 'json' };
import zh from '../../locales/zh/fleet.json' with { type: 'json' };
import type { FleetConfigPart } from './fleetTypes';
import {
  CONFIG_PARTS,
  SETTING_FIELDS,
  appliedOf,
  boundsOf,
  readSettings,
  stepped,
  textOf,
  withoutPart,
  type FieldKey,
  type HeldConfig,
} from './fleetSettingsForm';

const CONFIG: HeldConfig = {
  retention: {
    ops_history_retention_days: 30,
    rewind_retention_hours: 24,
    order_retention_days: 90,
    min_order_retention_days: 7,
    max_order_retention_days: 3650,
    default_order_retention_days: 90,
    boundary_kind: 'calendar-day',
    boundary_utc_offset_minutes: 540,
  },
  intake: {
    max_live_orders: null,
    applied_max_live_orders: 200,
    default_max_live_orders: 200,
    min_max_live_orders: 10,
    max_max_live_orders: 5000,
  },
  network: {
    off_graph_size_factor: 1.5,
    min_off_graph_size_factor: 0.5,
    max_off_graph_size_factor: 3,
    default_off_graph_size_factor: 1.5,
    off_graph_tolerance_m: 1,
    min_off_graph_tolerance_m: 0.3,
    max_off_graph_tolerance_m: 3,
    default_off_graph_tolerance_m: 1,
    world_swap_park_limit_m: 10,
    min_world_swap_park_limit_m: 1,
    max_world_swap_park_limit_m: 100,
    default_world_swap_park_limit_m: 10,
  },
  comms: {
    offline_after_secs: 10,
    min_offline_after_secs: 3,
    max_offline_after_secs: 300,
    default_offline_after_secs: 10,
    danger_after_mins: 5,
    min_danger_after_mins: 1,
    max_danger_after_mins: 60,
    default_danger_after_mins: 5,
    restart_claim_secs: 120,
    min_restart_claim_secs: 30,
    max_restart_claim_secs: 1800,
    default_restart_claim_secs: 120,
    new_place_wait_secs: 60,
    min_new_place_wait_secs: 30,
    max_new_place_wait_secs: 600,
    default_new_place_wait_secs: 60,
    weak_wifi_dbm: -75,
    min_weak_wifi_dbm: -90,
    max_weak_wifi_dbm: -50,
    default_weak_wifi_dbm: -75,
    weak_cellular_dbm: -110,
    min_weak_cellular_dbm: -130,
    max_weak_cellular_dbm: -80,
    default_weak_cellular_dbm: -110,
    weak_after_secs: 10,
    min_weak_after_secs: 3,
    max_weak_after_secs: 300,
    default_weak_after_secs: 10,
    link_drop_gap_secs: 3,
    min_link_drop_gap_secs: 2,
    max_link_drop_gap_secs: 300,
    default_link_drop_gap_secs: 3,
  },
  'sw-update': { timeout_mins: 20, min_timeout_mins: 5, max_timeout_mins: 240, default_timeout_mins: 20 },
  'drive-stall': {
    timeout_s: 30,
    min_timeout_s: 10,
    max_timeout_s: 600,
    default_timeout_s: 30,
    danger_after_s: 180,
    min_danger_after_s: 60,
    max_danger_after_s: 3600,
    default_danger_after_s: 180,
  },
  'layout-rollout': {
    take_limit_s: 120,
    min_take_limit_s: 30,
    max_take_limit_s: 900,
    default_take_limit_s: 120,
    fetches_at_once: 8,
    min_fetches_at_once: 1,
    max_fetches_at_once: 32,
    default_fetches_at_once: 8,
  },
  'clock-tolerance': {
    warn_ms: 1000,
    error_ms: 5000,
    min_ms: 100,
    max_ms: 3_600_000,
    default_warn_ms: 1000,
    default_error_ms: 5000,
  },
};

const field = (key: FieldKey) => SETTING_FIELDS.find((f) => f.key === key)!;

interface Body {
  requestBody: { content: Record<string, { schema: { $ref: string } }> };
}
const api = fleetApi as unknown as {
  paths: Record<string, { put?: Body }>;
  components: { schemas: Record<string, { properties: Record<string, unknown>; required?: string[] }> };
};

/** The published body of a part's `PUT`. */
function published(part: FleetConfigPart) {
  const ref = api.paths[`/config/${part}`].put!.requestBody.content['application/json'].schema.$ref;
  return api.components.schemas[ref.split('/').pop()!];
}

describe('fleet settings fields', () => {
  /** A setting the console cannot set is none, so one added to the fleet fails here until it is shown. */
  it('hold every value of every settings surface the fleet publishes', () => {
    const surfaces = Object.entries(api.paths)
      .filter(([path, item]) => path.startsWith('/config/') && item.put)
      .map(([path]) => path.slice('/config/'.length));
    expect(new Set(CONFIG_PARTS)).toEqual(new Set(surfaces));
    for (const part of CONFIG_PARTS) {
      const names = SETTING_FIELDS.filter((f) => f.part === part).map((f) => f.name);
      expect(new Set(names), part).toEqual(new Set(Object.keys(published(part).properties)));
    }
  });

  it('are left out of a save only where the contract lets them be', () => {
    for (const f of SETTING_FIELDS) {
      const required = published(f.part).required?.includes(f.name) ?? false;
      const alone = SETTING_FIELDS.filter((o) => o.part === f.part).length === 1;
      if (!alone) expect(Boolean(f.onlyChanged), f.key).toBe(!required);
    }
  });

  it('read a value, a range and a default from every reply', () => {
    for (const f of SETTING_FIELDS) {
      const { min, max, def } = boundsOf(CONFIG, f);
      expect(min <= def && def <= max, f.key).toBe(true);
      if (!f.emptyable) expect(appliedOf(CONFIG, f), f.key).not.toBeNull();
    }
  });

  it.each([
    ['ko', ko],
    ['en', en],
    ['zh', zh],
  ])('have their words in %s', (_lang, locale) => {
    const words = locale.fleetSettings as unknown as Record<string, Record<string, string>>;
    for (const f of SETTING_FIELDS) {
      for (const part of ['label', 'note', 'range']) {
        expect(typeof words[f.words ?? f.key]?.[part], `${f.key}.${part}`).toBe('string');
      }
      expect(typeof words.unit[f.unit], f.unit).toBe('string');
    }
  });
});

describe('readSettings', () => {
  it('sends nothing while nothing changed', () => {
    expect(readSettings(CONFIG, {})).toEqual({ changed: new Set(), problems: {}, updates: [], deletes: [] });
    // Typed back to the value in force.
    expect(readSettings(CONFIG, { offline: ' 10 ' }).updates).toEqual([]);
  });

  /** Every field on its own, so none is left without a way to the fleet. */
  it.each(SETTING_FIELDS.map((f) => f.key))('sends %s in its own part, the others as they are or left out', (key) => {
    const f = field(key);
    const next = stepped(CONFIG, {}, f, 1);
    const { updates, problems, changed } = readSettings(CONFIG, { [key]: next });
    expect(problems).toEqual({});
    expect([...changed]).toEqual([key]);
    expect(updates).toHaveLength(1);
    const body = updates[0].body as unknown as Record<string, unknown>;
    expect(updates[0].part).toBe(f.part);
    expect(body[f.name]).toBe(Number(next));
    const reply = CONFIG[f.part] as unknown as Record<string, unknown>;
    for (const [name, value] of Object.entries(body)) if (name !== f.name) expect(value, name).toBe(reply[name]);
    for (const name of published(f.part).required ?? []) expect(body, name).toHaveProperty(name);
  });

  it('sends an emptied order guard as null, and nothing for one that was empty already', () => {
    const set = { ...CONFIG, intake: { ...CONFIG.intake, max_live_orders: 300 } };
    expect(readSettings(set, { maxLiveOrders: '' }).updates).toEqual([
      { part: 'intake', body: { max_live_orders: null } },
    ]);
    expect(readSettings(CONFIG, { maxLiveOrders: '' }).changed.size).toBe(0);
    // Any other field emptied holds the save.
    expect(readSettings(CONFIG, { offline: '' }).problems).toEqual({ offline: 'range' });
  });

  it('takes fractions only where the fleet does, within its range', () => {
    expect(readSettings(CONFIG, { offGraphFactor: '1.25' }).problems).toEqual({});
    expect(readSettings(CONFIG, { offGraphFactor: '3.1' }).problems).toEqual({ offGraphFactor: 'range' });
    expect(readSettings(CONFIG, { offline: '12.5' }).problems).toEqual({ offline: 'range' });
    expect(readSettings(CONFIG, { worldSwapPark: 'far' }).problems).toEqual({ worldSwapPark: 'range' });
  });

  it("does not judge or send a value its host set outside the range while it is left alone", () => {
    const hostSet = { ...CONFIG, comms: { ...CONFIG.comms, restart_claim_secs: 10 } };
    const { problems, updates } = readSettings(hostSet, { offline: '30' });
    expect(problems).toEqual({});
    expect(updates).toEqual([{ part: 'comms', body: { offline_after_secs: 30 } }]);
  });

  it('holds a clock warning past the error', () => {
    expect(readSettings(CONFIG, { clockWarn: '6000' }).problems).toEqual({ clockError: 'order' });
    expect(readSettings(CONFIG, { clockWarn: '6000', clockError: '6000' }).problems).toEqual({});
  });

  /** The fleet refuses the pair whichever of the two was changed, so the changed one says so. */
  it('holds a link-drop gap past the offline threshold, at the field that was changed', () => {
    expect(readSettings(CONFIG, { linkDropGap: '11' }).problems).toEqual({ linkDropGap: 'order' });
    expect(readSettings(CONFIG, { linkDropGap: '10' }).problems).toEqual({});
    const long = { ...CONFIG, comms: { ...CONFIG.comms, link_drop_gap_secs: 8 } };
    expect(readSettings(long, { offline: '7' }).problems).toEqual({ offline: 'order' });
    expect(readSettings(long, { offline: '7', linkDropGap: '9' }).problems).toEqual({ linkDropGap: 'order' });
    // Both in one save, as the fleet judges them together.
    expect(readSettings(long, { offline: '7', linkDropGap: '7' }).updates).toEqual([
      { part: 'comms', body: { offline_after_secs: 7, link_drop_gap_secs: 7 } },
    ]);
    // One that is no number is told as that.
    expect(readSettings(long, { offline: '' }).problems).toEqual({ offline: 'range' });
  });

  it('holds a blocked robot raised to Danger no later than its alarm starts, at the field that was changed', () => {
    expect(readSettings(CONFIG, { driveStall: '180' }).problems).toEqual({ driveStall: 'order' });
    expect(readSettings(CONFIG, { driveStall: '179' }).updates).toEqual([
      { part: 'drive-stall', body: { timeout_s: 179 } },
    ]);
    const long = { ...CONFIG, 'drive-stall': { ...CONFIG['drive-stall'], timeout_s: 100 } };
    expect(readSettings(long, { driveDanger: '100' }).problems).toEqual({ driveDanger: 'order' });
    expect(readSettings(long, { driveDanger: '90', driveStall: '95' }).problems).toEqual({ driveDanger: 'order' });
    // Both in one save, as the fleet judges them together.
    expect(readSettings(long, { driveDanger: '90', driveStall: '80' }).updates).toEqual([
      { part: 'drive-stall', body: { timeout_s: 80, danger_after_s: 90 } },
    ]);
  });

  it('reads a value below zero, and holds one typed without its minus sign', () => {
    expect(readSettings(CONFIG, { weakWifi: '-80' }).updates).toEqual([
      { part: 'comms', body: { offline_after_secs: 10, weak_wifi_dbm: -80 } },
    ]);
    for (const weakWifi of ['80', '-', '-91', '-49', '-75.5']) {
      expect(readSettings(CONFIG, { weakWifi }).problems, weakWifi).toEqual({ weakWifi: 'range' });
    }
  });

  it('names the periods a save shortens, as their records are deleted', () => {
    const { deletes } = readSettings(CONFIG, { hist: '60', rec: '12', orderRetention: '30' });
    expect(deletes.map((d) => [d.field.key, d.from, d.to])).toEqual([
      ['rec', 24, 12],
      ['orderRetention', 90, 30],
    ]);
  });

  it('leaves retention out on a fleet that records nothing', () => {
    const off = { ...CONFIG, retention: null };
    expect(readSettings(off, { hist: '7', offline: '20' }).updates).toEqual([
      { part: 'comms', body: { offline_after_secs: 20 } },
    ]);
  });
});

describe('steppers and typed text', () => {
  it('step without a binary remainder, from the default where empty, and stay within the range', () => {
    expect(stepped(CONFIG, { offGraphFactor: '1.1' }, field('offGraphFactor'), 1)).toBe('1.2');
    expect(stepped(CONFIG, { offGraphFactor: '0.8' }, field('offGraphFactor'), -1)).toBe('0.7');
    expect(stepped(CONFIG, {}, field('maxLiveOrders'), 1)).toBe('210');
    expect(stepped(CONFIG, { danger: '60' }, field('danger'), 1)).toBe('60');
  });

  it('step a value below zero up towards zero, within its range, and from the default where it is no number', () => {
    expect(stepped(CONFIG, {}, field('weakWifi'), 1)).toBe('-74');
    expect(stepped(CONFIG, {}, field('weakWifi'), -1)).toBe('-76');
    expect(stepped(CONFIG, { weakWifi: '-90' }, field('weakWifi'), -1)).toBe('-90');
    expect(stepped(CONFIG, { weakWifi: '-75.5' }, field('weakWifi'), 1)).toBe('-75');
    expect(stepped(CONFIG, { weakWifi: '-' }, field('weakWifi'), 1)).toBe('-74');
  });

  it('drop only the saved part from what was typed', () => {
    const typed = { offline: '20', danger: '9', hist: '7' };
    expect(withoutPart(typed, 'comms')).toEqual({ hist: '7' });
    expect(textOf(CONFIG, typed, field('offline'))).toBe('20');
    expect(textOf(CONFIG, {}, field('maxLiveOrders'))).toBe('');
  });
});

describe('whole numbers', () => {
  it('a retention past what a whole number holds, or a fraction, holds the save', () => {
    for (const hist of ['1e21', '9007199254740993', '2.5', '0']) {
      expect(readSettings(CONFIG, { hist }).problems, hist).toEqual({ hist: 'range' });
    }
    expect(readSettings(CONFIG, { hist: '365' }).problems).toEqual({});
  });

  it('a stepper leaves a whole number on a field that takes only those', () => {
    expect(stepped(CONFIG, { hist: '2.5' }, field('hist'), 1)).toBe('3');
    expect(stepped(CONFIG, { hist: '2.5' }, field('hist'), -1)).toBe('2');
    expect(stepped(CONFIG, { hist: '1e21' }, field('hist'), 1)).toBe(String(Number.MAX_SAFE_INTEGER));
    expect(stepped(CONFIG, { offGraphFactor: '1.55' }, field('offGraphFactor'), 1)).toBe('1.65');
  });
});
