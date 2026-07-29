import {
  REWIND_FRAME_KIND,
  parseFleetUpdate,
  type FleetEvent,
  type FleetUpdate,
  type RewindEntry,
} from './fleetTypes';

/**
 * Live Rewind 조회 (`GET /rewind`, ADR-003) — 최근 창의 프레임을 읽어 온다.
 *
 * 스트림에는 두 종류가 실려 있다: `Frame`(그 순간의 `FleetUpdate` 전체)과
 * 도메인 이벤트(서버 내부 `ProbeEvent` JSON). **클라는 프레임만 소비한다** —
 * 프레임 안의 `events` 가 이미 화면 어휘(wire `FleetEvent`)라, 타임라인
 * 마커도 프레임에서 뽑는 쪽이 원시 이벤트를 별도 파싱하는 것보다 계약이
 * 하나 적다.
 */

/** 되감기 액센트 — 시안 `rwAccent`. 라이트/다크 동일(#F57C00). */
export const REWIND_ACCENT = '#F57C00';

/** sim ms → `h:mm:ss` (시 패딩 없음, 시안 clock 포맷). 벽시계 부재 시 폴백. */
export function rewindClock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  return `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

/**
 * epoch ms → 운영자 로컬 `HH:MM:SS` (#119 Master 지시 — "그 장면이 실제로
 * 언제였나"는 sim 시계가 아니라 벽시계의 질문이다).
 */
export function localClock(epochMs: number): string {
  const date = new Date(epochMs);
  return [date.getHours(), date.getMinutes(), date.getSeconds()]
    .map((n) => String(n).padStart(2, '0'))
    .join(':');
}

/** epoch ms → 로컬 `HH:MM` — 트랙 양끝 라벨 전용(초 생략). */
export function localShort(epochMs: number): string {
  const date = new Date(epochMs);
  return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`;
}

/** 되감기 창의 프레임 1건 — 정렬 키(t)와 그 순간의 화면 상태. */
export interface RewindFrame {
  /** 프레임의 sim time (ms) — 스트림 정렬 키. */
  t: number;
  /** 그 순간 팬아웃이 방송한 것과 동일한 프레임. */
  update: FleetUpdate;
}

/**
 * WS 주소에서 rewind REST 주소를 파생한다 — 같은 서버의 다른 표면이므로
 * 설정을 하나 더 만들지 않는다 (`ws://host/ws` → `http://host/rewind`).
 */
export function rewindUrlFrom(wsUrl: string): string {
  return wsUrl.replace(/^ws(s?):\/\//, 'http$1://').replace(/\/ws$/, '/rewind');
}

/** `GET /rewind` 응답을 프레임/이벤트로 해석한 결과. */
export interface RewindWindow {
  /** 오래된 순 프레임. */
  frames: RewindFrame[];
  /** 프레임들이 실어 온 이벤트(오래된 순) — 타임라인 마커의 원천. */
  events: FleetEvent[];
}

/** 응답 항목에서 파싱 가능한 프레임만 골라 창을 만든다. */
export function windowFromEntries(entries: RewindEntry[]): RewindWindow {
  const frames: RewindFrame[] = [];
  const events: FleetEvent[] = [];
  for (const entry of entries) {
    if (entry.kind !== REWIND_FRAME_KIND) continue;
    let parsed: unknown;
    try {
      parsed = JSON.parse(entry.payload);
    } catch {
      continue; // 손상 항목은 조용히 건너뛴다 — best-effort 스트림.
    }
    const update = parseFleetUpdate(parsed);
    if (!update) continue;
    frames.push({ t: entry.sim_time_ms, update });
    if (Array.isArray(update.events)) events.push(...update.events);
  }
  return { frames, events };
}

/**
 * 되감기 창을 읽어 온다.
 *
 * @returns 창(프레임 0건이면 빈 창) — 실패는 throw 로 알린다(호출부가
 *   에러 상태를 화면에 옮긴다).
 */
export async function fetchRewindWindow(
  url: string,
  token: string,
  fromMs: number,
  toMs: number,
): Promise<RewindWindow> {
  const query = `${url}?from_ms=${Math.max(0, Math.floor(fromMs))}&to_ms=${Math.max(0, Math.floor(toMs))}`;
  const response = await fetch(query, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    // 503 = 서버에 스트림이 구성되지 않음(REDIS_URL 없음) — 기능 부재이지
    // 오류가 아니므로 호출부가 구분할 수 있게 상태를 싣는다.
    throw new Error(`rewind:${response.status}`);
  }
  const body = (await response.json()) as { entries?: RewindEntry[] };
  return windowFromEntries(Array.isArray(body.entries) ? body.entries : []);
}

/**
 * 재생 위치가 가리키는 프레임 — `t <= playheadMs` 인 마지막 프레임(이진 탐색).
 * 창 시작 전이면 첫 프레임을 준다(빈 화면보다 낫다). 프레임이 없으면 null.
 */
export function frameAt(frames: RewindFrame[], playheadMs: number): RewindFrame | null {
  if (frames.length === 0) return null;
  let lo = 0;
  let hi = frames.length - 1;
  if (frames[0].t > playheadMs) return frames[0];
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (frames[mid].t <= playheadMs) lo = mid;
    else hi = mid - 1;
  }
  return frames[lo];
}
