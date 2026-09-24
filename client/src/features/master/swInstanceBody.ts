import { type components } from '../../api/types';

type SwInstance = components['schemas']['SwInstance'];
type UpsertSwInstance = components['schemas']['UpsertSwInstance'];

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
export function orgChangeBody(row: SwInstance, organizationId: string | null): UpsertSwInstance {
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
