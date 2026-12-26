import type { EveryField } from '../../api/everyField';
import { type components } from '../../api/types';

type SwInstance = components['schemas']['SwInstance'];
type UpsertSwInstance = components['schemas']['UpsertSwInstance'];

/** The fields the server keeps as they are when a `PUT /sw-instances/{id}` leaves them out. */
export type KeptInstallFields = 'service_url' | 'console_url';
export type InstallBody = EveryField<UpsertSwInstance, KeptInstallFields>;

/**
 * The `PUT /sw-instances/{id}` body that changes only the organization of `row`.
 *
 * PUT replaces the whole row, and the server fills an omitted `source` / `state` with
 * `Manual` / `Unknown` and an omitted optional field with `null`. Every other column is
 * therefore carried over from the row, or saving an organization would erase the host
 * kind, the machine binding, the observed state and a discovered row's origin.
 *
 * `row.organization_id` is the view's effective value, which on an inheriting row comes
 * from the agent row; only non-inherited rows take this edit, so it is the row's own.
 */
export function orgChangeBody(row: SwInstance, organizationId: string | null): InstallBody {
  return {
    artifact_id: row.artifact_id,
    host_name: row.host_name,
    host_address: row.host_address ?? null,
    host_kind: row.host_kind ?? null,
    organization_id: organizationId,
    agent_instance_id: row.agent_instance_id ?? null,
    source: row.source,
    state: row.state,
    installed_at: row.installed_at ?? null,
    last_seen_at: row.last_seen_at ?? null,
    robot_instance_id: row.robot_instance_id ?? null,
    equipment_id: row.equipment_id ?? null,
  };
}

/** The address overrides an install is reached at; empty = derived from its host. */
export interface InstallAddresses {
  service_url: string;
  console_url: string;
}

/**
 * The `PUT /sw-instances/{id}` body that sets `row`'s organization to `organizationId` (the
 * row's own keeps it) and, when given, its two address overrides, in one request so neither
 * change overwrites the other. An inheriting row sends no organization: it carries none of its
 * own. See ADR-082.
 */
export function installChangeBody(
  row: SwInstance,
  organizationId: string | null,
  addresses: InstallAddresses | null,
): InstallBody {
  const body = orgChangeBody(row, row.organization_inherited ? null : organizationId);
  if (!addresses) return body;
  return {
    ...body,
    service_url: addresses.service_url.trim() || null,
    console_url: addresses.console_url.trim() || null,
  };
}
