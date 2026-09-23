import { describe, expect, it } from 'vitest';
import {
  countdown,
  editableRowAt,
  inFlight,
  inflowByDestination,
  isWithdrawable,
  nextDueWallMs,
  ordersPerHour,
  rejectionBars,
  resultKey,
  resultTone,
  tallyCells,
  REJECTION_REASONS,
  type OrderOutcome,
  type OrderProgress,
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
    deadline_exceeded: 0,
    rejected: 0,
    cancelled: 0,
    orphaned: 0,
    by_reason: {
      fleet_not_ready: 0,
      duplicate_order: 0,
      queue_overflow: 0,
      destination_unavailable: 0,
      no_route: 0,
      no_capable_robot: 0,
      position_unknown: 0,
    },
    ...over,
  };
}

describe('대조', () => {
  it('진행 중 = 수용 − 종결', () => {
    expect(inFlight(tally({ accepted: 12, completed: 3, failed: 1 }))).toBe(8);
  });

  /**
   * ②-b1(ADR-034)이 `Rejected`·`Cancelled`, ③-a(TASK-066)가 `DeadlineExceeded` 를
   * 계약에 넣었다 — 일곱 칸 전부 실수치이고 `*`(계약 준비 중) 자리는 남지 않는다.
   * 0 이면 그것은 이제 **진짜 0** 이다.
   */
  it('일곱 칸 모두 실데이터다 — 계약 부재 표기가 남아 있지 않다', () => {
    const cells = tallyCells(
      tally({
        published: 12,
        accepted: 12,
        completed: 1,
        rejected: 2,
        cancelled: 1,
        deadline_exceeded: 3,
      }),
    );
    expect(cells).toHaveLength(7);
    expect(cells.every((c) => !('pending' in c))).toBe(true);
    expect(cells.find((c) => c.key === 'rejected')?.value).toBe(2);
    expect(cells.find((c) => c.key === 'cancelled')?.value).toBe(1);
    expect(cells.find((c) => c.key === 'deadline_exceeded')?.value).toBe(3);
    expect(cells.find((c) => c.key === 'published')?.value).toBe(12);
  });

  /** 고아는 상설 칸이 아니다 — `unreachable` 처럼 0 이 아닐 때만 뜨는 줄이다. */
  it('고아는 대조 칸에 없다 (조건부 줄로 뷰가 따로 그린다)', () => {
    const cells = tallyCells(tally({ orphaned: 4 }));
    expect(cells.find((c) => c.key === 'orphaned' as never)).toBeUndefined();
  });

  /** 거부·취소도 종결이다 — 진행 중에서 빠지지 않으면 영원히 안 끝나는 것으로 보인다. */
  it('거부·취소는 진행 중에서 빠진다', () => {
    expect(
      inFlight(tally({ accepted: 12, completed: 3, rejected: 2, cancelled: 1 })),
    ).toBe(6);
  });

  /**
   * 기한 초과(③-a)와 고아(④)도 종결이다 — 백엔드 `Tally::in_flight` 와 같은 식으로
   * 빼지 않으면 잃거나 만료된 주문이 영원히 진행 중으로 남는다.
   */
  it('기한 초과·고아는 진행 중에서 빠진다', () => {
    expect(
      inFlight(tally({ accepted: 10, completed: 2, deadline_exceeded: 3, orphaned: 4 })),
    ).toBe(1);
  });
});

describe('거부 사유별 분포', () => {
  /** 0 인 사유는 그리지 않는다 — 여섯 줄의 빈 막대가 실제 한 건을 덮는다. */
  it('일어난 사유만, 많은 순으로', () => {
    const bars = rejectionBars(
      tally({
        rejected: 6,
        by_reason: {
          fleet_not_ready: 0,
          duplicate_order: 1,
          queue_overflow: 0,
          destination_unavailable: 2,
          no_route: 3,
          no_capable_robot: 0,
          position_unknown: 0,
        },
      }),
    );
    expect(bars).toEqual([
      ['no_route', 3],
      ['destination_unavailable', 2],
      ['duplicate_order', 1],
    ]);
  });

  it('거부가 없으면 막대도 없다', () => {
    expect(rejectionBars(tally())).toEqual([]);
  });

  /** 사유 어휘는 계약이다 — 서버 `RejectionTally` 필드와 1:1 이어야 한다. */
  it('사유 7종이 전부 등재돼 있다', () => {
    expect(REJECTION_REASONS).toHaveLength(7);
    expect(new Set(REJECTION_REASONS).size).toBe(7);
  });
});

describe('결과 표기', () => {
  const accepted = (state: OrderProgress): OrderOutcome => ({
    kind: 'accepted',
    order_id: 'o1',
    state,
  });

  /** 취소는 고장이 아니라 우리가 시킨 것이다 — 빨강이면 조사할 일처럼 읽힌다. */
  it('거부는 error, 취소는 warning', () => {
    expect(resultTone(accepted('rejected'))).toBe('error');
    expect(resultTone(accepted('cancelled'))).toBe('warning');
    expect(resultKey(accepted('rejected'))).toBe('rejected');
  });

  /**
   * 기한 초과는 운반물 과노출이라 실패 계열(error, ADR-050=Danger)이고, 고아는
   * 재시작으로 잃은 것이라 고장이 아닌 warning 이다 — 취소와 같은 계열.
   */
  it('기한 초과는 error, 고아는 warning', () => {
    expect(resultTone(accepted('deadline_exceeded'))).toBe('error');
    expect(resultTone(accepted('orphaned'))).toBe('warning');
    expect(resultKey(accepted('deadline_exceeded'))).toBe('deadline_exceeded');
    expect(resultKey(accepted('orphaned'))).toBe('orphaned');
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

  it('수용된 주문은 마지막 상태로 말한다', () => {
    const accepted = { kind: 'accepted', order_id: 'o1', state: 'completed' } as const;
    expect(resultKey(accepted)).toBe('completed');
    expect(resultTone(accepted)).toBe('success');
    expect(resultTone({ kind: 'accepted', order_id: 'o1', state: 'processing' })).toBe('info');
    expect(resultTone({ kind: 'accepted', order_id: 'o1', state: 'partially_completed' })).toBe(
      'warning',
    );
  });
});

describe('지목형 취소 가능 여부', () => {
  /** 양성 대조 — 참이 되는 경우가 실제로 있어야 아래 음성들이 의미를 갖는다. */
  it('수용됐고 아직 안 끝난 주문에만 걸린다', () => {
    for (const state of ['received', 'processing'] as const) {
      expect(isWithdrawable({ kind: 'accepted', order_id: 'o1', state })).toBe(true);
    }
  });

  it('끝난 주문에는 걸지 않는다', () => {
    const terminal: OrderProgress[] = [
      'completed',
      'partially_completed',
      'failed',
      'deadline_exceeded',
      'rejected',
      'cancelled',
      'orphaned',
    ];
    for (const state of terminal) {
      expect(isWithdrawable({ kind: 'accepted', order_id: 'o1', state })).toBe(false);
    }
  });

  /** 수용되지 않은 발행에는 물릴 주문 자체가 플릿에 없다. */
  it('거부·도달 실패에는 걸지 않는다', () => {
    expect(isWithdrawable({ kind: 'refused', message: 'no route' })).toBe(false);
    expect(isWithdrawable({ kind: 'unreachable', message: 'connection refused' })).toBe(false);
  });
});

describe('편집 행 매칭 (TASK-158 ③)', () => {
  const db = (name: string) => ({ name, id: `id-${name}` });

  /** 스냅샷 순서 = DB 순서가 계약(ADR-043) — 정상 상태에서는 인덱스가 잇는다. */
  it('순서가 같으면 인덱스로 잇는다', () => {
    const rows = [db('1번 포트'), db('2번 포트')];
    expect(editableRowAt(schedule({ name: '2번 포트' }), rows, 1)).toBe(rows[1]);
  });

  /**
   * push 와 폴링 사이 창에서 두 목록이 어긋나면 액션이 빠져야 한다 — 어긋난
   * 행을 고치게 두면 화면의 A 를 눌렀는데 DB 의 B 가 바뀐다.
   */
  it('이름이 어긋난 인덱스에는 붙이지 않는다', () => {
    const rows = [db('1번 포트'), db('2번 포트')];
    expect(editableRowAt(schedule({ name: '3번 포트' }), rows, 1)).toBeNull();
  });

  it('DB 에 아직 없는 행(방금 삭제된 잔상)에는 붙이지 않는다', () => {
    expect(editableRowAt(schedule({ name: '1번 포트' }), [], 0)).toBeNull();
  });
});
