import { describe, expect, it } from 'vitest';
import {
  countdown,
  inFlight,
  inflowByDestination,
  nextDueWallMs,
  ordersPerHour,
  resultKey,
  resultTone,
  tallyCells,
  type ScheduleView,
  type Tally,
} from './orderSimTypes';

function schedule(over: Partial<ScheduleView> = {}): ScheduleView {
  return {
    name: '북측 창고',
    origin: 'N-WH-N',
    destination: 'N-SHIP',
    payload_type: 'tote',
    period_secs: 150,
    jitter_secs: 0,
    priority: 0,
    limit: null,
    paused: false,
    published: 0,
    next_due_in_ms: 90_000,
    ...over,
  };
}

function tally(over: Partial<Tally> = {}): Tally {
  return {
    published: 0,
    accepted: 0,
    refused: 0,
    unreachable: 0,
    completed: 0,
    partially_completed: 0,
    failed: 0,
    ...over,
  };
}

describe('대조', () => {
  it('진행 중 = 수용 − 종결', () => {
    expect(inFlight(tally({ accepted: 12, completed: 3, failed: 1 }))).toBe(8);
  });

  /**
   * 거부·취소는 `OrderState` 에 아직 없다(슬라이스 ②-b). 0 으로 그리면 "한 건도
   * 없었다"로 읽히는데 사실은 **셀 수 없다**는 뜻이다. 반대로 실패는 슬라이스
   * ①에서 이미 실발행되므로 진짜 0 이다 — 이 둘을 같이 그리면 계약이 거짓말을
   * 한다.
   */
  it('계약이 없는 칸만 계약 부재로 표시한다 — 실패는 진짜 0 이다', () => {
    const cells = tallyCells(tally({ published: 12, accepted: 12, completed: 1 }));
    const pending = cells.filter((c) => c.pending).map((c) => c.key);
    expect(pending).toEqual(['rejected', 'cancelled']);
    expect(cells.find((c) => c.key === 'failed')?.pending).toBeUndefined();
    expect(cells.find((c) => c.key === 'published')?.value).toBe(12);
  });
});

describe('예약 합계', () => {
  it('시간당 예상 건수는 활성 예약만 센다', () => {
    const schedules = [
      schedule({ period_secs: 150 }), // 24/h
      schedule({ period_secs: 180 }), // 20/h
      schedule({ period_secs: 300, next_due_in_ms: null }), // 일시정지·소진
    ];
    expect(Math.round(ordersPerHour(schedules))).toBe(44);
  });

  /** 목적지가 겹치는 것이 정상이다 — 합류 지점의 부하는 줄마다 흩어져 있다. */
  it('목적지별 유입을 합쳐 준다', () => {
    const schedules = [
      schedule({ destination: 'N-SHIP', period_secs: 150 }),
      schedule({ destination: 'N-SHIP', period_secs: 180 }),
      schedule({ destination: 'N-WH-N', period_secs: 300 }),
    ];
    const inflow = inflowByDestination(schedules);
    expect(inflow.map(([d]) => d)).toEqual(['N-SHIP', 'N-WH-N']);
    expect(Math.round(inflow[0][1])).toBe(44);
  });

  it('발행되지 않는 예약은 유입에서 빠진다', () => {
    expect(inflowByDestination([schedule({ next_due_in_ms: null })])).toEqual([]);
  });
});

describe('카운트다운', () => {
  /**
   * 서버는 sim ms 를 준다. 배속으로 나누는 것은 화면의 몫이고, 그래야 10× 에서
   * 카운트다운이 실제로 10배 빨리 준다 — 배속이 암시가 아니라 눈에 보인다.
   */
  it('다음 발행은 배속으로 나눈 벽시계 시간이다', () => {
    const schedules = [schedule({ next_due_in_ms: 90_000 }), schedule({ next_due_in_ms: 30_000 })];
    expect(nextDueWallMs(schedules, 10)).toBe(3_000);
    expect(nextDueWallMs(schedules, 1)).toBe(30_000);
  });

  it('발행될 예약이 없으면 카운트다운이 없다', () => {
    expect(nextDueWallMs([schedule({ next_due_in_ms: null })], 1)).toBeNull();
    expect(nextDueWallMs([], 1)).toBeNull();
  });

  it('mm:ss — 한 시간을 넘으면 h:mm:ss', () => {
    expect(countdown(0)).toBe('00:00');
    expect(countdown(65_000)).toBe('01:05');
    expect(countdown(3_725_000)).toBe('1:02:05');
  });
});

describe('결과', () => {
  /** 도달 실패는 거부와 다른 것이다 — 아무도 판정하지 않았다. */
  it('도달 실패와 거부를 가른다', () => {
    expect(resultKey({ kind: 'unreachable', message: 'connection refused' })).toBe('unreachable');
    expect(resultTone({ kind: 'unreachable', message: '' })).toBe('warning');
    expect(resultKey({ kind: 'refused', message: 'no route' })).toBe('refused');
    expect(resultTone({ kind: 'refused', message: '' })).toBe('error');
  });

  it('수용된 오더는 마지막 상태로 말한다', () => {
    const accepted = { kind: 'accepted', order_id: 'o1', state: 'completed' } as const;
    expect(resultKey(accepted)).toBe('completed');
    expect(resultTone(accepted)).toBe('success');
    expect(resultTone({ kind: 'accepted', order_id: 'o1', state: 'processing' })).toBe('info');
    expect(resultTone({ kind: 'accepted', order_id: 'o1', state: 'partially_completed' })).toBe(
      'warning',
    );
  });
});
