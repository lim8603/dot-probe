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

export interface RequestOptions {
  signal?: AbortSignal;
  /** Optimistic locking — PUT/PATCH/DELETE 시 If-Match 로 전송. */
  ifMatch?: string;
  headers?: Record<string, string>;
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
  const message = problem?.detail ?? problem?.title ?? `${response.status} ${response.statusText}`;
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
  /** multipart/form-data POST (예: SW 패키지 업로드). */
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
