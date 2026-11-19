import { describe, expect, it } from 'vitest';
import {
  chargerUtilizationOf,
  computeFleetKpi,
  contendedZonesOf,
  lowestBatteryOf,
  missionProgressOf,
  recentAlarms,
  stalledOf,
  utilizationOf,
  ALARM_HOLD_MS,
  STALL_EPSILON,
} from './fleetKpi';
import type { ChargerLive, FleetEvent, MissionLive, Robot, ZoneLive } from './fleetTypes';

function robot(overrides: Partial<Robot> & Pick<Robot, 'robotId'>): Robot {
  return {
    serialNumber: null,
    livePose: null,
    seedPose: null,
    lastFrameMs: 1000,
    status: 'Ready',
    battery: 0.8,
    velocity: 0,
    mode: 'Idle',
    currentTask: null,
    route: [],
    trail: [],
    ...overrides,
  };
}

function mission(total: number, completed: number): MissionLive {
  return { mission_id: `m-${total}-${completed}`, state: 'Running', total_tasks: total, completed_tasks: completed };
}

function zone(occupants: string[], reserved: string[]): ZoneLive {
  return { zone_id: `z-${occupants.length}-${reserved.length}`, occupants, reserved };
}

function charger(status: string): ChargerLive {
  return { charger_id: `c-${status}`, status } as ChargerLive;
}

describe('utilizationOf', () => {
  it('reports the working ratio with numerator and denominator', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'b', status: 'Working' }),
      robot({ robotId: 'c', status: 'Ready' }),
      robot({ robotId: 'd', status: 'Charging' }),
    ]);
    expect(result).toEqual({ ratio: 0.5, count: 2, total: 4 });
  });

  // Seed-only entries are client-side, not fleet; counting them would lower utilization without
  // any robot being registered.
  it('leaves seed-only robots the server does not know out of the denominator', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'seed-only', lastFrameMs: null, status: null }),
    ]);
    expect(result).toEqual({ ratio: 1, count: 1, total: 1 });
  });

  it('returns null for an empty fleet (no division by zero)', () => {
    expect(utilizationOf([])).toBeNull();
    expect(utilizationOf([robot({ robotId: 'seed', lastFrameMs: null })])).toBeNull();
  });

  // Keeping robots taken out for repair in the denominator would show a site running all eight of
  // its ten robots, with two disabled, as 80% (ADR-068).
  it('leaves robots disabled by the site out of the denominator', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'b', status: 'Working' }),
      robot({ robotId: 'in-repair', status: 'Ready', enabled: false }),
    ]);
    expect(result).toEqual({ ratio: 1, count: 2, total: 2 });
  });

  // A disabled robot keeps carrying its load (the override only blocks new work), so `Working` and
  // disabled can hold together; such a robot leaves the numerator too.
  it('leaves a working but disabled robot out of both numerator and denominator', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'b', status: 'Ready' }),
      robot({ robotId: 'switched-off-mid-task', status: 'Working', enabled: false }),
    ]);
    expect(result).toEqual({ ratio: 0.5, count: 1, total: 2 });
  });

  // Rewind replays segments older than this field. Nothing could be disabled back then, so reading
  // `undefined` as `false` would wipe out past utilization.
  it('reads rewind segments without the field as enabled', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'b', status: 'Ready' }),
    ]);
    expect(result).toEqual({ ratio: 0.5, count: 1, total: 2 });
  });
});

describe('lowestBatteryOf', () => {
  it('reports the lowest-battery robot with its serial as label', () => {
    const result = lowestBatteryOf([
      robot({ robotId: 'a', serialNumber: 'AMR-001', battery: 0.62 }),
      robot({ robotId: 'b', serialNumber: 'AMR-002', battery: 0.17 }),
      robot({ robotId: 'c', serialNumber: 'AMR-003', battery: 0.9 }),
    ]);
    expect(result).toEqual({ value: 0.17, robotId: 'b', label: 'AMR-002' });
  });

  it('labels with the first 8 characters of the runtime id when there is no serial', () => {
    const result = lowestBatteryOf([robot({ robotId: '0123456789abcdef', battery: 0.4 })]);
    expect(result?.label).toBe('01234567');
  });

  it('returns null when no robot reports a battery', () => {
    expect(lowestBatteryOf([robot({ robotId: 'a', battery: null })])).toBeNull();
    expect(lowestBatteryOf([])).toBeNull();
  });

  it('treats 0% as a value, not as missing', () => {
    expect(lowestBatteryOf([robot({ robotId: 'a', battery: 0 })])?.value).toBe(0);
  });
});

describe('missionProgressOf', () => {
  it('sums tasks across all missions (counts tasks, not missions)', () => {
    expect(missionProgressOf([mission(4, 1), mission(6, 4)])).toEqual({
      ratio: 0.5,
      count: 5,
      total: 10,
    });
  });

  it('returns null without missions in progress', () => {
    expect(missionProgressOf([])).toBeNull();
    expect(missionProgressOf([mission(0, 0)])).toBeNull();
  });
});

describe('stalledOf', () => {
  it('counts only robots working while standing still', () => {
    expect(
      stalledOf([
        robot({ robotId: 'a', status: 'Working', velocity: 0 }),
        robot({ robotId: 'b', status: 'Working', velocity: 0.8 }),
        robot({ robotId: 'c', status: 'Ready', velocity: 0 }),
      ]),
    ).toBe(1);
  });

  // Unknown is not zero: counting robots without a velocity as stalled would let one old frame make
  // the whole fleet look stopped.
  it('does not count robots that report no velocity', () => {
    expect(stalledOf([robot({ robotId: 'a', status: 'Working', velocity: null })])).toBe(0);
  });

  it('below the threshold is standing, at or above it is moving', () => {
    expect(stalledOf([robot({ robotId: 'a', status: 'Working', velocity: STALL_EPSILON / 2 })])).toBe(1);
    expect(stalledOf([robot({ robotId: 'a', status: 'Working', velocity: STALL_EPSILON })])).toBe(0);
  });

  it('treats reversing as moving (magnitude, not sign)', () => {
    expect(stalledOf([robot({ robotId: 'a', status: 'Working', velocity: -0.5 })])).toBe(0);
  });
});

describe('contendedZonesOf', () => {
  it('counts only occupied or reserved zones', () => {
    expect(contendedZonesOf([zone(['r1'], []), zone([], ['r2']), zone([], [])])).toBe(2);
  });

  it('returns 0 without active zones', () => {
    expect(contendedZonesOf([])).toBe(0);
  });
});

describe('chargerUtilizationOf', () => {
  it('reports the charging ratio', () => {
    expect(chargerUtilizationOf([charger('Charging'), charger('Available'), charger('Fault')])).toEqual({
      ratio: 1 / 3,
      count: 1,
      total: 3,
    });
  });

  it('returns null for a site without chargers', () => {
    expect(chargerUtilizationOf([])).toBeNull();
  });
});

function alarm(simTimeMs: number, severity: string | null, robotId: string | null = 'r1'): FleetEvent {
  return {
    sim_time_ms: simTimeMs,
    kind: 'AlarmRaised',
    category: 'Alarm',
    robot_id: robotId,
    mission_id: null,
    order_id: null,
    severity,
    detail: 'motor_overheat: Motor 2 over 90 C',
    code: 'motor_overheat',
  };
}

function robotEvent(simTimeMs: number): FleetEvent {
  return { ...alarm(simTimeMs, null), kind: 'TaskStarted', category: 'Robot' };
}

describe('recentAlarms', () => {
  const now = 100_000;

  it('returns only Alarm lane events inside the window, newest first', () => {
    const result = recentAlarms([alarm(now - 5_000, 'Critical'), alarm(now - 1_000, 'Warning'), robotEvent(now)], now);
    expect(result.map((a) => a.severity)).toEqual(['warning', 'critical']);
  });

  // The strip folds by time so an alarm cannot occupy the screen forever.
  it('drops alarms outside the hold window from the strip', () => {
    expect(recentAlarms([alarm(now - ALARM_HOLD_MS - 1, 'Critical')], now)).toEqual([]);
    expect(recentAlarms([alarm(now - ALARM_HOLD_MS + 1, 'Critical')], now)).toHaveLength(1);
  });

  // During rewind nowMs is the playhead; leaking later alarms would make the strip show the future.
  it('does not leak alarms after the playhead', () => {
    expect(recentAlarms([alarm(now + 1, 'Critical')], now)).toEqual([]);
  });

  it('shows at most the limit', () => {
    const many = [1, 2, 3, 4, 5].map((i) => alarm(now - i * 100, 'Critical', `r${i}`));
    expect(recentAlarms(many, now)).toHaveLength(3);
  });

  it('gives the same alarm the same key (identity across the rotation)', () => {
    const [a] = recentAlarms([alarm(now - 10, 'Critical', 'r7')], now);
    expect(a.key).toBe('AlarmRaised-motor_overheat-99990-r7');
  });

  // Two alarms of one robot in the same tick are two rows, not one key twice.
  it('keeps two alarms of one robot in one tick apart', () => {
    const other: FleetEvent = { ...alarm(now - 10, 'Warning', 'r7'), code: 'robot_comms_lost' };
    const keys = recentAlarms([alarm(now - 10, 'Critical', 'r7'), other], now).map((a) => a.key);
    expect(new Set(keys).size).toBe(2);
  });

  it('keeps the same alarm reaching the list twice apart', () => {
    const twice = alarm(now - 10, 'Critical', 'r7');
    const keys = recentAlarms([twice, { ...twice }], now).map((a) => a.key);
    expect(keys).toEqual(['AlarmRaised-motor_overheat-99990-r7', 'AlarmRaised-motor_overheat-99990-r7#1']);
  });

  it('shows nothing when the time is unknown (before any frame)', () => {
    expect(recentAlarms([alarm(now, 'Critical')], null)).toEqual([]);
  });

  // A clear closes an alarm; it is not a new one, so it must not put the strip into alarm mode.
  it('does not show AlarmCleared on the strip', () => {
    const cleared: FleetEvent = { ...alarm(now - 10, null), kind: 'AlarmCleared', detail: 'E-STOP' };
    expect(recentAlarms([cleared], now)).toEqual([]);
    expect(recentAlarms([alarm(now - 20, 'Critical'), cleared], now).map((a) => a.kind)).toEqual(['AlarmRaised']);
  });
});

describe('computeFleetKpi', () => {
  it('computes every KPI at once', () => {
    const kpi = computeFleetKpi(
      [
        robot({ robotId: 'a', serialNumber: 'AMR-001', status: 'Working', velocity: 0, battery: 0.3 }),
        robot({ robotId: 'b', serialNumber: 'AMR-002', status: 'Ready', velocity: 0, battery: 0.9 }),
      ],
      [mission(4, 2)],
      [zone(['a'], [])],
      [charger('Charging')],
    );
    expect(kpi).toEqual({
      utilization: { ratio: 0.5, count: 1, total: 2 },
      lowestBattery: { value: 0.3, robotId: 'a', label: 'AMR-001' },
      missionProgress: { ratio: 0.5, count: 2, total: 4 },
      stalled: 1,
      contendedZones: 1,
      chargerUtilization: { ratio: 1, count: 1, total: 1 },
      offDuty: 0,
    });
  });

  // The excluded count explains the denominator (ADR-068); "2/8 working" alone on a ten-robot site
  // would not say where the other two went.
  it('reports the number of disabled robots alongside', () => {
    const kpi = computeFleetKpi(
      [
        robot({ robotId: 'a', status: 'Working' }),
        robot({ robotId: 'off', status: 'Ready', enabled: false }),
      ],
      [],
      [],
      [],
    );
    expect(kpi.utilization).toEqual({ ratio: 1, count: 1, total: 1 });
    expect(kpi.offDuty).toBe(1);
  });

  it('survives an empty frame: ratios are null, counts are 0', () => {
    expect(computeFleetKpi([], [], [], [])).toEqual({
      utilization: null,
      lowestBattery: null,
      missionProgress: null,
      stalled: 0,
      contendedZones: 0,
      chargerUtilization: null,
      offDuty: 0,
    });
  });
});
