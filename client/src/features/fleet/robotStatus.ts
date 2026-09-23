import { alarmGradeRank } from './fleetSlice';
import type { AlarmLive, RobotStatus } from './fleetTypes';

/**
 * 로스터 상태 → 색조. **두 벌로 갈라져 있던 것을 한 벌로 모았다**(TASK-166) —
 * `OperationsPanel` 과 `RobotPopup` 이 같은 표를 각자 들고 있었다.
 *
 * 이 축은 **활동·이상**만 말한다. 운영 모드는 여기 없다 — 자기 표식(띠 + 태그)을
 * 따로 갖는다(`modeMark`). 시안이 그렇게 그린 이유는 두 축이 동시에 참이기
 * 때문이다: *「수동이면서 이동중」* 은 한 칩으로 말할 수 없다.
 */
export const STATUS_TONE: Record<RobotStatus, 'success' | 'primary' | 'warning' | 'error' | 'disabled'> = {
  Ready: 'success',
  Working: 'primary',
  Charging: 'warning',
  Fault: 'error',
  Offline: 'disabled',
};

/** 모드 표식 — 색(띠·태그 채움)과 라벨 키. `null` 이면 표식을 세우지 않는다. */
export interface ModeMark {
  /** 태그 라벨의 i18n 키 (`fleet:mode.*`). 유니온이라 t() 가 타입으로 받는다. */
  labelKey: 'mode.Manual' | 'mode.Maintenance' | 'mode.Unknown';
  /** 채움 색. `null` = 색 없이 점선 외곽선만(「알 수 없음」). */
  color: string | null;
  /** 다크 테마 채움 색. */
  colorDark: string | null;
}

/**
 * 운영 모드 → 화면 표식 (시안 회신 2026-08-09 · 색값은 시안이 정한 것).
 *
 * ## 왜 이 색인가 — 규범이 빨강·황색·녹색을 이미 예약해 두었다
 *
 * IEC 60073(표시기·작동기 코딩 원칙, 범위에 **화면 표시**가 든다)과
 * IEC 60204-1 의 표시등 색 의미는 **상태(condition)** 어휘다 —
 * 빨강=고장/비상 · **황색=이상** · 녹색=정상. 그런데 **운영 모드는 상태가 아니다**:
 * 정비는 이상이 아니라는 것이 ISO 3691-4 의 문장이고 수동도 마찬가지다.
 * 그래서 모드에 황색을 주면 화면이 **「이상」이라고 말하게 되고**, 그것이 정확히
 * TASK-166 이 고친 오독(정비=고장)을 색으로 되살린다.
 *
 * 보라·청회색은 그 예약 의미를 **비켜 간** 축이라 안전하고, 기존 팔레트
 * (파랑=이동 · 청록=충전 · 빨강=오류 · 회색=오프라인)와도 겹치지 않는다.
 * 상세 = `docs/hmi/indicator_colour_requirements.md`.
 *
 * ## 자동은 표식이 없다
 *
 * 기본값이라 대부분의 행에 태그가 서면 노이즈다. 세우지 않으면 **표식이 있다 =
 * 사람 손에 있다** 가 되어 신호가 세진다. IEC 60073 의 원칙과도 맞는다 — 표시는
 * 주의를 끌기 위한 것이고 정상은 표시하지 않는다.
 *
 * ## 준자동은 「수동」으로 선다
 *
 * 화면 어휘는 **자동 / 수동 / 정비 / 알 수 없음** 넷이다(Master 정정). 원장은
 * `SemiAutomatic` 을 그대로 들지만(VDA5050 이 그 값을 보낸다) 화면에서는 수동과
 * 함께 세운다 — 사람 확인 아래 움직이는 것도 **사람 손에 있는 것**이고, 무표식으로
 * 두면 완전 자동을 사칭한다.
 */
export function modeMark(mode: string | null | undefined): ModeMark | null {
  switch (mode) {
    case 'Automatic':
      return null;
    case 'Manual':
    case 'SemiAutomatic':
      return { labelKey: 'mode.Manual', color: '#8E24AA', colorDark: '#8E24AA' };
    case 'Maintenance':
      return { labelKey: 'mode.Maintenance', color: '#546E7A', colorDark: '#78909C' };
    default:
      // `Unknown`, 그리고 우리가 모르는 값. 「자동」과 헷갈리면 안 되므로 태그는
      // 서되 색은 주지 않는다 — 점선 외곽선이 비색상 단서를 겸한다(WCAG 1.4.1).
      return { labelKey: 'mode.Unknown', color: null, colorDark: null };
  }
}

/**
 * 로봇 알람 등급 표식 — 로스터 행 tint (B20 · ADR-054 D2).
 *
 * ## 모드와 **다른 축**의 색이다
 *
 * 모드(보라·청회색)는 규격이 예약한 상태 어휘를 비켜 간 축이지만, 알람은
 * **상태 그 자체**라 IEC 60204-1 의 예약 색을 그대로 쓴다 — **황색=이상**
 * (`Caution`·`Warning`) · **빨강=고장/비상 즉시조치**(`Danger`·`Emergency`·
 * `Critical`). 그래서 모드 표식(좌측 띠·ID 옆 태그)과 **자리도 색도 겹치면
 * 안 된다** — 이 표식은 별도 자리에 선다. 상세 = `docs/hmi/indicator_colour_requirements.md`.
 *
 * ## `None` 은 표식이 없다
 *
 * 활성 알람이 없으면 서버가 `'None'` 을 보내고(분리 이전 되감기 세그먼트도
 * 같게 읽힌다), 그때는 표식을 세우지 않는다 — 모드의 「자동 무표식」과 같은
 * 원칙(표시는 주의를 끄는 것, 정상은 표시하지 않는다).
 *
 * ## 색만으로 말하지 않는다
 *
 * 뜻은 등급 라벨(`fleet:alarm.grade.*`)이 글로 진다(WCAG 1.4.1). 색은 훑는
 * 눈을 받는 보조다.
 */
export interface AlarmGradeMark {
  /** 심각도 묶음 — `warning`=황(이상) · `error`=적(즉시조치). MUI 팔레트 키. */
  tone: 'warning' | 'error';
  /** 등급 라벨 i18n 키 (`fleet:alarm.grade.*`). 유니온이라 t() 가 타입으로 받는다. */
  labelKey:
    | 'alarm.grade.Caution'
    | 'alarm.grade.Warning'
    | 'alarm.grade.Danger'
    | 'alarm.grade.Emergency'
    | 'alarm.grade.Critical';
}

export function alarmGradeMark(grade: string | null | undefined): AlarmGradeMark | null {
  switch (grade) {
    case 'Caution':
    case 'Warning':
      return { tone: 'warning', labelKey: `alarm.grade.${grade}` };
    case 'Danger':
    case 'Emergency':
    case 'Critical':
      return { tone: 'error', labelKey: `alarm.grade.${grade}` };
    default:
      // `None`, `undefined`(분리 이전 세그먼트), 그리고 우리가 모르는 값 —
      // 표식을 세우지 않는다.
      return null;
  }
}

/**
 * 이 프레임의 `mode` 를 **모드로 읽어도 되는가.**
 *
 * 되감기는 축 분리 **이전에** 녹화된 세그먼트를 재생한다(보존 창 24시간). 그
 * 프레임의 `mode` 는 활동·이상이 섞인 옛 8값이라, 그대로 태그에 실으면 화면이
 * *「이동중」을 운영 모드라고* 말한다. 판별자는 값이 아니라 **다른 축의 존재**다 —
 * `runState` 가 없으면 그 프레임은 분리 이전이다.
 */
export function modeIsTrustworthy(runState: string | undefined): boolean {
  return runState !== undefined;
}

/** 이 로봇에 서 있는 활성 알람 중 최고 등급 하나(같으면 먼저 뜬 것) — 로봇 팝업의 사유 한 줄. */
export function robotTopAlarm(alarms: readonly AlarmLive[], robotId: string): AlarmLive | null {
  let top: AlarmLive | null = null;
  for (const alarm of alarms) {
    if (alarm.source !== robotId) continue;
    const rank = alarmGradeRank(alarm.grade);
    const topRank = top ? alarmGradeRank(top.grade) : -1;
    if (rank > topRank || (rank === topRank && top && alarm.raised_at_ms < top.raised_at_ms)) top = alarm;
  }
  return top;
}
