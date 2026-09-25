import { useEffect, useRef } from 'react';
import { useSearchParams } from 'react-router-dom';

/** Query parameter the organization detail's count cards use to open a filtered list. */
export const ORGANIZATION_PARAM = 'organization';

interface FilterableCrud {
  query: { filters: Record<string, string> };
  patchFilter: (key: string, value: string) => void;
}

/**
 * Wires a list view's organization filter to the `?organization=<id>` deep link (see ADR-030).
 *
 * The organization detail's count cards open lists with that parameter. Every list goes through
 * this hook so none of them ignores the parameter and opens unfiltered.
 *
 * The URL is read once on entry. Applying it on every render would snap the filter back whenever
 * the user changed it on screen.
 */
export function useOrganizationFilter(crud: FilterableCrud): {
  value: string;
  onChange: (value: string) => void;
} {
  const [searchParams, setSearchParams] = useSearchParams();
  const { patchFilter } = crud;
  const applied = useRef(false);

  useEffect(() => {
    if (applied.current) return;
    applied.current = true;
    const initial = searchParams.get(ORGANIZATION_PARAM);
    if (initial) patchFilter('organization_id', initial);
  }, [searchParams, patchFilter]);

  return {
    value: crud.query.filters.organization_id ?? '',
    onChange: (value: string) => {
      patchFilter('organization_id', value);
      // After a deep link, changing the filter must update the URL too, so a reload or shared link
      // does not bring back a filter the user just cleared.
      setSearchParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          if (value) next.set(ORGANIZATION_PARAM, value);
          else next.delete(ORGANIZATION_PARAM);
          return next;
        },
        { replace: true },
      );
    },
  };
}
