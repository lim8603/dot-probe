import { describe, expect, it } from 'vitest';

import { type components } from '../../api/types';
import { installChangeBody, orgChangeBody } from './swInstanceBody';

type SwInstance = components['schemas']['SwInstance'];

const discovered: SwInstance = {
  id: 'inst-1',
  artifact_id: 'art-1',
  agent_id: 'agent-key',
  agent_instance_id: null,
  host_name: 'robot-110',
  host_address: '10.0.0.110',
  host_kind: 'Robot',
  organization_id: 'org-a',
  organization_inherited: false,
  organization_name: 'A',
  source: 'Discovered',
  state: 'Running',
  restart_policy: 'on_failure',
  autostart: null,
  autostart_overridden: [],
  installed_at: '2026-09-01T00:00:00Z',
  last_seen_at: '2026-09-24T00:00:00Z',
  robot_instance_id: 'robot-1',
  equipment_id: null,
  created_at: '2026-09-01T00:00:00Z',
  updated_at: '2026-09-24T00:00:00Z',
  os: 'linux',
  package_hash: 'ab',
  package_id: 'pkg-1',
  package_name: 'probe-agent',
  release_id: 'rel-1',
  release_version: '1.0.0',
  target_device_type: 'robot_controller',
};

describe('orgChangeBody', () => {
  it('changes only the organization and carries every other column', () => {
    expect(orgChangeBody(discovered, 'org-b')).toEqual({
      artifact_id: 'art-1',
      host_name: 'robot-110',
      host_address: '10.0.0.110',
      host_kind: 'Robot',
      organization_id: 'org-b',
      agent_instance_id: null,
      source: 'Discovered',
      state: 'Running',
      installed_at: '2026-09-01T00:00:00Z',
      last_seen_at: '2026-09-24T00:00:00Z',
      robot_instance_id: 'robot-1',
      equipment_id: null,
    });
  });

  it('clears the organization with null', () => {
    expect(orgChangeBody(discovered, null).organization_id).toBeNull();
  });
});

describe('installChangeBody', () => {
  it('sends the addresses with the row, an empty one as null (derived from the host)', () => {
    const body = installChangeBody(discovered, 'org-a', {
      service_url: ' http://10.0.0.110:21099 ',
      console_url: '',
    });
    expect(body.service_url).toBe('http://10.0.0.110:21099');
    expect(body.console_url).toBeNull();
    expect(body.organization_id).toBe('org-a');
    expect(body.host_kind).toBe('Robot');
  });

  it('leaves the addresses out when they are not edited, so the server keeps them', () => {
    const body = installChangeBody(discovered, 'org-b', null);
    expect('service_url' in body).toBe(false);
    expect(body.organization_id).toBe('org-b');
  });

  it('sends no organization for a row that inherits its host agent organization', () => {
    const inheriting = { ...discovered, organization_inherited: true, agent_instance_id: 'agent-row' };
    expect(installChangeBody(inheriting, 'org-a', null).organization_id).toBeNull();
  });
});
