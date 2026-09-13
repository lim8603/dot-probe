/**
 * API 공통 타입 (ui_spec §7.4) — REST 클라이언트 계층.
 */

/** RFC 7807 스타일 에러 본문(백엔드 표준). 필드는 선택적. */
export interface ProblemDetail {
  type?: string;
  title?: string;
  status?: number;
  detail?: string;
  /**
   * **우리 서버가 내는 모양이다** — `ApiError` 는 `{ "error": "…" }` 하나를 낸다
   * (solution `error.rs` · fleet 도 같다). RFC 7807 의 `detail` 은 쓰지 않는다.
   */
  error?: string;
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

/**
 * 서버사이드 페이지네이션 응답 봉투 — 서버 `page::Paged`의 와이어 계약과 1:1.
 * 필드명은 서버 테스트(`page::tests::envelope_field_names`)가 고정한다.
 * 엔티티 스키마는 `generated.ts`(openapi-typescript, `npm run gen:api`)가 SSOT.
 */
export interface Paged<T> {
  items: T[];
  page: number;
  page_size: number;
  total: number;
}

/** OpenAPI 코드젠 스키마 단축 별칭 (`components['schemas']`). */
export type { components } from './generated';

/** 페이지네이션/정렬/필터 질의 파라미터 (ui_spec §7.4). */
export interface PageQuery {
  page?: number;
  pageSize?: number;
  /** "field:asc" | "field:desc" */
  sort?: string;
  filters?: Record<string, string | number | boolean>;
}
