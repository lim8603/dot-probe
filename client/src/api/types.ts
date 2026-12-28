/** Shared API types for the REST client. */

/** RFC 7807 style error body. Every field is optional. */
export interface ProblemDetail {
  type?: string;
  title?: string;
  status?: number;
  detail?: string;
  /**
   * **The shape our server actually sends**: the Solution server's `ApiError` sends a single
   * `{ "error": "…" }`, not the RFC 7807 `detail`.
   */
  error?: string;
  [key: string]: unknown;
}

/** Normalised API error; every non-OK response is thrown as this type. */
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
 * Server-side pagination envelope, matching the server's `page::Paged` wire contract 1:1.
 * The server test `page::tests::envelope_field_names` pins the field names. Entity schemas come
 * from `generated.ts` (openapi-typescript, `npm run gen:api`).
 */
export interface Paged<T> {
  items: T[];
  page: number;
  page_size: number;
  total: number;
}

/** Short alias for the OpenAPI codegen schemas (`components['schemas']`). */
export type { components } from './generated';

/** Pagination, sort and filter query parameters. `page` is 0-based. */
export interface PageQuery {
  page?: number;
  pageSize?: number;
  /** `"field:asc"` or `"field:desc"`. */
  sort?: string;
  filters?: Record<string, string | number | boolean>;
}
