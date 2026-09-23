import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../app/hooks';
import { notificationEnqueued } from '../features/ui/uiSlice';
import { apiClient, buildPageQuery } from '../api/client';
import type { CrudResource } from '../api/resources';
import { ApiError, type Paged } from '../api/types';

/**
 * 기준정보 공통 CRUD 훅 (TASK-058A ②, ui_spec §7.4).
 *
 * 서버 list 계약(`?page&page_size&sort&filter[..]` → `Paged<T>`)과 낙관적 잠금
 * (ETag/If-Match)을 한 훅으로 묶는다. 목록 상태(페이지·정렬·필터)가 바뀌면
 * 자동으로 다시 불러오고, 쓰기 액션은 성공 토스트를 띄운 뒤 목록을 갱신한다.
 *
 * - 412(수정 충돌)는 토스트 없이 그대로 throw — 폼 다이얼로그가 conflict
 *   배너로 처리한다(CrudFormFrame 시안 `conflict` 상태).
 * - 그 밖의 쓰기 실패는 에러 토스트 후 throw.
 */

export interface CrudQuery {
  page: number;
  pageSize: number;
  /** `field:asc` | `field:desc` */
  sort?: string;
  filters: Record<string, string>;
}

export interface UseCrudResourceResult<T, TUpsert> {
  items: T[];
  total: number;
  loading: boolean;
  /** 목록 로드 실패 메시지 (표시는 뷰 몫). */
  listError: string | null;
  query: CrudQuery;
  /** 사람이 건 필터가 있는가 — 마운트 때의 기본 필터(예: 타입 id)는 치지 않는다. 빈 목록 문구가 가른다. */
  narrowed: boolean;
  setPage: (page: number) => void;
  setPageSize: (pageSize: number) => void;
  setSort: (sort: string | undefined) => void;
  /** 함수형 업데이트 지원 — 디바운스 콜백의 stale 클로저로 인한 필터 유실 방지.
   *  업데이터가 이전 객체를 그대로 반환하면 no-op(재조회·페이지 리셋 없음). */
  setFilters: (
    filters: Record<string, string> | ((prev: Record<string, string>) => Record<string, string>),
  ) => void;
  /** 단일 필터 키 병합 패치 — 빈 값 = 키 제거, 동일 값 = no-op. 다른 필터는 보존한다. */
  patchFilter: (key: string, value: string) => void;
  refresh: () => void;
  /** 편집 진입용 단건 조회 — 낙관적 잠금을 위해 ETag 를 함께 반환. */
  getForEdit: (id: string) => Promise<{ data: T; etag: string | null }>;
  create: (body: TUpsert) => Promise<T>;
  /** `etag` 가 있으면 If-Match 로 조건부 갱신 — 412 는 호출자가 처리. */
  update: (id: string, body: TUpsert, etag?: string | null) => Promise<T>;
  /** `etag` 가 있으면 If-Match 로 조건부 삭제 — 412 는 호출자가 처리. */
  remove: (id: string, etag?: string | null) => Promise<void>;
}

const INITIAL_QUERY: CrudQuery = { page: 0, pageSize: 20, filters: {} };

function patchedFilters(
  prev: Record<string, string>,
  key: string,
  value: string,
): Record<string, string> {
  if ((prev[key] ?? '') === value) return prev;
  const next = { ...prev };
  if (value) next[key] = value;
  else delete next[key];
  return next;
}

export function useCrudResource<T, TUpsert = Partial<T>>(
  /** 리소스 경로 세그먼트 (예: `equipments` → `/api/v1/equipments`) — 유니온이 오타를 컴파일에서 잡는다. */
  resource: CrudResource,
  /** 초기 목록 상태 오버라이드 (예: 기본 필터) — 마운트 시 1회만 반영. */
  initialQuery?: Partial<CrudQuery>,
): UseCrudResourceResult<T, TUpsert> {
  const { t } = useTranslation('common');
  const dispatch = useAppDispatch();
  const [items, setItems] = useState<T[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [listError, setListError] = useState<string | null>(null);
  const [query, setQuery] = useState<CrudQuery>({ ...INITIAL_QUERY, ...initialQuery });
  // 기본 필터는 마운트 때 한 번 정해진다 — 그것과 다르면 사람이 좁힌 것이다.
  const [baseFilters] = useState(() => JSON.stringify(initialQuery?.filters ?? {}));
  const narrowed = JSON.stringify(query.filters) !== baseFilters;
  // 응답 역전 방지 — 최신 요청만 상태에 반영한다.
  const requestSeq = useRef(0);

  const base = `/${resource}`;

  const load = useCallback(async () => {
    const seq = ++requestSeq.current;
    setLoading(true);
    try {
      const qs = buildPageQuery({
        page: query.page,
        pageSize: query.pageSize,
        sort: query.sort,
        filters: query.filters,
      });
      const paged = await apiClient.get<Paged<T>>(`${base}${qs}`);
      if (seq !== requestSeq.current) return;
      // 범위 밖 페이지(예: 마지막 페이지의 마지막 행 삭제 직후)는 마지막
      // 유효 페이지로 되돌린다 — setQuery 가 재로드를 트리거한다.
      const lastPage = Math.max(0, Math.ceil(paged.total / query.pageSize) - 1);
      if (query.page > lastPage) {
        setQuery((q) => ({ ...q, page: lastPage }));
        return;
      }
      setItems(paged.items);
      setTotal(paged.total);
      setListError(null);
    } catch (error) {
      if (seq !== requestSeq.current) return;
      setListError(error instanceof Error ? error.message : String(error));
    } finally {
      if (seq === requestSeq.current) setLoading(false);
    }
  }, [base, query]);

  useEffect(() => {
    void load();
  }, [load]);

  const toast = useCallback(
    (message: string, severity: 'success' | 'error') => {
      dispatch(notificationEnqueued(message, severity));
    },
    [dispatch],
  );

  /** 쓰기 공통 래퍼 — 성공 토스트 + 목록 갱신, 412 외 실패는 에러 토스트. */
  const write = useCallback(
    async <R,>(action: () => Promise<R>, successMessage: string): Promise<R> => {
      try {
        const result = await action();
        toast(successMessage, 'success');
        void load();
        return result;
      } catch (error) {
        const conflict = error instanceof ApiError && error.status === 412;
        if (!conflict) {
          const detail = error instanceof Error ? error.message : String(error);
          toast(t('crud.failed', { detail }), 'error');
        }
        throw error;
      }
    },
    [load, t, toast],
  );

  return {
    items,
    total,
    loading,
    listError,
    query,
    narrowed,
    setPage: useCallback((page: number) => setQuery((q) => ({ ...q, page })), []),
    setPageSize: useCallback(
      (pageSize: number) => setQuery((q) => ({ ...q, pageSize, page: 0 })),
      [],
    ),
    setSort: useCallback(
      (sort: string | undefined) => setQuery((q) => ({ ...q, sort, page: 0 })),
      [],
    ),
    setFilters: useCallback(
      (
        filters:
          | Record<string, string>
          | ((prev: Record<string, string>) => Record<string, string>),
      ) =>
        setQuery((q) => {
          const next = typeof filters === 'function' ? filters(q.filters) : filters;
          // 변화 없음(동일 참조) — 재조회·페이지 리셋을 일으키지 않는다.
          if (next === q.filters) return q;
          return { ...q, filters: next, page: 0 };
        }),
      [],
    ),
    patchFilter: useCallback(
      (key: string, value: string) =>
        setQuery((q) => {
          const next = patchedFilters(q.filters, key, value);
          if (next === q.filters) return q;
          return { ...q, filters: next, page: 0 };
        }),
      [],
    ),
    refresh: useCallback(() => void load(), [load]),
    getForEdit: useCallback(
      (id: string) => apiClient.getWithMeta<T>(`${base}/${id}`),
      [base],
    ),
    create: useCallback(
      (body: TUpsert) => write(() => apiClient.post<T>(base, body), t('crud.created')),
      [base, t, write],
    ),
    update: useCallback(
      (id: string, body: TUpsert, etag?: string | null) =>
        write(
          () => apiClient.put<T>(`${base}/${id}`, body, etag ? { ifMatch: etag } : undefined),
          t('crud.updated'),
        ),
      [base, t, write],
    ),
    remove: useCallback(
      (id: string, etag?: string | null) =>
        write(
          () => apiClient.del<void>(`${base}/${id}`, etag ? { ifMatch: etag } : undefined),
          t('crud.deleted'),
        ),
      [base, t, write],
    ),
  };
}
