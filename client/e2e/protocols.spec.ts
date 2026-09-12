import { expect, test } from './fixtures';
import { apiToken, rowByName, selectTool, waitForNodeHitTestable } from './helpers';

/**
 * 규약 기준정보 실서버 E2E (ADR-063, TASK-174 ⑤).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 표준 템플릿 6행이 목록에 있고 읽기 전용(편집 버튼 없음) → 표준 템플릿을
 * 출발점으로 조직 규약 생성(다이얼로그는 이름·조직·매체·접점까지 — 만들면 상세 카드가
 * 열린다) → **상세 카드에서 단계 저작 + 저장 막대(버전 안내)** → 복제 → 조직 규약 삭제.
 * 표준 템플릿은 삭제할 수 없다(버튼 자체가 없다).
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

  // ── 템플릿에서 생성: 다이얼로그에는 격자가 없다(회신 A) — 만들면 상세 카드가 열린다 ──
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('규약 추가')).toBeVisible();
  await expect(dialog.getByText('만들면 상세 카드가 열립니다')).toBeVisible();
  await dialog.getByLabel('출발 템플릿').click();
  await page.getByRole('option', { name: '프로브 표준 이재 RF' }).click();
  await expect(dialog.locator('[data-protocol-stage]')).toHaveCount(0);
  await dialog.getByLabel('이름').fill(created);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: org }).click();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  // 상세 카드가 열렸다 — 목록 필터('프로브 표준')에 없는 행인데도. 카드는 **읽기**로 열리고
  // (TASK-177 S1) 템플릿의 11단계를 그대로 들고 있다.
  const locked = page.locator('[data-protocol-editor="readonly"]');
  await expect(locked).toBeVisible();
  await expect(locked.locator('[data-protocol-stage="10"]')).toBeVisible();
  await expect(page.getByText('라이브 0 · 초안 0')).toBeVisible();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  // 헤더 「편집」이 격자를 푼다 — 「편집 중」 칩 + 저장 막대(핀 없으니 제자리 안내 · 저장 비활성).
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  const authoring = page.locator('[data-protocol-editor="editable"]');
  await expect(authoring).toBeVisible();
  await expect(page.getByTestId('edit-toggle-note')).toHaveText('핀한 솔루션이 없어 v1 제자리에서 저장됩니다');
  await expect(page.getByTestId('edit-toggle-save')).toBeDisabled();
  // 최빈 실패 단계(2 · 설비 준비)의 타임아웃을 현장값으로 → 저장 → 카드가 읽기로 돌아온다.
  await authoring.locator('[data-protocol-stage="2"]').getByLabel('타임아웃(초)').fill('240');
  await expect(page.getByTestId('edit-toggle-save')).toBeEnabled();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  await expect(page.getByTestId('detail-editing')).toHaveCount(0);
  await expect(locked).toBeVisible();

  await page.getByPlaceholder('이름으로 검색…').fill(created);
  await expect(rowByName(page, created)).toBeVisible();
  await expect(rowByName(page, created)).toContainText('v1');
  // 방금 만든 행은 이미 선택돼 있다(같은 행을 또 누르면 토글로 닫힌다) — 목록에 나타나면
  // 목록 행(서버 최신)이 카드를 채우므로 저장된 240 이 격자에 보인다.
  await expect(page.locator('[data-protocol-editor="readonly"] [data-protocol-stage="2"]')).toContainText('240s');
  // 「버전」 탭 — 제자리 저장이라 v1 한 행(현재 · 발행자 admin · 출처 저장) · 최신 행엔 되돌리기 없음.
  await page.getByTestId('detail-tab-versions').click();
  const versions = page.getByRole('table', { name: '규약 버전' });
  await expect(versions.getByRole('columnheader', { name: '발행자' })).toBeVisible();
  await expect(versions.getByRole('columnheader', { name: '출처' })).toBeVisible();
  await expect(versions.locator('[data-version-row]')).toHaveCount(1);
  await expect(versions.getByText('현재')).toBeVisible();
  await expect(versions.getByText('admin')).toBeVisible();
  await expect(versions.getByText('저장', { exact: true })).toBeVisible();
  await expect(versions.getByRole('button', { name: '되돌리기' })).toHaveCount(0);
  await page.getByTestId('detail-tab-compose').click();
  // 참조가 없는 조직 규약 — 속성(이름 · 매체 · 접점 · 조직)도 카드 안에서 풀린다(S2) · 취소는 원복.
  await expect(page.getByTestId('protocol-references')).toContainText('참조하는 솔루션이 없습니다');
  await page.getByTestId('detail-edit').click();
  const nameInput = page.getByRole('textbox', { name: '이름', exact: true });
  await expect(nameInput).toHaveValue(created);
  await nameInput.fill(`${created}-x`);
  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  await expect(page.getByRole('heading', { name: created })).toBeVisible();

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
  // 월드팩은 승격 산출물(ADR-067) — 초안 시드는 배경만 있으면 된다.
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: solutionName, map_id: mapId, environment_profile: 'SIMULATION' },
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
  // 읽기 표(#195 C ⑨): 단계 11행 · 「편집」 → 전 단계 편집창. 최빈 실패 단계(2 · 설비 준비)만
  // 현장값으로 — 나머지는 규약 기본. 닫으면 읽기 표가 그 행만 강조하고 「오버라이드 1」을 센다.
  await expect(section.getByTestId('protocol-override-row')).toHaveCount(11);
  await section.getByRole('button', { name: '편집' }).click();
  const overrideDialog = page.getByRole('dialog');
  await overrideDialog.getByLabel('타임아웃(초) 2').fill('240');
  await expect(overrideDialog.getByRole('button', { name: '기본값' })).toHaveCount(1);
  await overrideDialog.getByRole('button', { name: '닫기' }).click();
  await expect(section.getByText('오버라이드 1')).toBeVisible();
  await expect(section.getByTestId('protocol-override-row').nth(2)).toContainText('240s');

  // 포트 통신 ID(RF) — 통신 ID 는 포트에 산다(ADR-061). 노드에 포트를 만들고 소유를
  // 이 설비로 정하면, 규약 매체가 RF 라 「통신 ID」 칸이 선다(정하기 전엔 칸 없음).
  await page.waitForTimeout(300);
  const nodeAt: [number, number] = [box.x + box.width * 0.25, box.y + box.height * 0.3];
  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  await page.mouse.click(...nodeAt);
  await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');
  await page.waitForTimeout(300);
  await selectTool(page, '포트', '노드를 클릭해 포트 추가, Esc 취소');
  await waitForNodeHitTestable(page, nodeAt);
  await page.mouse.click(...nodeAt);
  // 개체가 데려온 A1(접점 없음) + 방금 노드에 만든 물리 포트 = 2.
  await expect(page.getByTestId('ports-layer-count')).toHaveText('2');
  const commId = page.getByTestId('port-comm-id');
  await expect(commId).toHaveCount(0);
  await page.getByLabel('소유 설비').click();
  // 개체를 놓으면 그 개체의 포트(범용 컨베이어 = A1 하나)가 따라온다(ADR-066 Amendment 2) — 후보 행이 그 수를 든다.
  await page.getByRole('option', { name: `${unitName} · 포트 1개` }).click();
  await expect(commId).toBeVisible();
  await expect(page.getByText('RF 설비의 포트는 통신 ID 가 있어야 합니다')).toBeVisible();
  await commId.fill('STK02-A');
  await expect(page.getByText('RF 설비의 포트는 통신 ID 가 있어야 합니다')).toHaveCount(0);

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  const saved = await request.get(`/api/v1/solutions/${solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: {
      equipments: { id: string; direct_comm?: { protocol_id: string; timeout_overrides?: Record<string, number>; protocol_name?: string; protocol_medium?: string } }[];
      ports: { equip_id?: string; comm_id?: string }[];
    };
  };
  expect(doc.data.equipments).toHaveLength(1);
  const dc = doc.data.equipments[0].direct_comm;
  expect(dc?.timeout_overrides).toEqual({ '2': 240 });
  expect(dc?.protocol_name).toBe('프로브 표준 이재 RF');
  expect(dc?.protocol_medium).toBe('RF');
  // 개체 포트 참조(A1 · 접점 없음 · 통신 ID 는 개체 몫) + 물리 포트(RF 주소를 든다).
  expect(doc.data.ports).toHaveLength(2);
  expect(doc.data.ports.every((p) => p.equip_id === doc.data.equipments[0].id)).toBeTruthy();
  expect(doc.data.ports.find((p) => p.comm_id === 'STK02-A')).toBeTruthy();

  // 규약 쪽 참조: `GET /protocols/{id}/pins` 가 이 초안을 든다 — 핀은 아직 없다.
  const refsRes = await request.get(`/api/v1/protocols/${dc!.protocol_id}/pins`, auth);
  expect(refsRes.ok()).toBeTruthy();
  const refs = (await refsRes.json()) as { solution_id: string; lifecycle: string; version: number | null; placements: number }[];
  const mine = refs.find((r) => r.solution_id === solutionId);
  expect(mine).toMatchObject({ lifecycle: 'draft', version: null, placements: 1 });

  // 솔루션 상세(구성 탭): 초안은 점선 「예정」 칩 + 「승격 시 head 버전으로 핀합니다」(회신 B).
  await page.goto(`/solutions/${solutionId}`);
  const draftPins = page.locator('[data-protocol-pins="draft"]');
  await expect(draftPins).toContainText('프로브 표준 이재 RF');
  await expect(draftPins).toContainText('예정');
  await expect(draftPins).toContainText('승격 시 head 버전으로 핀합니다');

  // 규약 상세 「참조 솔루션」: 이 초안이 「예정」(점선) 으로 선다.
  await page.goto('/master/protocols');
  await page.getByPlaceholder('이름으로 검색…').fill('프로브 표준 이재 RF');
  await page.getByRole('gridcell', { name: '프로브 표준 이재 RF', exact: true }).click();
  const refRow = page.getByTestId('protocol-references').getByRole('row').filter({ hasText: solutionName });
  await expect(refRow).toBeVisible();
  await expect(refRow).toContainText('예정');
  await expect(refRow).toContainText('1대');
});
