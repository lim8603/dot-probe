import { describe, expect, it } from 'vitest';

import { narrowByOrganization } from './organizationScope';

const ORG_A = 'org-a';
const ORG_B = 'org-b';

const rows = [
  { id: 'a1', organization_id: ORG_A },
  { id: 'b1', organization_id: ORG_B },
  { id: 'none', organization_id: null },
];

describe('narrowByOrganization', () => {
  it('offers every row when no organization is chosen', () => {
    expect(narrowByOrganization(rows, '')).toHaveLength(3);
  });

  it('removes only other organizations and keeps unlabelled rows', () => {
    expect(narrowByOrganization(rows, ORG_A).map((r) => r.id)).toEqual(['a1', 'none']);
  });

  it('keeps already chosen values from another organization', () => {
    // Without this, a value that vanished from the screen would still be saved. Mismatched labels are
    // not an error in themselves (ADR-030), so removing the value is the worse outcome.
    expect(narrowByOrganization(rows, ORG_A, ['b1']).map((r) => r.id)).toEqual(['a1', 'b1', 'none']);
  });

  it('keeps rows without an organization_id field', () => {
    expect(narrowByOrganization([{ id: 'x' }], ORG_A)).toHaveLength(1);
  });
});
