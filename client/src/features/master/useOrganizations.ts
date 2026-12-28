import { useCallback, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/types';

export type Organization = components['schemas']['Organization'];

interface Fetched {
  organizations: Organization[];
  error: string | null;
}

export interface OrganizationsLookup {
  /** All organizations by name ascending, inactive included. */
  organizations: Organization[];
  /** id -> organization, for drawing labels. */
  byId: Map<string, Organization>;
  loading: boolean;
  error: string | null;
  refresh: () => void;
}

/**
 * Organization lookup (see ADR-030).
 *
 * Organizations are filter and display labels, so the app reads one set rather than one per
 * screen. Inactive organizations are included because labels already attached must still render:
 * with active ones only, data tagged with a retired organization would show "unassigned", which is
 * indistinguishable from no value. Pickers block new references with `activeOrganizations`.
 *
 * `loading` is derived, not state: a separate flag would open a window where the response and the
 * flag describe different moments.
 */
export function useOrganizations(): OrganizationsLookup {
  const [fetched, setFetched] = useState<Fetched | null>(null);
  const [reloadToken, setReloadToken] = useState(0);

  useEffect(() => {
    let cancelled = false;
    void fetchAllPages<Organization>('/organizations', { sort: 'name:asc' })
      .then((rows) => {
        if (!cancelled) {
          setFetched({ organizations: rows, error: null });
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setFetched({
            organizations: [],
            error: err instanceof Error ? err.message : String(err),
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [reloadToken]);

  const refresh = useCallback(() => {
    setFetched(null);
    setReloadToken((token) => token + 1);
  }, []);

  const organizations = fetched?.organizations ?? [];
  return {
    organizations,
    byId: new Map(organizations.map((o) => [o.id, o])),
    loading: !fetched,
    error: fetched?.error ?? null,
    refresh,
  };
}

/**
 * Organizations that can take new references (`state === 'Active'`).
 *
 * `current` is kept as an exception: when editing data already tagged with an inactive
 * organization, dropping it from the choices would silently remove the label on save. Retiring
 * blocks new assignments; it does not erase existing ones.
 */
export function activeOrganizations(
  organizations: Organization[],
  current?: string | null,
): Organization[] {
  return organizations.filter((o) => o.state === 'Active' || o.id === current);
}

/**
 * Resolves an organization id to display text.
 *
 * No value reads "unassigned" rather than blank, because blank cannot tell "not set" from "failed
 * to load". An id missing from the lookup says so too: folding it into
 * "unassigned" would make an attached label look absent.
 */
export function useOrganizationLabel(
  byId: Map<string, Organization>,
): (id: string | null | undefined) => string {
  const { t } = useTranslation('solution');
  return (id) => {
    if (!id) return t('organizations.field.unassigned');
    return byId.get(id)?.name ?? t('organizations.field.unknown');
  };
}
