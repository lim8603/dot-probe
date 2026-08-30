import type {
  FleetEvent,
  RetentionSettings,
  RetentionUpdate,
  TimelineList,
  TimelineRow,
  TimelineSummary,
  TimelineThroughput,
} from './fleetTypes';

/**
 * 운영현황 하루 이력 조회 (ADR-056, TASK-172) — 심각/경고/정보 카운트와 목록의
 * 서버 원천. Fleet 이 매 틱 이벤트를 SQLite 인덱스에 적재하고(mcap 재생과 별개
 * 두 번째 싱크), 여기서 **오늘**(서버 로컬 달력일) 창을 집계·페이지한다.
 *
 * 카운트가 클라 200-cap(개수축)에서 파생하던 것과 다르다: 창이 시간(하루)이라
 * 세션 내내 누적하지 않고 자정에 리셋된다. 리와인드 스크럽 범위와 무관하다.
 */

/**
 * WS 주소에서 fleet HTTP 베이스를 파생한다 — `/rewind`·`/timeline` 은 같은 서버의
 * 형제 표면이므로 설정을 하나 더 만들지 않는다 (`ws://host/ws` → `http://host`).
 */
export function timelineBaseFrom(wsUrl: string): string {
  return wsUrl.replace(/^ws(s?):\/\//, 'http$1://').replace(/\/ws$/, '');
}

/**
 * `GET /timeline/summary` — 오늘(또는 `day=YYYY-MM-DD`)의 카테고리/등급별 카운트.
 * 실패는 throw(503 = 인덱싱 미구성, 호출부가 폴백을 고른다).
 */
export async function fetchTimelineSummary(
  base: string,
  token: string,
  day?: string,
): Promise<TimelineSummary> {
  const query = day ? `?day=${encodeURIComponent(day)}` : '';
  const response = await fetch(`${base}/timeline/summary${query}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`timeline:${response.status}`);
  }
  return (await response.json()) as TimelineSummary;
}

/**
 * `GET /timeline/throughput` — 오늘(또는 `day`) 완료 수(주문·임무·태스크). 시간축
 * KPI 라 프레임 순간값과 달리 서버 집계고, 창이 달력일이라 **라이브 전용**(되감기
 * 스크럽을 따라가지 않는다). 실패는 throw(503 = 인덱싱 미구성, 호출부가 폴백).
 */
export async function fetchTimelineThroughput(
  base: string,
  token: string,
  day?: string,
): Promise<TimelineThroughput> {
  const query = day ? `?day=${encodeURIComponent(day)}` : '';
  const response = await fetch(`${base}/timeline/throughput${query}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`timeline:${response.status}`);
  }
  return (await response.json()) as TimelineThroughput;
}

/**
 * `GET /timeline/list` — 오늘 이벤트 한 페이지(최신순) + 다음 커서 (S2b "더 보기").
 * 실패는 throw.
 */
export async function fetchTimelineList(
  base: string,
  token: string,
  opts: { day?: string; cursor?: number; limit?: number } = {},
): Promise<TimelineList> {
  const params = new URLSearchParams();
  if (opts.day) params.set('day', opts.day);
  if (opts.cursor != null) params.set('cursor', String(opts.cursor));
  if (opts.limit != null) params.set('limit', String(opts.limit));
  const suffix = params.toString() ? `?${params}` : '';
  const response = await fetch(`${base}/timeline/list${suffix}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`timeline:${response.status}`);
  }
  return (await response.json()) as TimelineList;
}

/**
 * 서버 목록 행(`TimelineRow`)을 패널 렌더가 쓰는 `FleetEvent` 로 옮긴다 (S2b) —
 * 「더 보기」로 당긴 오늘 이벤트를 라이브 `timeline` 과 같은 모양으로 병합하기
 * 위해서다. `sim_ms` 를 정렬·시간 표시 키로 쓴다(같은 run 안에서 유효; 서버
 * 재시작 교차 run 의 벽시계 정밀도는 후속). 마커·재생과 무관한 목록 전용.
 */
export function opsRowToEvent(row: TimelineRow): FleetEvent {
  return {
    sim_time_ms: row.sim_ms,
    kind: row.kind,
    category: row.category as FleetEvent['category'],
    robot_id: row.robot_id,
    mission_id: null,
    order_id: null,
    severity: row.grade,
    detail: row.detail,
  } as FleetEvent;
}

/**
 * `GET /config/retention` — 두 보존 축(이력 일 · 녹화 시간)과 읽기전용 경계
 * (ADR-056 S4). `/timeline` 과 같은 fleet HTTP 베이스의 형제 표면이다. 실패는
 * throw(503 = 녹화 미구성; 호출부가 다이얼로그를 접는다).
 */
export async function getRetention(base: string, token: string): Promise<RetentionSettings> {
  const response = await fetch(`${base}/config/retention`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`retention:${response.status}`);
  }
  return (await response.json()) as RetentionSettings;
}

/**
 * `PUT /config/retention` — 두 보존 값을 저장한다(관리자 이상, 재시작 없이 즉시
 * 적용·영속). 성공은 갱신된 설정을 되돌려 준다. 실패는 상태 코드를 실어 throw한다
 * (403 = 권한 부족 · 400 = 1 미만 · 503 = 녹화 미구성 · 500 = 저장 실패).
 */
export async function putRetention(
  base: string,
  token: string,
  body: RetentionUpdate,
): Promise<RetentionSettings> {
  const response = await fetch(`${base}/config/retention`, {
    method: 'PUT',
    headers: {
      Authorization: `Bearer ${token}`,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    throw new Error(`retention:${response.status}`);
  }
  return (await response.json()) as RetentionSettings;
}

/** 심각/경고/정보 3단계로 접은 오늘 알람 카운트 — 칩이 그대로 쓴다. */
export interface OpsSeverityCounts {
  critical: number;
  warning: number;
  info: number;
}

/**
 * `/timeline/summary` 의 (category, grade) 버킷을 심각/경고/정보로 접는다 —
 * `Alarm` 레인만, **`severityOf` 와 정확히 같은 규칙**을 서버 카운트에 적용한다
 * (S2 는 카운트의 원천만 옮기지 fold 의미는 안 바꾼다): `Emergency`/`Critical`
 * =critical · `Warning`=warning · 그 외(Danger·Caution·없음 포함)=info.
 */
export function foldSeverityCounts(summary: TimelineSummary): OpsSeverityCounts {
  const counts: OpsSeverityCounts = { critical: 0, warning: 0, info: 0 };
  for (const bucket of summary.counts) {
    if (bucket.category !== 'Alarm') continue;
    const grade = (bucket.grade ?? '').toLowerCase();
    if (grade === 'emergency' || grade === 'critical') counts.critical += bucket.count;
    else if (grade === 'warning') counts.warning += bucket.count;
    else counts.info += bucket.count;
  }
  return counts;
}
