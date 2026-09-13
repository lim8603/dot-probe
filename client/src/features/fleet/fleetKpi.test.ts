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
  it('작업 중 비율을 분자·분모와 함께 낸다', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'b', status: 'Working' }),
      robot({ robotId: 'c', status: 'Ready' }),
      robot({ robotId: 'd', status: 'Charging' }),
    ]);
    expect(result).toEqual({ ratio: 0.5, count: 2, total: 4 });
  });

  // 시드만 찍어 둔 항목은 클라 소유라 플릿 규모가 아니다 — 분모에 들어가면
  // 로봇을 등록하지도 않고 가동률이 떨어진다.
  it('서버가 모르는 시드 전용 로봇은 분모에서 뺀다', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'seed-only', lastFrameMs: null, status: null }),
    ]);
    expect(result).toEqual({ ratio: 1, count: 1, total: 1 });
  });

  it('플릿이 비면 null (0 으로 나누지 않는다)', () => {
    expect(utilizationOf([])).toBeNull();
    expect(utilizationOf([robot({ robotId: 'seed', lastFrameMs: null })])).toBeNull();
  });

  // 수리로 내린 로봇을 분모에 남기면, 열 대 중 둘을 내리고 나머지 여덟 대가 전부
  // 도는 현장이 80% 로 읽힌다 — 그건 가동률이 아니라 보유 대수 대비다 (ADR-068).
  it('현장이 사용 안 함으로 둔 로봇은 분모에서 뺀다', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'b', status: 'Working' }),
      robot({ robotId: 'in-repair', status: 'Ready', enabled: false }),
    ]);
    expect(result).toEqual({ ratio: 1, count: 2, total: 2 });
  });

  // 끈 로봇이 들고 있던 것은 계속 나른다 — 오버라이드는 새 작업을 막을 뿐이라
  // `Working` 이면서 사용 안 함인 상태가 성립한다. 그 로봇은 분자에서도 빠진다.
  it('작업 중인데 사용 안 함이면 분자·분모 모두에서 빠진다', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'b', status: 'Ready' }),
      robot({ robotId: 'switched-off-mid-task', status: 'Working', enabled: false }),
    ]);
    expect(result).toEqual({ ratio: 0.5, count: 1, total: 2 });
  });

  // 되감기가 이 필드 이전 세그먼트를 재생한다. 기능이 없던 때에는 아무것도 끌 수
  // 없었으므로 `undefined` 를 `false` 로 눕히면 과거 가동률이 통째로 사라진다.
  it('필드가 없는 되감기 세그먼트는 사용 중으로 읽는다', () => {
    const result = utilizationOf([
      robot({ robotId: 'a', status: 'Working' }),
      robot({ robotId: 'b', status: 'Ready' }),
    ]);
    expect(result).toEqual({ ratio: 0.5, count: 1, total: 2 });
  });
});

describe('lowestBatteryOf', () => {
  it('최저 배터리 로봇을 serial 라벨과 함께 낸다', () => {
    const result = lowestBatteryOf([
      robot({ robotId: 'a', serialNumber: 'AMR-001', battery: 0.62 }),
      robot({ robotId: 'b', serialNumber: 'AMR-002', battery: 0.17 }),
      robot({ robotId: 'c', serialNumber: 'AMR-003', battery: 0.9 }),
    ]);
    expect(result).toEqual({ value: 0.17, robotId: 'b', label: 'AMR-002' });
  });

  it('serial 이 없으면 runtime id 앞 8자를 라벨로 쓴다', () => {
    const result = lowestBatteryOf([robot({ robotId: '0123456789abcdef', battery: 0.4 })]);
    expect(result?.label).toBe('01234567');
  });

  it('배터리를 보고한 로봇이 없으면 null', () => {
    expect(lowestBatteryOf([robot({ robotId: 'a', battery: null })])).toBeNull();
    expect(lowestBatteryOf([])).toBeNull();
  });

  it('0% 도 값이다 — 없음으로 접지 않는다', () => {
    expect(lowestBatteryOf([robot({ robotId: 'a', battery: 0 })])?.value).toBe(0);
  });
});

describe('missionProgressOf', () => {
  it('임무 전체의 태스크를 합산한다 (임무 개수가 아니라 태스크 단위)', () => {
    expect(missionProgressOf([mission(4, 1), mission(6, 4)])).toEqual({
      ratio: 0.5,
      count: 5,
      total: 10,
    });
  });

  it('진행 중 임무가 없으면 null', () => {
    expect(missionProgressOf([])).toBeNull();
    expect(missionProgressOf([mission(0, 0)])).toBeNull();
  });
});

describe('stalledOf', () => {
  it('작업 중인데 서 있는 로봇만 센다', () => {
    expect(
      stalledOf([
        robot({ robotId: 'a', status: 'Working', velocity: 0 }),
        robot({ robotId: 'b', status: 'Working', velocity: 0.8 }),
        robot({ robotId: 'c', status: 'Ready', velocity: 0 }),
      ]),
    ).toBe(1);
  });

  // 모르는 것과 0 은 다르다 — 속도를 안 싣고 오는 로봇을 스톨로 세면
  // 구 프레임 하나가 플릿 전체를 멈춘 것처럼 보이게 한다.
  it('속도를 보고하지 않는 로봇은 세지 않는다', () => {
    expect(stalledOf([robot({ robotId: 'a', status: 'Working', velocity: null })])).toBe(0);
  });

  it('임계 미만은 정지, 임계 이상은 주행', () => {
    expect(stalledOf([robot({ robotId: 'a', status: 'Working', velocity: STALL_EPSILON / 2 })])).toBe(1);
    expect(stalledOf([robot({ robotId: 'a', status: 'Working', velocity: STALL_EPSILON })])).toBe(0);
  });

  it('후진도 주행이다 (부호가 아니라 크기로 본다)', () => {
    expect(stalledOf([robot({ robotId: 'a', status: 'Working', velocity: -0.5 })])).toBe(0);
  });
});

describe('contendedZonesOf', () => {
  it('점유·예약 중인 존만 센다', () => {
    expect(contendedZonesOf([zone(['r1'], []), zone([], ['r2']), zone([], [])])).toBe(2);
  });

  it('활동 중인 존이 없으면 0', () => {
    expect(contendedZonesOf([])).toBe(0);
  });
});

describe('chargerUtilizationOf', () => {
  it('충전 중 비율을 낸다', () => {
    expect(chargerUtilizationOf([charger('Charging'), charger('Available'), charger('Fault')])).toEqual({
      ratio: 1 / 3,
      count: 1,
      total: 3,
    });
  });

  it('충전기가 없는 현장이면 null', () => {
    expect(chargerUtilizationOf([])).toBeNull();
  });
});

function alarm(simTimeMs: number, severity: string | null, robotId: string | null = 'r1'): FleetEvent {
  return {
    sim_time_ms: simTimeMs,
    kind: 'TaskFailed',
    category: 'Alarm',
    robot_id: robotId,
    mission_id: null,
    order_id: null,
    severity,
    detail: 'T-1: link lost',
  };
}

function robotEvent(simTimeMs: number): FleetEvent {
  return { ...alarm(simTimeMs, null), kind: 'TaskStarted', category: 'Robot' };
}

describe('recentAlarms', () => {
  const now = 100_000;

  it('창 안의 Alarm 레인 이벤트만 최신순으로 낸다', () => {
    const result = recentAlarms([alarm(now - 5_000, 'Critical'), alarm(now - 1_000, 'Warning'), robotEvent(now)], now);
    expect(result.map((a) => a.severity)).toEqual(['warning', 'critical']);
  });

  // 해제 경로가 없으므로(B20) 시간으로 접는다 — 아니면 화면을 영구 점유한다.
  it('보유 창을 벗어난 알람은 스트립에서 내려간다', () => {
    expect(recentAlarms([alarm(now - ALARM_HOLD_MS - 1, 'Critical')], now)).toEqual([]);
    expect(recentAlarms([alarm(now - ALARM_HOLD_MS + 1, 'Critical')], now)).toHaveLength(1);
  });

  // 되감기 중엔 nowMs 가 재생 시각이다 — 아직 안 일어난 알람이 새어 나오면
  // 스트립만 미래를 말하게 된다.
  it('재생 시점 이후의 알람은 새지 않는다', () => {
    expect(recentAlarms([alarm(now + 1, 'Critical')], now)).toEqual([]);
  });

  it('최대 건수까지만 세운다', () => {
    const many = [1, 2, 3, 4, 5].map((i) => alarm(now - i * 100, 'Critical', `r${i}`));
    expect(recentAlarms(many, now)).toHaveLength(3);
  });

  it('같은 알람은 같은 키를 갖는다 (순환 중 식별)', () => {
    const [a] = recentAlarms([alarm(now - 10, 'Critical', 'r7')], now);
    expect(a.key).toBe('TaskFailed-99990-r7');
  });

  it('시각을 모르면(프레임 이전) 아무것도 띄우지 않는다', () => {
    expect(recentAlarms([alarm(now, 'Critical')], null)).toEqual([]);
  });
});

describe('computeFleetKpi', () => {
  it('일곱 지표를 한 번에 낸다', () => {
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

  // 분모에서 뺀 수를 함께 낸다 (ADR-068) — 부제가 「2/8대 작업중」만 적으면 열 대
  // 현장에서 나머지 둘이 어디 갔는지 화면이 말하지 않는다.
  it('꺼 둔 로봇 수를 함께 낸다 — 분모를 설명하는 값', () => {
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

  it('빈 프레임에서도 터지지 않는다 — 지표는 null, 카운트는 0', () => {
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
