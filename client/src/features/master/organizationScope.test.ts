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
  it('조직을 안 골랐으면 전부가 후보다', () => {
    expect(narrowByOrganization(rows, '')).toHaveLength(3);
  });

  it('다른 조직의 것만 걷고 라벨 없는 행은 남긴다', () => {
    expect(narrowByOrganization(rows, ORG_A).map((r) => r.id)).toEqual(['a1', 'none']);
  });

  it('이미 고른 값은 다른 조직이어도 목록에 남는다', () => {
    // 남기지 않으면 화면에서 사라진 값이 그대로 저장된다 — 라벨이 어긋나는 것
    // 자체는 오류가 아니므로(ADR-030 §95) 지우는 쪽이 더 나쁘다.
    expect(narrowByOrganization(rows, ORG_A, ['b1']).map((r) => r.id)).toEqual(['a1', 'b1', 'none']);
  });

  it('organization_id 칸이 아예 없는 행도 남는다', () => {
    expect(narrowByOrganization([{ id: 'x' }], ORG_A)).toHaveLength(1);
  });
});
