import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';

/**
 * 규약 기준정보 실서버 E2E (ADR-063, TASK-174 ⑤).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 표준 템플릿 6행이 목록에 있고 읽기 전용(편집 버튼 없음) → 표준 템플릿을
 * 출발점으로 조직 규약 생성(단계 격자가 11단계로 채워진다) → 선택 시 상세 격자 →
 * 복제 → 조직 규약 삭제. 표준 템플릿은 삭제할 수 없다(버튼 자체가 없다).
 *
 * 성공 판정은 토스트 대신 다이얼로그 닫힘 + 행 등장/소멸로 한다.
 */

test('규약 마스터-디테일 — 표준 템플릿 읽기 전용 · 템플릿에서 생성 · 복제 · 삭제', async ({ page, request, cleanup }) => {
  const org = 'e2e-protocol-org';
  const created = 'e2e-이재 규약';
  const cloned = 'e2e-이재 규약 IR';
  // 규약은 조직이 소유한다 — 조직보다 먼저 치워진다(fixtures `order`).
  cleanup.track('protocols', created);
  cleanup.track('protocols', cloned);
  cleanup.track('organizations', org);
  await cleanup.reclaim();

  // 소유 조직 하나 — 조직 화면은 이 spec 의 관심사가 아니라 API 로 만든다.
  const token = await apiToken(request);
  const orgRes = await request.post('/api/v1/organizations', {
    headers: { Authorization: `Bearer ${token}` },
    data: { name: org },
  });
  expect(orgRes.ok()).toBeTruthy();
  const dialog = page.getByRole('dialog');

  await page.goto('/master/protocols');
  await expect(page.getByRole('heading', { name: '규약', exact: true })).toBeVisible();

  // ── 표준 템플릿: 시드 6행, 읽기 전용 ──────────────────────────────────
  await page.getByPlaceholder('이름으로 검색…').fill('프로브 표준');
  await expect(rowByName(page, '프로브 표준 이재 RF')).toBeVisible();
  await expect(rowByName(page, '프로브 표준 적재 IR')).toBeVisible();
  await expect(rowByName(page, '프로브 표준 충전기')).toBeVisible();
  await page.getByRole('gridcell', { name: '프로브 표준 이재 RF', exact: true }).click();
  const detail = page.locator('[data-protocol-editor="readonly"]');
  await expect(detail).toBeVisible();
  // 11단계(0~10) · 설비→로봇 신호 7 — 계약 표 그대로.
  await expect(detail.locator('[data-protocol-stage="10"]')).toBeVisible();
  await expect(detail.locator('[data-protocol-signal="MAT"]')).toBeVisible();
  // 표준 템플릿에는 편집·삭제가 없다 — 복제만.
  await expect(page.locator('[data-protocol-action="clone"]')).toBeVisible();
  await expect(page.locator('[data-protocol-action="delete"]')).toHaveCount(0);

  // ── 템플릿에서 생성: 출발 템플릿을 고르면 격자가 채워진다 ───────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('규약 추가')).toBeVisible();
  await dialog.getByLabel('출발 템플릿').click();
  await page.getByRole('option', { name: '프로브 표준 이재 RF' }).click();
  await expect(dialog.locator('[data-protocol-stage="10"]')).toBeVisible();
  await dialog.getByLabel('이름').fill(created);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: org }).click();
  // 최빈 실패 단계(2 · 설비 준비)의 타임아웃을 현장값으로.
  await dialog.locator('[data-protocol-stage="2"]').getByLabel('타임아웃(초)').fill('240');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(created);
  await expect(rowByName(page, created)).toBeVisible();
  await page.getByRole('gridcell', { name: created, exact: true }).click();
  await expect(page.locator('[data-protocol-editor="readonly"] [data-protocol-stage="2"]')).toContainText('240s');

  // ── 복제 (매체를 IR 로) ────────────────────────────────────────────────
  await page.locator('[data-protocol-action="clone"]').click();
  await expect(dialog.getByText(`규약 복제 — ${created}`)).toBeVisible();
  await dialog.getByLabel('새 이름').fill(cloned);
  await dialog.getByLabel('매체').click();
  await page.getByRole('option', { name: 'IR' }).click();
  await dialog.getByRole('button', { name: '복제' }).click();
  await expect(dialog).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(cloned);
  await expect(rowByName(page, cloned)).toBeVisible();

  // ── 삭제 (참조 없음 → 204) ─────────────────────────────────────────────
  await page.getByRole('gridcell', { name: cloned, exact: true }).click();
  await page.locator('[data-protocol-action="delete"]').click();
  await dialog.getByRole('button', { name: '삭제' }).click();
  await expect(dialog).toBeHidden();
  await expect(rowByName(page, cloned)).toHaveCount(0);
});

/**
 * 편집기 설비 카드 「규약」 절 + 솔루션 상세 「규약 핀」 행 (ADR-063 결정 5·6).
 * 배치는 규약을 **참조**만 한다 — 고른 규약과 타임아웃 오버라이드가 오버레이에
 * 저장되고, GET 이 규약의 사실(이름·매체)을 채워 준다. 초안의 매니페스트는
 * "승격 시 핀할 규약"으로 그 참조를 보여 준다.
 */
test('편집기 설비 카드 규약 참조 → 저장 → 서버 반영 → 솔루션 상세 규약 핀 행', async ({ page, request, cleanup }) => {
  const mapName = 'e2e-protocol-bg';
  const solutionName = 'e2e-protocol-sol';
  const unitName = 'e2e-protocol-unit';
  cleanup.track('solutions', solutionName);
  cleanup.track('equipments', unitName);
  cleanup.track('maps', mapName);
  await cleanup.reclaim();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name: mapName } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const mapId = ((await mapRes.json()) as { id: string }).id;
  const packRes = await request.post(`/api/v1/maps/${mapId}/world-packs`, {
    ...auth,
    data: { world_ir: { version: '1.0', layers: {} } },
  });
  expect(packRes.ok(), `pack seed (${packRes.status()})`).toBeTruthy();
  const hash = ((await packRes.json()) as { world_pack_hash: string }).world_pack_hash;
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: solutionName, map_id: mapId, world_pack_hash: hash, environment_profile: 'SIMULATION' },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const solutionId = ((await solRes.json()) as { id: string }).id;
  const typeRes = await request.get('/api/v1/equipment-types?filter[kind]=Conveyor&filter[is_system]=true', auth);
  const typeId = ((await typeRes.json()) as { items: { id: string }[] }).items[0].id;
  const unitRes = await request.post('/api/v1/equipments', { ...auth, data: { name: unitName, type_id: typeId } });
  expect(unitRes.ok(), `unit seed (${unitRes.status()})`).toBeTruthy();

  // 편집기: 설비를 놓고(기준정보 개체를 고른다) 카드에서 규약을 참조한다.
  await page.goto(`/solutions/${solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;
  await page.getByRole('button', { name: '설비', exact: true }).click();
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.6);
  const unitRow = page.getByTestId('equipment-picker-row').filter({ hasText: unitName });
  await expect(unitRow).toBeEnabled();
  await unitRow.click();
  await expect(page.getByTestId('equipments-layer-count')).toHaveText('1');

  const section = page.locator('[data-equipment-protocol]');
  await expect(section).toBeVisible();
  await section.getByRole('combobox').click();
  await page.getByRole('option', { name: /프로브 표준 이재 RF/ }).click();
  await expect(section.getByText('11단계')).toBeVisible();
  // 최빈 실패 단계(2 · 설비 준비)만 현장값으로 — 나머지는 규약 기본.
  await section.getByLabel('타임아웃(초) 2').fill('240');
  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  const saved = await request.get(`/api/v1/solutions/${solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: { equipments: { direct_comm?: { protocol_id: string; timeout_overrides?: Record<string, number>; protocol_name?: string; protocol_medium?: string } }[] };
  };
  expect(doc.data.equipments).toHaveLength(1);
  const dc = doc.data.equipments[0].direct_comm;
  expect(dc?.timeout_overrides).toEqual({ '2': 240 });
  expect(dc?.protocol_name).toBe('프로브 표준 이재 RF');
  expect(dc?.protocol_medium).toBe('RF');

  // 솔루션 상세(구성 탭): 초안은 "승격 시 핀할 규약"으로 참조를 보여 준다.
  await page.goto(`/solutions/${solutionId}`);
  await expect(page.locator('[data-protocol-pins="draft"]')).toContainText('프로브 표준 이재 RF');
});
