/**
 * 주문 시뮬레이션 계약 (`GET /state`, `servers/order-sim/src/http.rs`).
 *
 * 관제가 fleet 의 `/ws`·`/rewind` 를 직접 읽는 것과 같은 관용구로, 브라우저가
 * order-sim 프로세스를 직접 읽는다 — 상위 시스템을 Solution 이 중계하면 실
 * MES 에는 없는 경로가 생긴다(TASK-066 ②-a).
 */

/** 발행 결과 — 서버 `Outcome` 과 같은 태그. */
export type OrderOutcome =
  /** 아무도 판정하지 않았다(전송 실패). 거부와 **다른 것**이다. */
  | { kind: 'unreachable'; message: string }
  /** 전송 시점에 플릿이 답한 "아니오"(요청 자체가 잘못됨). */
  | { kind: 'refused'; message: string }
  | {
      kind: 'accepted';
      order_id: string;
      state: OrderProgress;
      /** `state === 'rejected'` 일 때의 사유(ADR-034). */
      reason?: RejectionReason;
      /**
       * `state === 'cancelled'` 일 때 **로봇이 이미 가져갔는지**.
       *
       * 이송에서 운반물의 위치가 다음 수를 가른다 — `in_flight` 는 짐이 어느
       * 로봇 위에 있다는 뜻이고, `before_start` 는 출발지에 그대로라는 뜻이다.
       */
      cancel_kind?: CancelKind;
      /**
       * 이 주문이 갈라진 임무들(이월 B25). 플릿이 아직 변환하지 않았으면 없다.
       *
       * 개수만이 아니라 **id** 인 이유 — `partially_completed` 를 받았을 때
       * 상위가 묻는 것은 "몇 개였나"가 아니라 "**어느 구간**이 남았나"다.
       */
      mission_ids?: string[];
    };

/** 취소 시점 구분 — 판정은 플릿이 한다(우리는 우리 발신 시각만 안다). */
export type CancelKind = 'before_start' | 'in_flight';

/** 수용된 주문의 마지막 상태. */
export type OrderProgress =
  | 'received'
  | 'processing'
  | 'completed'
  | 'partially_completed'
  | 'failed'
  | 'rejected'
  | 'cancelled'
  /**
   * 운반물이 최대 노출 시간을 넘겨 종결(TASK-066 ③-a). `failed` 와 **별개** —
   * 미션이 실패한 게 아니라 노출 기한이 끝났다(운영 의미가 다르고 알람 등급도
   * 갈린다, ADR-050 = Danger).
   */
  | 'deadline_exceeded'
  /**
   * 플릿이 재시작하며 이 주문을 잊었다(TASK-066 ④). 플릿이 *보고*하는 상태가
   * 아니라 — 더 이상 들고 있지 않은 주문을 보고할 수 없다 — order-sim 이
   * 재접속 때 플릿 정체성 변화를 보고 추론한다. 잃은 주문이 영원히 진행 중으로
   * 남지 않게 하고, 대조가 "이건 재시작으로 잃었다"를 정직히 드러내는 자리.
   */
  | 'orphaned';

/**
 * 플릿이 주문을 거부한 사유 7종(ADR-034).
 *
 * 판정자는 **플릿**이다 — 상위 시스템은 자기가 거부당할 확률을 정하지 않고
 * 받는다. 거부를 *만드는* 것은 세계·로봇 조작이고(이월 B21), 여기 있는 것은
 * 그 결과를 세는 어휘뿐이다.
 */
export type RejectionReason =
  | 'fleet_not_ready'
  | 'duplicate_order'
  | 'queue_overflow'
  | 'destination_unavailable'
  | 'no_route'
  | 'no_capable_robot'
  | 'position_unknown';

/** 분포 막대 순서 — 서버 `RejectionTally` 필드와 1:1. */
export const REJECTION_REASONS: readonly RejectionReason[] = [
  'destination_unavailable',
  'no_route',
  'no_capable_robot',
  'position_unknown',
  'queue_overflow',
  'fleet_not_ready',
  'duplicate_order',
] as const;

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
  /** 운반물이 노출 기한을 넘겨 종결(TASK-066 ③-a). `failed` 와 별개로 센다. */
  deadline_exceeded: number;
  rejected: number;
  cancelled: number;
  /**
   * 플릿 재시작으로 잊혀 재접속 때 정리된 주문(TASK-066 ④). 청정 실행에서는
   * 0 을 유지하다 플릿이 튕기면 진행 중 전체만큼 점프하는 — 재시작의 눈에 보이는
   * 증상이다.
   */
  orphaned: number;
  by_reason: RejectionTally;
}

/** 사유별 누적 거부 수 — 키는 `RejectionReason` 과 같다. */
export type RejectionTally = Record<RejectionReason, number>;

export interface SimSnapshot {
  /**
   * 발행 루프가 지금 돌고 있는가(제어 API ②-b2).
   *
   * 연결 여부와 **다른 사실**이다 — 숫자가 안 늘 때 *시뮬레이터가 죽은 것*과
   * *내가 멈춘 것*은 다음 수가 다르므로 화면이 갈라 말해야 한다.
   */
  running: boolean;
  rate: number;
  /** 이번 실행이 일부러 취소하는 비율(0 = 없음). */
  cancel_rate: number;
  elapsed_ms: number;
  wall_time_ms: number;
  schedules: ScheduleView[];
  recent: Publication[];
  tally: Tally;
  /** 이 시뮬레이터를 결속한 솔루션(B33 ⓐ) — 첫 `SyncSimulation` 이 정한다. */
  solution_id?: string;
  /** 지금 돌고 있는 시나리오의 해시(ADR-043 — 재현 = seed + hash). */
  snapshot_hash?: string;
  /** 돌고 있는 설정의 출처 — 파일 폴백 / 동기화 / 없음. */
  config_source: 'file' | 'sync' | 'none';
}

/**
 * `/state` 의 실행 행(i번째)에 편집 스토어(Solution DB)의 행을 붙일 수 있는가.
 *
 * 스냅샷 순서 = DB `(position, created_at, id)` 순서가 계약이라(ADR-043 — 순서가
 * RNG 소모 순서다) **인덱스로** 잇되, push 와 폴링 사이의 창에서 두 목록이
 * 어긋날 수 있으므로 이름까지 맞을 때만 편집을 허용한다 — 어긋난 행을 고치게
 * 두면 화면의 A 를 눌렀는데 DB 의 B 가 바뀐다.
 */
export function editableRowAt<T extends { name: string }>(
  stateRow: ScheduleView,
  dbRows: readonly T[],
  index: number,
): T | null {
  const candidate = dbRows[index];
  return candidate && candidate.name === stateRow.name ? candidate : null;
}

/** 수용됐으나 아직 끝나지 않은 주문 수 — 서버 `Tally::in_flight` 와 같은 식. */
export function inFlight(tally: Tally): number {
  return Math.max(
    0,
    tally.accepted -
      tally.completed -
      tally.partially_completed -
      tally.failed -
      tally.deadline_exceeded -
      tally.rejected -
      tally.cancelled -
      tally.orphaned,
  );
}

/**
 * 사유별 분포 — 0 인 사유는 빼고, 많은 순으로.
 *
 * `by_reason` 부재를 견딘다: 구버전 order-sim 이 붙었을 때 분포가 비는 것은
 * 옳지만, 그 때문에 **화면 전체가 사라지는 것**은 옳지 않다(파생 하나가 배포
 * 스큐로 콘솔을 백지로 만들면 안 된다).
 */
export function rejectionBars(tally: Tally): [RejectionReason, number][] {
  const byReason = tally.by_reason ?? ({} as Partial<RejectionTally>);
  return REJECTION_REASONS.map(
    (reason) => [reason, byReason[reason] ?? 0] as [RejectionReason, number],
  )
    .filter(([, count]) => count > 0)
    .sort((a, b) => b[1] - a[1]);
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

/**
 * 이 발행에 「취소」를 걸 수 있는가 — **수용됐고 아직 안 끝난** 것만(②-b2).
 *
 * 판정자는 여전히 플릿이다(ADR-034 — 우리가 보낸 시각과 플릿의 틱 사이에 무슨
 * 일이 있었는지 우리는 모른다). 여기서 하는 일은 판정이 아니라 **끝난 줄에
 * 누를 수 있는 버튼을 남기지 않는 것**이다. 남겨 두면 눌리고, 눌리면 409 가
 * 돌아오며, 그 409 는 사용자가 뭘 잘못해서가 아니다.
 */
export function isWithdrawable(outcome: OrderOutcome): boolean {
  return (
    outcome.kind === 'accepted' &&
    (outcome.state === 'received' || outcome.state === 'processing')
  );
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
    // 기한 초과는 운반물이 노출 창을 넘겼을 수 있어 일반 실패보다 급하다
    // (ADR-050 = Danger) — 색으로도 실패·거부와 같은 error 계열에 둔다.
    case 'failed':
    case 'rejected':
    case 'deadline_exceeded':
      return 'error';
    // 취소는 **우리가 시킨 것**, 고아는 **재시작으로 잃은 것** — 둘 다 로봇/미션의
    // 고장이 아니라, 빨강으로 칠하면 조사할 일처럼 읽힌다(부분 완료와 같은 계열).
    case 'partially_completed':
    case 'cancelled':
    case 'orphaned':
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
  | 'failed'
  | 'deadline_exceeded';

export interface TallyCell {
  key: TallyCellKey;
  value: number;
  pending?: boolean;
}

/**
 * 대조 7칸.
 *
 * 일곱 칸 전부 실데이터다 — ②-b1(ADR-034)이 `Rejected`·`Cancelled` 를,
 * ③-a(TASK-066)가 `DeadlineExceeded` 를 계약에 넣으면서 `*`(계약 준비 중) 자리가
 * 전부 실수치가 됐다. `pending` 관용구는 구조로 남겨 둔다: 다음에 상설 칸이 될
 * 카운터가 계약보다 화면에 먼저 서야 할 때 이 자리를 쓴다.
 *
 * `orphaned` 는 여기 없다 — 상설 칸이 아니라 재시작 증상이라(청정 실행에서 0)
 * `unreachable` 처럼 0 이 아닐 때만 뜨는 줄로 뷰가 따로 그린다.
 */
export function tallyCells(tally: Tally): TallyCell[] {
  return [
    { key: 'published', value: tally.published },
    { key: 'accepted', value: tally.accepted },
    { key: 'rejected', value: tally.rejected },
    { key: 'cancelled', value: tally.cancelled },
    { key: 'completed', value: tally.completed },
    { key: 'failed', value: tally.failed },
    { key: 'deadline_exceeded', value: tally.deadline_exceeded },
  ];
}
