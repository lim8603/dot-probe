import { ApiError, type PageQuery, type ProblemDetail } from './types';

/**
 * REST API 클라이언트 (ui_spec §7.4).
 *
 * - base URL: `VITE_API_BASE_URL` (기본 `/api/v1`)
 * - 인증: 등록된 토큰 공급자에서 Bearer 주입 (P3 auth 가 연결)
 * - 에러 정규화: 비정상 응답 → `ApiError`
 * - Optimistic locking: `ifMatch` → If-Match 헤더, 응답 ETag 노출(getWithMeta)
 */

const BASE_URL = import.meta.env.VITE_API_BASE_URL ?? '/api/v1';

type TokenProvider = () => string | null;
let tokenProvider: TokenProvider = () => null;

/** 인증 토큰 공급자 등록 — P3 auth 에서 store 의 토큰을 연결한다(순환 의존 회피). */
export function setAuthTokenProvider(provider: TokenProvider): void {
  tokenProvider = provider;
}

/**
 * 현재 액세스 토큰 — REST 가 Bearer 로 주입하는 것과 **같은 출처**다 (#112).
 *
 * fetch 밖의 경로(Fleet WS 핸드셰이크)가 토큰을 따로 들고 다니지 않게 하려고
 * 노출한다. 값이 아니라 호출 시점에 읽는 함수라, 재발급 뒤 재연결이 낡은
 * 토큰을 다시 쓰는 일이 없다.
 */
export function currentAuthToken(): string | null {
  return tokenProvider();
}

/**
 * 세션 만료 처리 훅 (#109).
 *
 * 액세스 토큰은 15분짜리다. 그동안 401 을 아무도 처리하지 않아서, 만료된 뒤의
 * 화면은 **에러가 아니라 "데이터가 없는 화면"** 으로 보였다 — 라이브 목록이
 * 비어 "가동 중인 라이브가 없습니다"가 떴는데 정작 DB 에는 라이브가 있었다.
 *
 * 그래서 401 은 여기서 한 번만 처리한다: refresh 토큰으로 재발급을 **한 번**
 * 시도하고, 실패하면 세션을 접는다. 호출부마다 401 을 알아서 다루게 하면
 * 반드시 몇 군데는 조용히 빈 목록을 그린다.
 */
type SessionHandlers = {
  /** 새 토큰쌍을 받아온다. 실패하면 `null`. */
  refresh: () => Promise<string | null>;
  /** 더는 살릴 수 없는 세션 — 로그아웃. */
  expire: () => void;
};

let sessionHandlers: SessionHandlers | null = null;

export function setSessionHandlers(handlers: SessionHandlers | null): void {
  sessionHandlers = handlers;
}

/**
 * 동시에 여러 요청이 401 을 받으면 재발급도 여러 번 일어난다. refresh 는
 * 토큰 회전(rotation)이라 두 번째부터는 이미 폐기된 토큰을 들고 가 실패하고,
 * 멀쩡한 세션이 로그아웃된다. 진행 중인 재발급 하나를 공유한다.
 */
let refreshInFlight: Promise<string | null> | null = null;

async function refreshOnce(): Promise<string | null> {
  if (!sessionHandlers) return null;
  refreshInFlight ??= sessionHandlers.refresh().finally(() => {
    refreshInFlight = null;
  });
  return refreshInFlight;
}

/**
 * fetch 밖의 경로(Fleet WS 등)를 위한 세션 복구 (#112).
 *
 * REST 401 과 **같은** 단일 비행 재발급을 공유하는 것이 요점이다. 소켓이
 * 따로 재발급하면 회전된 refresh 토큰을 두 곳이 나눠 갖게 되고, 늦게 도착한
 * 쪽이 이미 폐기된 토큰으로 실패해 **멀쩡한 세션이 로그아웃된다**.
 *
 * @returns 새 액세스 토큰, 살릴 수 없으면 `null`(이때 세션도 함께 접는다).
 */
export async function recoverSession(): Promise<string | null> {
  const fresh = await refreshOnce();
  if (!fresh) sessionHandlers?.expire();
  return fresh;
}

export interface RequestOptions {
  signal?: AbortSignal;
  /** Optimistic locking — PUT/PATCH/DELETE 시 If-Match 로 전송. */
  ifMatch?: string;
  headers?: Record<string, string>;
  /** 내부용 — 토큰 재발급 후 재시도임을 표시해 무한 재시도를 막는다. */
  retriedAfterRefresh?: boolean;
  /**
   * 이 요청의 401 은 세션 복구 절차를 타지 않는다.
   *
   * `/auth/refresh` 자체가 반드시 여기 해당한다: 재발급 요청이 401 을 받고
   * 다시 재발급을 기다리면 **자기가 만든 약속을 자기가 기다려** 영영 끝나지
   * 않는다(세션이 끝났는데 로그아웃도 안 되는 상태로 멈춘다).
   */
  skipSessionRecovery?: boolean;
}

export interface ApiResponse<T> {
  data: T;
  etag: string | null;
}

/** 페이지네이션/정렬/필터 쿼리스트링 생성 (ui_spec §7.4: `?page=0&page_size=20&sort=field:asc&filter[x]=y`). */
export function buildPageQuery(query: PageQuery): string {
  const params = new URLSearchParams();
  if (query.page !== undefined) params.set('page', String(query.page));
  if (query.pageSize !== undefined) params.set('page_size', String(query.pageSize));
  if (query.sort) params.set('sort', query.sort);
  for (const [key, value] of Object.entries(query.filters ?? {})) {
    params.set(`filter[${key}]`, String(value));
  }
  const qs = params.toString();
  return qs ? `?${qs}` : '';
}

async function parseBody(response: Response): Promise<unknown> {
  const text = await response.text();
  if (!text) return undefined;
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

async function toApiError(response: Response): Promise<ApiError> {
  const parsed = await parseBody(response).catch(() => undefined);
  const problem = parsed && typeof parsed === 'object' ? (parsed as ProblemDetail) : undefined;
  // 우리 서버는 `{ error }` 로 낸다 — 그 칸을 읽지 않으면 서버가 공들여 적은 사유가
  // 「422 Unprocessable Entity」로 뭉개져 사람에게 닿지 않는다(#198 실측). 표준 모양을
  // 먼저 보고, 없으면 우리 모양을 본다.
  const message =
    problem?.detail ??
    problem?.title ??
    (typeof problem?.error === 'string' && problem.error ? problem.error : undefined) ??
    `${response.status} ${response.statusText}`;
  return new ApiError(response.status, message, problem);
}

async function request<T>(
  method: string,
  path: string,
  body?: unknown,
  options: RequestOptions = {},
): Promise<ApiResponse<T>> {
  const headers: Record<string, string> = { Accept: 'application/json', ...options.headers };
  // 명시적으로 전달된 Authorization 은 존중하고, 없을 때만 공급자 토큰을 주입한다.
  const token = tokenProvider();
  if (token && !headers.Authorization) headers.Authorization = `Bearer ${token}`;
  if (options.ifMatch) headers['If-Match'] = options.ifMatch;

  let payload: string | FormData | undefined;
  if (body instanceof FormData) {
    // multipart — Content-Type 은 브라우저가 boundary 와 함께 설정한다.
    payload = body;
  } else if (body !== undefined) {
    headers['Content-Type'] = 'application/json';
    payload = JSON.stringify(body);
  }

  const url = path.startsWith('http') ? path : `${BASE_URL}${path}`;
  const response = await fetch(url, { method, headers, body: payload, signal: options.signal });

  // 만료된 액세스 토큰은 한 번 되살려 본다. 재시도는 딱 한 번 — 두 번째 401 은
  // 토큰 문제가 아니라 권한 문제이거나 세션이 정말 끝난 것이다.
  // 호출부가 Authorization 을 직접 준 요청(로그인·리프레시 자체)은 건드리지 않는다.
  if (
    response.status === 401 &&
    !options.retriedAfterRefresh &&
    !options.skipSessionRecovery &&
    !options.headers?.Authorization
  ) {
    const fresh = await refreshOnce();
    if (fresh) {
      return request<T>(method, path, body, { ...options, retriedAfterRefresh: true });
    }
    sessionHandlers?.expire();
  }

  if (!response.ok) throw await toApiError(response);

  const etag = response.headers.get('ETag');
  const data = (response.status === 204 ? undefined : await parseBody(response)) as T;
  return { data, etag };
}

async function requestData<T>(
  method: string,
  path: string,
  body?: unknown,
  options?: RequestOptions,
): Promise<T> {
  return (await request<T>(method, path, body, options)).data;
}

/** REST 클라이언트. 대부분 데이터만 반환하며, ETag 가 필요하면 getWithMeta 를 쓴다. */
export const apiClient = {
  get: <T>(path: string, options?: RequestOptions) => requestData<T>('GET', path, undefined, options),
  post: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    requestData<T>('POST', path, body, options),
  /** multipart/form-data POST (예: 소프트웨어 업로드). */
  postForm: <T>(path: string, form: FormData, options?: RequestOptions) =>
    requestData<T>('POST', path, form, options),
  put: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    requestData<T>('PUT', path, body, options),
  patch: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    requestData<T>('PATCH', path, body, options),
  del: <T>(path: string, options?: RequestOptions) => requestData<T>('DELETE', path, undefined, options),
  /** Optimistic locking 소비용 — 응답 데이터 + ETag 를 함께 반환. */
  getWithMeta: <T>(path: string, options?: RequestOptions) => request<T>('GET', path, undefined, options),
  /** 갱신 엔티티 + 새 ETag 를 함께 반환 — 성공 응답을 재조회 없이 반영할 때. */
  putWithMeta: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    request<T>('PUT', path, body, options),
  /** POST 전이 액션용 putWithMeta 동형 — 서버가 전이 응답에도 ETag 를 싣는다(#101 ⑥). */
  postWithMeta: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    request<T>('POST', path, body, options),
  /**
   * 바이너리 GET — 배경 타일처럼 JSON 이 아닌 응답용(TASK-059B).
   *
   * 타일은 인증 뒤에 있어 `<img src>` 로 직접 못 받는다(헤더를 못 싣는다).
   * OpenLayers 의 `tileLoadFunction` 이 이걸로 받아 objectURL 로 넘긴다.
   */
  getBlob: async (path: string, options: RequestOptions = {}): Promise<Blob> => {
    const headers: Record<string, string> = { ...options.headers };
    const token = tokenProvider();
    if (token && !headers.Authorization) headers.Authorization = `Bearer ${token}`;
    const url = path.startsWith('http') ? path : `${BASE_URL}${path}`;
    const response = await fetch(url, { method: 'GET', headers, signal: options.signal });
    if (!response.ok) throw await toApiError(response);
    return response.blob();
  },
};
