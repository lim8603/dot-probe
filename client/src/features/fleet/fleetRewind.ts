import { color } from '../../theme/tokens';
import {
  REWIND_FRAME_KIND,
  parseFleetUpdate,
  type FleetEvent,
  type FleetUpdate,
  type RewindEntry,
  type RewindManifest,
} from './fleetTypes';

/**
 * Live Rewind 재생기 조회 (ADR-042, TASK-157 ③) — 되감기는 다운로드가 아니라
 * 재생기다: 진입은 `GET /rewind/manifest`(녹화의 모양, 수 KB)로 즉각 서고,
 * 프레임은 재생 헤드 주변 창만 `GET /rewind/window` 로 받는다. 시킹·청크
 * 해제·라이브 꼬리 이음은 전부 서버 몫이다.
 *
 * 창에는 두 종류가 실려 있다: `Frame`(그 순간의 `FleetUpdate` 전체)과
 * 도메인 이벤트(서버 내부 `ProbeEvent` JSON). **클라는 프레임만 소비한다** —
 * 프레임 안의 `events` 가 이미 화면 어휘(wire `FleetEvent`)라, 타임라인
 * 마커도 프레임에서 뽑는 쪽이 원시 이벤트를 별도 파싱하는 것보다 계약이
 * 하나 적다.
 */

/** 되감기 액센트 — 시안 `rwAccent` = 토큰 `fill-warning`(라이트/다크 동일). 캔버스 · 그림자 문자열이 쓰므로 값으로 꺼낸다. */
export const REWIND_ACCENT = color['fill-warning'].light;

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

/** `GET /rewind/window` 응답을 프레임/이벤트로 해석한 결과. */
export interface RewindWindow {
  /** 오래된 순 프레임. */
  frames: RewindFrame[];
  /** 프레임들이 실어 온 이벤트(오래된 순) — 타임라인 마커의 원천. */
  events: FleetEvent[];
  /** 서버 바이트 예산이 창을 잘랐는가 — 다음 창 요청이 이어받는다. */
  truncated: boolean;
}

/** 응답 항목에서 파싱 가능한 프레임만 골라 창을 만든다. */
export function windowFromEntries(entries: RewindEntry[], truncated = false): RewindWindow {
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
  return { frames, events, truncated };
}

/**
 * 녹화의 시간축 — 타임라인 바가 그리는 범위. manifest 의 **최신 run** 만
 * 본다(sim 시계는 서버 재시작마다 반복되므로, 지난 run 은 같은 축 위에
 * 그릴 수 없다 — 교차 run 탐색은 후속).
 */
export interface RewindTimeline {
  /** 스크럽 가능한 가장 이른 sim ms. */
  fromMs: number;
  /** 우단 — 라이브 꼬리가 있으면 "지금", 없으면 마지막 봉인 시각. */
  toMs: number;
}

/**
 * manifest → 타임라인. 봉인 세그먼트가 없고 라이브 꼬리만 있으면(기동 후 첫
 * 회전 전) 꼬리 보존폭을 가정한 표시 창으로 폴백한다.
 */
export function timelineFromManifest(
  manifest: RewindManifest,
  liveNowMs: number | null,
  fallbackSpanMs: number,
): RewindTimeline | null {
  const latestRun = manifest.segments.reduce((max, s) => Math.max(max, s.run), 0);
  const segments = manifest.segments.filter((s) => s.run === latestRun);
  if (segments.length === 0) {
    if (!manifest.has_live_tail || liveNowMs === null) return null;
    return { fromMs: Math.max(0, liveNowMs - fallbackSpanMs), toMs: liveNowMs };
  }
  const fromMs = segments.reduce((min, s) => Math.min(min, s.sim_from_ms), Number.MAX_SAFE_INTEGER);
  const sealedTo = segments.reduce((max, s) => Math.max(max, s.sim_to_ms), 0);
  const toMs = manifest.has_live_tail && liveNowMs !== null ? Math.max(sealedTo, liveNowMs) : sealedTo;
  return { fromMs, toMs };
}

/**
 * 녹화의 모양을 읽어 온다 (`GET /rewind/manifest`) — 즉각 진입의 재료.
 *
 * 실패는 throw 로 알린다(503 = 녹화 미구성, 호출부가 구분한다).
 */
export async function fetchRewindManifest(url: string, token: string): Promise<RewindManifest> {
  const response = await fetch(`${url}/manifest`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`rewind:${response.status}`);
  }
  const body = (await response.json()) as Partial<RewindManifest>;
  return {
    segments: Array.isArray(body.segments) ? body.segments : [],
    has_live_tail: Boolean(body.has_live_tail),
    default_span_secs: typeof body.default_span_secs === 'number' ? body.default_span_secs : 30,
    max_span_secs: typeof body.max_span_secs === 'number' ? body.max_span_secs : 120,
  };
}

/**
 * 재생 헤드 주변 창을 읽어 온다 (`GET /rewind/window`) — 시킹은 서버가 한다.
 *
 * @returns 창(프레임 0건이면 빈 창) — 실패는 throw 로 알린다(호출부가
 *   에러 상태를 화면에 옮긴다).
 */
export async function fetchRewindWindow(
  url: string,
  token: string,
  atMs: number,
  spanSecs: number,
): Promise<RewindWindow> {
  const query = `${url}/window?at_ms=${Math.max(0, Math.floor(atMs))}&span_secs=${Math.max(1, Math.floor(spanSecs))}`;
  const response = await fetch(query, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    // 503 = 서버에 녹화가 구성되지 않음 — 기능 부재이지 오류가 아니므로
    // 호출부가 구분할 수 있게 상태를 싣는다.
    throw new Error(`rewind:${response.status}`);
  }
  const body = (await response.json()) as { entries?: RewindEntry[]; truncated?: boolean };
  return windowFromEntries(
    Array.isArray(body.entries) ? body.entries : [],
    Boolean(body.truncated),
  );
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
