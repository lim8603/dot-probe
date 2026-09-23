import { describe, expect, it } from 'vitest';

import { STATUS_TONE, alarmGradeMark, modeIsTrustworthy, modeMark, robotTopAlarm } from './robotStatus';
import type { AlarmLive } from './fleetTypes';

describe('modeMark', () => {
  it('자동은 표식을 세우지 않는다', () => {
    // 기본값이라 대부분의 행에 태그가 서면 노이즈다. 없어야 "표식이 있다 =
    // 사람 손에 있다"가 성립한다.
    expect(modeMark('Automatic')).toBeNull();
  });

  it('수동·준자동은 같은 보라 태그로 선다', () => {
    // 화면 어휘는 자동/수동/정비/알 수 없음 넷이다(Master). 준자동을 무표식으로
    // 두면 완전 자동을 사칭한다 — 원장은 둘을 그대로 구분해 든다.
    for (const mode of ['Manual', 'SemiAutomatic']) {
      const mark = modeMark(mode);
      expect(mark?.labelKey).toBe('mode.Manual');
      expect(mark?.color).toBe('#8E24AA');
    }
  });

  it('정비는 청회색이고 오프라인 회색과 갈린다', () => {
    const mark = modeMark('Maintenance');
    expect(mark?.color).toBe('#546E7A');
    expect(mark?.colorDark).toBe('#78909C');
  });

  it('모드에 상태 어휘(빨강·황색·녹색)를 쓰지 않는다', () => {
    // IEC 60073 / IEC 60204-1 이 그 셋을 condition 에 예약해 두었고, 정비는
    // 이상이 아니다(ISO 3691-4). 황색을 주면 화면이 "이상"이라고 말한다 —
    // TASK-166 이 계약에서 고친 오독을 색으로 재발시키는 것이다.
    const reserved = ['#f44336', '#ff9800', '#ffc107', '#4caf50', '#ffeb3b'];
    for (const mode of ['Manual', 'SemiAutomatic', 'Maintenance', 'Unknown']) {
      const mark = modeMark(mode);
      if (mark?.color) {
        expect(reserved).not.toContain(mark.color.toLowerCase());
      }
    }
  });

  it('알 수 없음은 색 대신 점선이 진다', () => {
    // 색이 없어야 「자동」과 헷갈리지 않으면서, 비색상 단서로 값을 말한다.
    const mark = modeMark('Unknown');
    expect(mark?.labelKey).toBe('mode.Unknown');
    expect(mark?.color).toBeNull();
  });

  it('모르는 값도 자동으로 새지 않는다', () => {
    // `RobotModeState` 는 non_exhaustive 다 — 새 값이 붙어도 무표식(=자동)으로
    // 떨어지면 안 된다.
    for (const mode of ['T1', 'T2', '', null, undefined]) {
      expect(modeMark(mode)?.labelKey).toBe('mode.Unknown');
    }
  });
});

describe('alarmGradeMark', () => {
  it('황(이상) = 주의·경고, 적(즉시조치) = 위험·비상·치명', () => {
    // IEC 60204-1: 황색=이상, 빨강=고장/비상. 모드 축(보라·청회색)과 다른 축이다.
    expect(alarmGradeMark('Caution')?.tone).toBe('warning');
    expect(alarmGradeMark('Warning')?.tone).toBe('warning');
    expect(alarmGradeMark('Danger')?.tone).toBe('error');
    expect(alarmGradeMark('Emergency')?.tone).toBe('error');
    expect(alarmGradeMark('Critical')?.tone).toBe('error');
  });

  it('등급 라벨 키를 든다', () => {
    expect(alarmGradeMark('Warning')?.labelKey).toBe('alarm.grade.Warning');
    expect(alarmGradeMark('Critical')?.labelKey).toBe('alarm.grade.Critical');
  });

  it('None·누락·모르는 값은 표식을 세우지 않는다', () => {
    // `'None'` = 활성 알람 없음, undefined = 분리 이전 되감기 세그먼트. 둘 다
    // 표식 없음이라 로스터·목록이 조용하다(정상은 표시하지 않는다).
    for (const grade of ['None', '', 'Weird', null, undefined]) {
      expect(alarmGradeMark(grade)).toBeNull();
    }
  });
});

describe('modeIsTrustworthy', () => {
  it('축 분리 이전 세그먼트에서는 mode 를 모드로 읽지 않는다', () => {
    // 되감기가 24시간 창의 옛 프레임을 재생한다. 그 `mode` 는 활동이 섞인 옛
    // 8값이라, 그대로 태그에 실으면 화면이 「이동중」을 운영 모드라고 말한다.
    // 판별자는 값이 아니라 다른 축의 존재다.
    expect(modeIsTrustworthy(undefined)).toBe(false);
    expect(modeIsTrustworthy('Idle')).toBe(true);
  });
});

describe('STATUS_TONE', () => {
  it('운영 모드는 이 축에 없다 — 활동·이상만 든다', () => {
    expect(Object.keys(STATUS_TONE).sort()).toEqual([
      'Charging',
      'Fault',
      'Offline',
      'Ready',
      'Working',
    ]);
  });
});

describe('robotTopAlarm', () => {
  const alarm = (source: string, grade: string, raised: number, code = 'c'): AlarmLive => ({
    source,
    code,
    grade,
    message: code,
    recovery: 'Manual',
    origin: 'Robot',
    raised_at_ms: raised,
  });

  it('그 로봇의 활성 알람 중 최고 등급 하나 — 같은 등급이면 먼저 뜬 것', () => {
    const alarms = [
      alarm('r1', 'Warning', 10, 'w'),
      alarm('r2', 'Critical', 5, 'other'),
      alarm('r1', 'Emergency', 30, 'e-late'),
      alarm('r1', 'Emergency', 20, 'e-early'),
    ];
    expect(robotTopAlarm(alarms, 'r1')?.code).toBe('e-early');
  });

  it('그 로봇 알람이 없으면 null', () => {
    expect(robotTopAlarm([alarm('r2', 'Critical', 5)], 'r1')).toBeNull();
  });
});
