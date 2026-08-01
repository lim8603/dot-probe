/**
 * 오더 시뮬레이션 계약 (`GET /state`, `servers/order-sim/src/http.rs`).
 *
 * 관제가 fleet 의 `/ws`·`/rewind` 를 직접 읽는 것과 같은 관용구로, 브라우저가
 * order-sim 프로세스를 직접 읽는다 — 상위 시스템을 Solution 이 중계하면 실
 * MES 에는 없는 경로가 생긴다(TASK-066 ②-a).
 */

/** 발행 결과 — 서버 `Outcome` 과 같은 태그. */
export type OrderOutcome =
  /** 아무도 판정하지 않았다(전송 실패). 거부와 **다른 것**이다. */
  | { kind: 'unreachable'; message: string }
  /** 플릿이 답한 "아니오". */
  | { kind: 'refused'; message: string }
  | { kind: 'accepted'; order_id: string; state: OrderProgress };

/** 수용된 오더의 마지막 상태. `Rejected`/`Cancelled` 는 계약에 아직 없다. */
export type OrderProgress =
  | 'received'
  | 'processing'
  | 'completed'
  | 'partially_completed'
  | 'failed';

export interface ScheduleView {
  name: string;
  origin: string;
  destination: string;
  payload_type: string;
  period_secs: number;
  jitter_secs: number;
  priority: number;
  limit: number | null;
  paused: boolean;
  published: number;
  /** sim ms. `null` = 다시 발행되지 않는다(일시정지 또는 소진). */
  next_due_in_ms: number | null;
}

export interface Publication {
  external_id: string;
  schedule: string;
  origin: string;
  destination: string;
  payload_type: string;
  sim_time_ms: number;
  wall_time_ms: number;
  outcome: OrderOutcome;
}

export interface Tally {
  published: number;
  accepted: number;
  refused: number;
  unreachable: number;
  completed: number;
  partially_completed: number;
  failed: number;
}

export interface SimSnapshot {
  rate: number;
  elapsed_ms: number;
  wall_time_ms: number;
  schedules: ScheduleView[];
  recent: Publication[];
  tally: Tally;
}

/** 수용됐으나 아직 끝나지 않은 오더 수 — 서버 `Tally::in_flight` 와 같은 식. */
export function inFlight(tally: Tally): number {
  return Math.max(
    0,
    tally.accepted - tally.completed - tally.partially_completed - tally.failed,
  );
}

/**
 * 시간당 예상 발행 건수 — 활성 예약만 센다.
 *
 * 일시정지·소진된 줄이 셈에 남으면 "시작하면 이만큼 나간다"가 거짓이 된다.
 * 이 숫자가 처리량을 넘으면 큐가 발산한다(#123 실측) — 합계 줄이 그것을
 * 착수 전에 보여 주는 자리다.
 */
export function ordersPerHour(schedules: ScheduleView[]): number {
  return schedules
    .filter((s) => s.next_due_in_ms !== null && s.period_secs > 0)
    .reduce((sum, s) => sum + 3600 / s.period_secs, 0);
}

/** 목적지별 유입(시간당) — 합류 지점의 부하는 예약 줄마다 흩어져 안 보인다. */
export function inflowByDestination(schedules: ScheduleView[]): [string, number][] {
  const map = new Map<string, number>();
  for (const s of schedules) {
    if (s.next_due_in_ms === null || s.period_secs <= 0) continue;
    map.set(s.destination, (map.get(s.destination) ?? 0) + 3600 / s.period_secs);
  }
  return [...map.entries()].sort((a, b) => b[1] - a[1]);
}

/**
 * 가장 먼저 발행될 예약까지 남은 **벽시계** ms.
 *
 * 서버는 sim ms 를 준다. 배속으로 나누는 것은 화면의 몫이고, 그래야 배속이
 * 암시가 아니라 눈에 보인다(10× 면 카운트다운이 10배 빨리 준다).
 */
export function nextDueWallMs(schedules: ScheduleView[], rate: number): number | null {
  const due = schedules
    .map((s) => s.next_due_in_ms)
    .filter((ms): ms is number => ms !== null);
  if (due.length === 0 || rate <= 0) return null;
  return Math.min(...due) / rate;
}

/** `mm:ss` (한 시간을 넘으면 `h:mm:ss`). */
export function countdown(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = String(m).padStart(2, '0');
  const ss = String(s).padStart(2, '0');
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

/** 발행 결과를 화면 어휘 키로 — i18n `simulation:result.<key>`. */
export type ResultKey = OrderProgress | 'refused' | 'unreachable';

export function resultKey(outcome: OrderOutcome): ResultKey {
  return outcome.kind === 'accepted' ? outcome.state : outcome.kind;
}

/** 결과의 색 계열. 색만으로 말하지 않으므로 글·아이콘이 항상 동반된다. */
export function resultTone(
  outcome: OrderOutcome,
): 'success' | 'error' | 'warning' | 'info' {
  if (outcome.kind === 'refused') return 'error';
  if (outcome.kind === 'unreachable') return 'warning';
  switch (outcome.state) {
    case 'completed':
      return 'success';
    case 'failed':
      return 'error';
    case 'partially_completed':
      return 'warning';
    default:
      return 'info';
  }
}

/** 대조 칸 한 개. `pending` = 계약 부재(#113 A8 관용구 — `*` + "계약 준비 중"). */
export type TallyCellKey =
  | 'published'
  | 'accepted'
  | 'rejected'
  | 'cancelled'
  | 'completed'
  | 'failed';

export interface TallyCell {
  key: TallyCellKey;
  value: number;
  pending?: boolean;
}

/**
 * 대조 6칸.
 *
 * 거부·취소는 **`OrderState` 에 아직 없다**(슬라이스 ②-b). 값을 0 으로 그리면
 * "거부가 한 건도 없었다"로 읽히는데, 사실은 **셀 수 없다**는 뜻이다 — 그래서
 * 숫자가 아니라 계약 부재를 표시한다. 실패는 반대다: `OrderFailed` 는 슬라이스
 * ①에서 이미 실발행되므로 진짜 0 이다.
 */
export function tallyCells(tally: Tally): TallyCell[] {
  return [
    { key: 'published', value: tally.published },
    { key: 'accepted', value: tally.accepted },
    { key: 'rejected', value: 0, pending: true },
    { key: 'cancelled', value: 0, pending: true },
    { key: 'completed', value: tally.completed },
    { key: 'failed', value: tally.failed },
  ];
}
