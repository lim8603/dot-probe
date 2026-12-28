import { useCallback, useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import type { components } from '../../api/types';

export type OrganizationReferences = components['schemas']['OrganizationReferences'];

/** Display order for the count cards and the delete-refusal list, independent of the server's response order. */
export const ORGANIZATION_ENTITIES = [
  'users',
  'maps',
  'robot_instances',
  'payload_instances',
  'equipments',
  'protocols',
  'work_instruction_packs',
  'job_templates',
  'solutions',
  'sw_instances',
] as const;

export type OrganizationEntity = (typeof ORGANIZATION_ENTITIES)[number];

/** List route per entity, so a count card or reference row takes the user to that screen. */
export const ORGANIZATION_ENTITY_ROUTE: Record<OrganizationEntity, string> = {
  users: '/master/users',
  protocols: '/master/protocols',
  maps: '/master/backgrounds',
  robot_instances: '/master/robots',
  payload_instances: '/master/payloads',
  equipments: '/master/equipments',
  work_instruction_packs: '/master/work-instructions',
  job_templates: '/master/job-templates',
  solutions: '/solutions',
  sw_instances: '/master/sw-packages',
};

export interface OrganizationReferencesState {
  /** Entity -> reference count. The server includes zeros, so a missing key means "not counted". */
  counts: Map<string, number>;
  total: number;
  loading: boolean;
  error: string | null;
  refresh: () => void;
}

interface Fetched {
  organizationId: string;
  refs: OrganizationReferences | null;
  error: string | null;
}

/**
 * Counts of data referencing one organization (see ADR-030).
 *
 * Asked only for the selected organization: as a list column it would run one aggregate per
 * entity for every row on the page, so it serves the detail panel and the delete check only.
 *
 * The result carries the organization id and is matched at render, so right after switching, the
 * previous organization's numbers never pass as the new one's.
 */
export function useOrganizationReferences(
  organizationId: string | null | undefined,
): OrganizationReferencesState {
  const [fetched, setFetched] = useState<Fetched | null>(null);
  const [reloadToken, setReloadToken] = useState(0);

  useEffect(() => {
    if (!organizationId) return undefined;
    let cancelled = false;
    void apiClient
      .get<OrganizationReferences>(`/organizations/${organizationId}/references`)
      .then((refs) => {
        if (!cancelled) setFetched({ organizationId, refs, error: null });
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setFetched({
            organizationId,
            refs: null,
            error: err instanceof Error ? err.message : String(err),
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [organizationId, reloadToken]);

  const current =
    organizationId && fetched?.organizationId === organizationId ? fetched : null;

  return {
    counts: new Map((current?.refs?.counts ?? []).map((c) => [c.entity, c.count])),
    total: current?.refs?.total ?? 0,
    loading: !!organizationId && !current,
    error: current?.error ?? null,
    refresh: useCallback(() => {
      setFetched(null);
      setReloadToken((n) => n + 1);
    }, []),
  };
}

/**
 * Reads one organization's reference counts imperatively, once.
 *
 * Needed only at the moment delete is pressed, where the answer decides between the confirmation
 * dialog and the refusal view; a subscription would already be too late.
 */
export async function fetchOrganizationReferences(
  organizationId: string,
): Promise<OrganizationReferences> {
  return apiClient.get<OrganizationReferences>(`/organizations/${organizationId}/references`);
}
