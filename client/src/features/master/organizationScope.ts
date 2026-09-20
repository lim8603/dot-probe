/**
 * 고른 조직으로 폼의 후보를 좁힌다 (ADR-030 §95 — *"어떤 쿼리도 조직으로 행을 숨기지
 * 않는다. **필터는 사용자가 거는 것이다.**"*).
 *
 * 그래서 좁히는 자리는 서버가 아니라 폼이고, 좁히는 근거는 **사람이 방금 고른 조직**
 * 이다. 걷는 것은 다른 조직의 것뿐이며 셋은 남긴다:
 *
 * 1. **조직 라벨이 없는 행** — 라벨이 없다는 것은 어느 조직에도 배타적이지 않다는
 *    뜻이다. 그것까지 걷으면 아직 라벨을 달지 않은 현장에서 후보가 통째로 비고,
 *    사람은 고를 것이 없다는 말만 듣는다.
 * 2. **조직을 아직 안 골랐을 때의 전부.**
 * 3. **이미 고른 값**(`keepIds`) — 조직을 나중에 바꿨다고 사람이 이미 고른 값을
 *    목록에서 없애면, 화면에 보이지 않는 값이 그대로 저장된다. 라벨이 서로 어긋나는
 *    것 자체는 오류가 아니다(ADR-030 §95 · `solutions.organization_id` 주석 —
 *    각자가 자기 개체에 붙은 자기 라벨이고, 일치를 요구하는 규칙은 없다).
 */
export function narrowByOrganization<T extends { id: string; organization_id?: string | null }>(
  items: T[],
  organizationId: string | null | undefined,
  keepIds: readonly string[] = [],
): T[] {
  if (!organizationId) return items;
  return items.filter(
    (item) =>
      !item.organization_id || item.organization_id === organizationId || keepIds.includes(item.id),
  );
}
