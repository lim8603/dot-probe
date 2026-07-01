/**
 * API 공통 타입 (ui_spec §7.4) — REST 클라이언트 계층.
 */

/** RFC 7807 스타일 에러 본문(백엔드 표준). 필드는 선택적. */
export interface ProblemDetail {
  type?: string;
  title?: string;
  status?: number;
  detail?: string;
  [key: string]: unknown;
}

/** 정규화된 API 에러 — 모든 비정상 응답은 이 타입으로 throw 된다. */
export class ApiError extends Error {
  readonly status: number;
  readonly problem?: ProblemDetail;

  constructor(status: number, message: string, problem?: ProblemDetail) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.problem = problem;
  }
}

/** 서버사이드 페이지네이션 응답. */
export interface Paged<T> {
  items: T[];
  page: number;
  pageSize: number;
  total: number;
}

/** 페이지네이션/정렬/필터 질의 파라미터 (ui_spec §7.4). */
export interface PageQuery {
  page?: number;
  pageSize?: number;
  /** "field:asc" | "field:desc" */
  sort?: string;
  filters?: Record<string, string | number | boolean>;
}
