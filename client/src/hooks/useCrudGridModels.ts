import { useCallback, useMemo } from 'react';
import type { GridPaginationModel, GridSortModel } from '@mui/x-data-grid';
import type { CrudQuery } from './useCrudResource';

/** The part of the `useCrudResource` result that the grid models derive from. */
interface CrudGridSource {
  query: CrudQuery;
  narrowed?: boolean;
  listError: string | null;
  refresh: () => void;
  setPage: (page: number) => void;
  setPageSize: (pageSize: number) => void;
  setSort: (sort: string | undefined) => void;
}

export interface CrudGridModels {
  sortModel: GridSortModel;
  paginationModel: GridPaginationModel;
  onSortModelChange: (model: GridSortModel) => void;
  onPaginationModelChange: (model: GridPaginationModel) => void;
  /** Whether an empty list means "nothing matches the filter" rather than "nothing yet". */
  narrowed: boolean;
  /** Why the last read of the list failed, or `null`. */
  failure: string | null;
  onRetry: () => void;
}

/**
 * Maps `useCrudResource` list state to controlled DataGrid models.
 *
 * Spread straight onto the same-named `CrudTable` props:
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
      // A page size change also returns to the first page, so it wins over a page change.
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

  return {
    sortModel,
    paginationModel,
    onSortModelChange,
    onPaginationModelChange,
    narrowed: crud.narrowed ?? false,
    failure: crud.listError,
    onRetry: crud.refresh,
  };
}
