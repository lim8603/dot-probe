import { useCallback, useMemo } from 'react';
import type { GridPaginationModel, GridSortModel } from '@mui/x-data-grid';
import type { CrudQuery } from './useCrudResource';

/** `useCrudResource` 결과 중 그리드 모델 도출에 필요한 부분. */
interface CrudGridSource {
  query: CrudQuery;
  narrowed?: boolean;
  setPage: (page: number) => void;
  setPageSize: (pageSize: number) => void;
  setSort: (sort: string | undefined) => void;
}

export interface CrudGridModels {
  sortModel: GridSortModel;
  paginationModel: GridPaginationModel;
  onSortModelChange: (model: GridSortModel) => void;
  onPaginationModelChange: (model: GridPaginationModel) => void;
  /** 빈 목록이 「조건에 맞는 … 없음」인가(필터) · 「아직 없음」인가. */
  narrowed: boolean;
}

/**
 * `useCrudResource` 의 목록 상태 ↔ DataGrid 컨트롤드 모델 변환 훅
 * (TASK-058C — 058B 리뷰 백로그: sortModel/paginationModel 도출과 변경
 * 핸들러가 뷰마다 복붙되던 것을 추출).
 *
 * `CrudTable` 의 동명 props 에 그대로 스프레드한다:
 * `<CrudTable {...useCrudGridModels(crud)} ... />`
 */
export function useCrudGridModels(crud: CrudGridSource): CrudGridModels {
  const { query, setPage, setPageSize, setSort } = crud;

  const sortModel: GridSortModel = useMemo(
    () =>
      query.sort
        ? [
            {
              field: query.sort.split(':')[0],
              sort: query.sort.endsWith(':desc') ? 'desc' : 'asc',
            },
          ]
        : [],
    [query.sort],
  );

  const paginationModel: GridPaginationModel = useMemo(
    () => ({ page: query.page, pageSize: query.pageSize }),
    [query.page, query.pageSize],
  );

  const onPaginationModelChange = useCallback(
    (model: GridPaginationModel) => {
      // 페이지 크기 변경은 첫 페이지 복귀를 수반하므로 페이지 변경보다 우선한다.
      if (model.pageSize !== query.pageSize) setPageSize(model.pageSize);
      else setPage(model.page);
    },
    [query.pageSize, setPage, setPageSize],
  );

  const onSortModelChange = useCallback(
    (model: GridSortModel) =>
      setSort(model[0] ? `${model[0].field}:${model[0].sort ?? 'asc'}` : undefined),
    [setSort],
  );

  return { sortModel, paginationModel, onSortModelChange, onPaginationModelChange, narrowed: crud.narrowed ?? false };
}
