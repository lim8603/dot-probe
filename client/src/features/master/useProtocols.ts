/**
 * Shared protocol (direct communication profile) types, vocabularies and catalog hooks (see ADR-063).
 *
 * The catalog is the standard templates (system-provided) plus one organization's protocols.
 * Another organization's protocols do not exist for a solution (the server rejects them with 422),
 * so they are never offered.
 */
import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';

export type Protocol = components['schemas']['Protocol'];
export type ProtocolReference = components['schemas']['ProtocolReference'];
export type ProtocolBody = components['schemas']['ProtocolBody'];
export type ProtocolStage = components['schemas']['Stage'];
export type ProtocolBranch = components['schemas']['Branch'];
export type ProtocolSignal = components['schemas']['Signal'];

export const PROTOCOL_MEDIA = ['IR', 'RF'] as const;
export const PROTOCOL_TEMPLATES = ['transfer', 'load', 'door', 'charger', 'custom'] as const;
export const SIGNAL_BEHAVIORS = ['LEVEL_HOLD', 'REQ', 'STATE_MIRROR', 'FAULT', 'DONT_CARE'] as const;

export const EMPTY_PROTOCOL_BODY: ProtocolBody = {
  signals: { robot_to_equipment: [], equipment_to_robot: [] },
  stages: [],
};

const cloneStages = (stages: ProtocolStage[]): ProtocolStage[] =>
  stages.map((st) => ({ ...st, expect: [...st.expect], output: [...st.output] }));

/**
 * Deep copy, so loading a template body into form state never touches the original.
 *
 * Branches are part of the body (see ADR-063). Leaving them out would silently drop a
 * bidirectional protocol's branches the moment it serves as a template: the save would erase a
 * value the form never showed.
 */
export function cloneBody(body: ProtocolBody): ProtocolBody {
  return {
    signals: {
      robot_to_equipment: body.signals.robot_to_equipment.map((s) => ({ ...s })),
      equipment_to_robot: body.signals.equipment_to_robot.map((s) => ({ ...s })),
    },
    stages: cloneStages(body.stages),
    ...(body.branches
      ? { branches: body.branches.map((b) => ({ ...b, when: [...b.when], stages: cloneStages(b.stages) })) }
      : {}),
  };
}

export interface ProtocolCatalog {
  protocols: Protocol[];
  loading: boolean;
}

/** Every protocol matching `filters`; a catalog missing a row is a choice the user never sees. */
export function fetchProtocols(filters: Record<string, string>): Promise<Protocol[]> {
  return fetchAllPages<Protocol>('/protocols', { filters });
}

/**
 * Standard templates plus the protocols of `organizationId`. Without an organization, only the
 * templates, which is all a solution without an organization may reference.
 */
export function useProtocolCatalog(organizationId: string | null | undefined): ProtocolCatalog {
  const key = organizationId ?? '';
  const [state, setState] = useState<{ protocols: Protocol[]; loadedFor: string | null }>({
    protocols: [],
    loadedFor: null,
  });

  useEffect(() => {
    let cancelled = false;
    const requests = [fetchProtocols({ is_system: 'true' })];
    if (key) requests.push(fetchProtocols({ organization_id: key }));
    void Promise.all(requests)
      .then((pages) => {
        if (cancelled) return;
        const seen = new Set<string>();
        const merged = pages.flat().filter((p) => {
          if (seen.has(p.id)) return false;
          seen.add(p.id);
          return true;
        });
        setState({ protocols: merged, loadedFor: key });
      })
      .catch(() => {
        if (!cancelled) setState((prev) => ({ ...prev, loadedFor: key }));
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  return { protocols: state.protocols, loading: state.loadedFor !== key };
}

export interface ProtocolReferences {
  references: ProtocolReference[];
  loading: boolean;
}

/**
 * `GET /protocols/{id}/pins`: solutions referencing this protocol, live ones first. Source of the
 * detail card's referencing-solutions table and of the save note on how many solutions pin the
 * head version. Empty without `protocolId`.
 */
export function useProtocolReferences(protocolId: string | null | undefined): ProtocolReferences {
  const key = protocolId ?? '';
  const [state, setState] = useState<{ references: ProtocolReference[]; loadedFor: string | null }>({
    references: [],
    loadedFor: '',
  });

  useEffect(() => {
    if (!key) return undefined;
    let cancelled = false;
    void apiClient
      .get<ProtocolReference[]>(`/protocols/${key}/pins`)
      .then((references) => {
        if (!cancelled) setState({ references, loadedFor: key });
      })
      .catch(() => {
        if (!cancelled) setState({ references: [], loadedFor: key });
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  // No key: empty list and no request. A new key hides the previous list.
  const current = key !== '' && state.loadedFor === key;
  return { references: current ? state.references : [], loading: key !== '' && !current };
}

/** Number of non-draft solutions pinning `head`; when non-zero, saving creates a new version. */
export function headPinnedBy(references: ProtocolReference[], head: number): number {
  return references.filter((r) => r.lifecycle !== 'draft' && r.version === head).length;
}
