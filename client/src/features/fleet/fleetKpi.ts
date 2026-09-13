/**
 * 관제 KPI 파생 (B19 + B11 KPI 스트립) — 프레임이 이미 싣고 오는 값에서만
 * 계산한다. 서버 집계나 창 누적이 필요한 시간축 지표(교대 처리량·평균 임무
 * 소요시간)는 이 층에 없다.
 *
 * 입력이 `Robot[]` 인 이유: 되감기 중 화면은 재생 프레임에서 만든 로봇 배열을
 * 읽는다(#119 표시 원천 전환). 같은 배열을 받으면 KPI 도 원천을 자동으로 따라가
 * 과거 시점의 지표가 된다.
 *
 * 여기 있는 지표는 **다른 표면이 말하지 않는 것**뿐이다 — 로봇 상태별 절대수는
 * 운영 현황 패널이, 총 로봇 수·연결은 하단 상태바가 이미 말한다(#121).
 */
import { robotLabel, severityOf, type Severity } from './fleetSlice';
import type { ChargerLive, FleetEvent, MissionLive, Robot, ZoneLive } from './fleetTypes';

/**
 * 정지 판정 임계 (m/s). 보고 속도는 실로봇에서 정확히 0 으로 오지 않는다 —
 * 엄격히 `=== 0` 을 보면 서 있는 로봇을 놓친다.
 */
export const STALL_EPSILON = 0.02;

/** 분자·분모를 함께 낸다 — 비율만 주면 "5/8" 형태를 시안이 고를 수 없다. */
export interface Ratio {
  ratio: number;
  count: number;
  total: number;
}

export interface FleetKpi {
  /** 가동률 — 작업 중 / 플릿 규모. 플릿이 비면 null. */
  utilization: Ratio | null;
  /** 플릿 최저 배터리 + 그 로봇. 배터리를 보고한 로봇이 없으면 null. */
  lowestBattery: { value: number; robotId: string; label: string } | null;
  /** 임무 태스크 진척 — 완료 / 전체. 진행 중 임무가 없으면 null. */
  missionProgress: Ratio | null;
  /** 작업 중인데 서 있는 로봇 수 (스톨 후보). */
  stalled: number;
  /** 점유·예약 중인 존 수. */
  contendedZones: number;
  /** 충전기 점유 — 충전 중 / 전체. 충전기가 없으면 null. */
  chargerUtilization: Ratio | null;
  /**
   * 현장이 사용 안 함으로 둔 로봇 수 (ADR-068) — 가동률 **분모에서 빠진** 수다.
   *
   * 이 수를 함께 내는 이유: 분모만 줄이면 열 대 현장에서 부제가 「2/8대 작업중」이라
   * 적히고 나머지 둘이 어디 갔는지 화면이 말하지 않는다. 평소에는 0이므로 부제가
   * 길어지지 않는다.
   */
  offDuty: number;
}

const ratio = (count: number, total: number): Ratio | null =>
  total > 0 ? { ratio: count / total, count, total } : null;

/**
 * 플릿 규모 = **서버가 아는 로봇**만(`lastFrameMs != null`). 수동 시드만 찍어
 * 둔 항목은 클라 소유라 분모에 넣으면 가동률이 조용히 낮아진다.
 */
function fleetRobots(robots: Robot[]): Robot[] {
  return robots.filter((r) => r.lastFrameMs != null);
}

/**
 * 가동률이 세는 플릿 = 서버가 아는 로봇 중 **현장이 사용 중으로 둔 것**만
 * (ADR-068). 수리로 내린 로봇을 분모에 남기면 열 대 중 둘을 내리고 여덟 대가 전부
 * 도는 현장이 80% 로 읽힌다 — 그건 가동률이 아니라 보유 대수 대비다.
 *
 * `undefined` 는 이 필드가 생기기 전 되감기 세그먼트이므로 사용 중으로 읽는다.
 *
 * 최저 배터리(아래)는 이 필터를 쓰지 않는다: 끈 로봇의 배터리도 사실이고, 그것을
 * 감추는 것은 이 결정이 요구한 바가 아니다.
 */
function inServiceRobots(robots: Robot[]): Robot[] {
  return fleetRobots(robots).filter((r) => r.enabled !== false);
}

/** 사용 안 함으로 둔 로봇 수 — 부제가 분모를 설명하는 데 쓴다. */
export function offDutyOf(robots: Robot[]): number {
  return fleetRobots(robots).filter((r) => r.enabled === false).length;
}

export function utilizationOf(robots: Robot[]): Ratio | null {
  const fleet = inServiceRobots(robots);
  return ratio(fleet.filter((r) => r.status === 'Working').length, fleet.length);
}

export function lowestBatteryOf(robots: Robot[]): FleetKpi['lowestBattery'] {
  let worst: FleetKpi['lowestBattery'] = null;
  for (const robot of fleetRobots(robots)) {
    const value = robot.battery;
    if (value == null) continue;
    if (worst === null || value < worst.value) {
      worst = { value, robotId: robot.robotId, label: robotLabel(robot) };
    }
  }
  return worst;
}

export function missionProgressOf(missions: MissionLive[]): Ratio | null {
  let completed = 0;
  let total = 0;
  for (const mission of missions) {
    completed += mission.completed_tasks;
    total += mission.total_tasks;
  }
  return ratio(completed, total);
}

/**
 * 작업 중인데 서 있는 로봇 — #118 이 관측한 SIM-02 스톨을 화면이 처음으로
 * 세는 자리다(B15 트리거 신호).
 *
 * 속도를 보고하지 않는 로봇은 세지 않는다: 모르는 것과 0 은 다르다. 리프트·도킹
 * 처럼 제자리 작업도 여기 걸리므로, 이 숫자는 스톨 **후보**이지 판정이 아니다.
 */
export function stalledOf(robots: Robot[]): number {
  return fleetRobots(robots).filter(
    (r) => r.status === 'Working' && r.velocity != null && Math.abs(r.velocity) < STALL_EPSILON,
  ).length;
}

/** 프레임엔 활동 중인 존만 실려 오지만(wire), 빈 항목이 와도 세지 않는다. */
export function contendedZonesOf(zones: ZoneLive[]): number {
  return zones.filter((z) => z.occupants.length > 0 || z.reserved.length > 0).length;
}

export function chargerUtilizationOf(chargers: ChargerLive[]): Ratio | null {
  return ratio(chargers.filter((c) => c.status === 'Charging').length, chargers.length);
}

// --- 알람 점유 (스트립 B19) -------------------------------------------------

/**
 * 알람이 스트립을 차지하는 시간 (sim ms). 이 창을 벗어나면 KPI 로 돌아온다.
 *
 * 시간으로 접는 이유: 알람에 **해제 경로가 없다**(이월 B20 — `AlarmCleared`
 * 발행자 부재). 확인 여부로 접으면 아무도 안 누른 알람이 화면을 영구 점유한다.
 */
export const ALARM_HOLD_MS = 60_000;

/** 순환에 세울 최대 건수 — 더 많으면 한 바퀴가 너무 길어 아무것도 안 읽힌다. */
export const ALARM_STRIP_LIMIT = 3;

export interface StripAlarm {
  /** 순환 중 같은 알람을 알아보는 키. */
  key: string;
  severity: Severity;
  simTimeMs: number;
  robotId: string | null;
  /** 이벤트 종류 — 문구는 화면이 i18n 으로 만든다. */
  kind: string;
  detail: string | null;
}

/**
 * 스트립이 띄울 최근 알람 — 최신순.
 *
 * `nowMs` 는 라이브면 최신 프레임 시각, 되감기면 재생 시각이다. 되감기 중에도
 * 그 시점 기준으로 접히므로 스트립이 과거를 함께 재생한다.
 */
export function recentAlarms(
  events: FleetEvent[],
  nowMs: number | null,
  holdMs: number = ALARM_HOLD_MS,
  limit: number = ALARM_STRIP_LIMIT,
): StripAlarm[] {
  if (nowMs === null) return [];
  const since = nowMs - holdMs;
  return events
    .filter((e) => e.category === 'Alarm' && e.sim_time_ms > since && e.sim_time_ms <= nowMs)
    .sort((a, b) => b.sim_time_ms - a.sim_time_ms)
    .slice(0, limit)
    .map((e) => ({
      key: `${e.kind}-${e.sim_time_ms}-${e.robot_id ?? ''}`,
      severity: severityOf(e),
      simTimeMs: e.sim_time_ms,
      robotId: e.robot_id ?? null,
      kind: e.kind,
      detail: e.detail ?? null,
    }));
}

export function computeFleetKpi(
  robots: Robot[],
  missions: MissionLive[],
  zones: ZoneLive[],
  chargers: ChargerLive[],
): FleetKpi {
  return {
    utilization: utilizationOf(robots),
    lowestBattery: lowestBatteryOf(robots),
    missionProgress: missionProgressOf(missions),
    stalled: stalledOf(robots),
    contendedZones: contendedZonesOf(zones),
    chargerUtilization: chargerUtilizationOf(chargers),
    offDuty: offDutyOf(robots),
  };
}
