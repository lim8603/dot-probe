import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { apiToken } from './helpers';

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

/**
 * 이름 칸 아래 보조 줄(「표준 템플릿 · 방향」 — F10)이 함께 서므로 셀 전체 텍스트로는
 * 정확 일치가 안 된다 — 이름 요소 하나로 행을 고른다(공용 `rowByName` 의 규약 판).
 */
function rowByName(page: Page, name: string) {
  const cell = page.getByTestId('protocol-name').and(page.getByText(name, { exact: true }));
  return page.getByRole('row').filter({ has: cell });
}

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
  await rowByName(page, '프로브 표준 이재 RF').getByTestId('protocol-name').click();
  const detail = page.locator('[data-protocol-editor="readonly"]');
  await expect(detail).toBeVisible();
  // 11단계(0~10) · 설비→로봇 신호 7 — 계약 표 그대로. 판은 방향을 한 번에 하나 보인다(시안 2열 판).
  await expect(detail.locator('[data-protocol-stage="10"]')).toBeVisible();
  await expect(detail.locator('[data-protocol-signal="MAT"]')).toHaveCount(0);
  await detail.getByRole('button', { name: '설비 → 로봇' }).click();
  await expect(detail.locator('[data-protocol-signal="MAT"]')).toBeVisible();
  await expect(detail.locator('[data-protocol-bit="MAT"]')).toContainText('b4');
  // 표준 템플릿은 복제만 — 「편집」은 잠기고 사유 툴팁이 선다(F11). 삭제는 목록 행 끝 휴지통 하나이고(icon-map §19),
  // 표준 템플릿 행은 그 휴지통이 **보이되 꺼져** 있다(자리를 비우지 않는다 — 🧭 6차 8).
  await expect(page.locator('[data-protocol-action="clone"]')).toBeVisible();
  await expect(page.getByTestId('detail-edit-locked')).toBeVisible();
  await expect(page.getByTestId('detail-edit')).toHaveCount(0);
  const systemTrash = rowByName(page, '프로브 표준 이재 RF').getByRole('button', { name: '삭제' });
  await expect(systemTrash).toBeVisible();
  await expect(systemTrash).toBeDisabled();
  // 꺼진 버튼은 왜 꺼졌는지 말해야 한다 — 사유는 이 화면의 낱말로 든다(🧭 2026-09-20).
  // 비활성 버튼에는 이벤트가 없어 툴팁을 `span` 이 감싸므로 hover 대상은 그 부모다.
  await systemTrash.locator('xpath=..').hover();
  await expect(page.getByRole('tooltip')).toHaveText('표준 템플릿은 지울 수 없습니다');

  // ── 템플릿에서 생성: 다이얼로그에는 격자가 없다(회신 A) — 만들면 상세 카드가 열린다 ──
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('규약 추가')).toBeVisible();
  await dialog.getByLabel('출발 템플릿').click();
  await page.getByRole('option', { name: '프로브 표준 이재 RF' }).click();
  await expect(dialog.locator('[data-protocol-stage]')).toHaveCount(0);
  await dialog.getByLabel('이름').fill(created);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: org }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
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
  await authoring.locator('[data-protocol-stage="2"]').getByLabel('타임아웃').fill('240');
  await expect(page.getByTestId('edit-toggle-save')).toBeEnabled();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  await expect(page.getByTestId('detail-editing')).toHaveCount(0);
  await expect(locked).toBeVisible();

  await page.getByPlaceholder('이름으로 검색…').fill(created);
  await expect(rowByName(page, created)).toBeVisible();
  await expect(rowByName(page, created)).toContainText('v1');
  // 참조 칸은 맨 숫자가 아니라 단위를 든다 — 0 은 「없음」(🧭 2026-09-20).
  await expect(rowByName(page, created)).toContainText('없음');
  // 방금 만든 행은 이미 선택돼 있다(같은 행을 또 누르면 토글로 닫힌다) — 목록에 나타나면
  // 목록 행(서버 최신)이 카드를 채우므로 저장된 240 이 격자에 보인다.
  await expect(page.locator('[data-protocol-editor="readonly"] [data-protocol-stage="2"]')).toContainText('240 s');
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
  // 참조 = 셋째 탭(디자인 답 3).
  await page.getByTestId('detail-tab-references').click();
  await expect(page.getByTestId('protocol-references')).toContainText('참조하는 솔루션이 없습니다');
  await page.getByTestId('detail-tab-compose').click();
  // 참조가 없는 조직 규약 — 속성(이름 · 매체 · 접점 · 조직)도 카드 안에서 풀린다(S2) · 취소는 원복.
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
  await rowByName(page, cloned).getByRole('button', { name: '삭제' }).click();
  await dialog.getByRole('button', { name: '삭제' }).click();
  await expect(dialog).toBeHidden();
  await expect(rowByName(page, cloned)).toHaveCount(0);
});

/**
 * 양방향 규약 (ADR-063 Amendment 1 결정 13 · 0061) — 로봇이 먼저 말을 걸고, 어느 갈래로
 * 가는지는 설비의 대답이 정한다. 화면이 볼 것 둘: ① 공통 열림 뒤로 갈래마다 격자가 서고
 * ② **템플릿으로 삼아 만들 때 갈래가 따라온다**. ②가 이 테스트의 이유다 — 폼이 못 보는
 * 값을 저장이 날리면 양방향 규약은 만들어지는 순간 한쪽 갈래를 잃는다.
 */
test('양방향 규약 — 공통 열림 + 갈래 격자 · 템플릿에서 만들면 갈래가 따라온다', async ({
  page,
  request,
  cleanup,
}) => {
  const org = 'e2e-bidir-org';
  const created = 'e2e-양방향 규약';
  cleanup.track('protocols', created);
  cleanup.track('organizations', org);
  await cleanup.reclaim();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  expect((await request.post('/api/v1/organizations', { ...auth, data: { name: org } })).ok()).toBeTruthy();

  const dialog = page.getByRole('dialog');
  await page.goto('/master/protocols');
  await page.getByPlaceholder('이름으로 검색…').fill('양방향');
  await rowByName(page, '프로브 표준 양방향 RF').getByTestId('protocol-name').click();

  // 방향 · 출발 템플릿이 낱말로 선다 — 원문 `bidirectional` 이 새어 나오지 않는다.
  await expect(page.getByText('양방향', { exact: true }).first()).toBeVisible();
  // 공통 열림 뒤로 갈래 둘, 각 갈래에 조건과 격자.
  await expect(page.getByText('공통 열림')).toBeVisible();
  await expect(page.getByText(/^갈래 · /)).toHaveCount(2);
  await expect(page.getByText(/^조건 · 설비가 세우는 신호 /).first()).toBeVisible();

  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByLabel('출발 템플릿').click();
  await page.getByRole('option', { name: '프로브 표준 양방향 RF' }).click();
  await dialog.getByLabel('이름').fill(created);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: org }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  const list = (await (
    await request.get(`/api/v1/protocols?filter[name]=${encodeURIComponent(created)}`, auth)
  ).json()) as {
    items: Array<{
      template: string;
      direction: string | null;
      body: { stages: unknown[]; branches?: Array<{ key: string; when: string[]; stages: unknown[] }> };
    }>;
  };
  const made = list.items[0];
  expect(made.template).toBe('bidirectional');
  expect(made.direction).toBe('both');
  expect(made.body.branches?.map((b) => b.key).sort()).toEqual(['load', 'transfer']);
  // 갈래의 단계가 빈 채로 따라오면 규약은 성립하지 않는다.
  expect(made.body.branches?.every((b) => b.stages.length > 0 && b.when.length > 0)).toBe(true);
});


/**
 * 개체 포트의 규약 → 배치가 읽는다 → 솔루션 상세 「규약 핀」 행
 * (ADR-063 Amendment 1 결정 8·9 · 결정 6).
 *
 * 규약의 주인은 **설비 개체의 포트**다. 배치는 참조를 읽기만 하고 저장하지 않으며,
 * GET 이 규약의 사실(이름 · 매체)을 채워 준다. 편집기에서는 그 매체가 RF 일 때
 * 통신 ID 칸이 서고, 비어 있으면 경고가 뜬다 — 값은 개체가 든다. 초안의 매니페스트는
 * 그 참조를 "승격 시 핀할 규약"으로 보여 준다.
 *
 * 설비 기준정보의 규약 칸은 `equipments.spec` 이 본다 — 여기서는 개체를 API 로 세우고
 * 편집기가 읽는 쪽만 본다.
 */
test('개체 포트의 규약 → 편집기가 읽는다 → 저장 → 솔루션 상세 규약 핀 행', async ({ page, request, cleanup }) => {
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
  const protoRes = await request.get(
    '/api/v1/protocols?filter[is_system]=true&filter[template]=transfer&filter[medium]=RF',
    auth,
  );
  const protocolId = ((await protoRes.json()) as { items: { id: string }[] }).items[0].id;

  // 개체의 포트 A1 이 규약을 든다 — 통신 ID 는 아직 없다(현장 결선 전).
  const unitPort = (commId?: string) => ({
    name: unitName,
    type_id: typeId,
    ports: [
      {
        id: 'A1',
        ...(commId ? { comm_id: commId } : {}),
        direct_comm: { protocol_id: protocolId, timeout_overrides: { '2': 240 } },
      },
    ],
  });
  const unitRes = await request.post('/api/v1/equipments', { ...auth, data: unitPort() });
  expect(unitRes.ok(), `unit seed (${unitRes.status()})`).toBeTruthy();
  const unitId = ((await unitRes.json()) as { id: string }).id;

  // 편집기: 개체를 놓으면 그 개체의 포트가 따라오고, 규약도 함께 읽힌다.
  await page.goto(`/solutions/${solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;
  // 배치 탭(열 때 첫 탭)에서 개체를 고른 뒤 도면을 누르면 그 자리에 놓인다(TASK-178 S2).
  const unitRow = page.getByTestId('equipment-picker-row').filter({ hasText: unitName });
  await expect(unitRow).toBeEnabled();
  await unitRow.click();
  await expect(page.getByText('도면을 눌러 고른 개체를 놓습니다, Esc 취소')).toBeVisible();
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.6);
  // 놓은 클릭의 OL `singleclick` 은 250ms 뒤에 떨어진다 — 놓는 순간 도구가 「선택」으로 돌아와
  // 있으므로, 그 사이 다른 것을 고르면 늦은 클릭이 선택을 방금 놓은 설비로 되돌린다(#199 실측 ·
  // 사람은 못 내는 속도 · layout-editor 설비 테스트와 같은 대기).
  await page.waitForTimeout(300);
  await expect(page.getByTestId('equipments-layer-count')).toHaveText('1');
  await expect(page.getByTestId('ports-layer-count')).toHaveText('1');
  // 설비 카드의 「규약」 절은 은퇴했다 — 고치는 곳은 설비 기준정보다.
  await expect(page.locator('[data-equipment-protocol]')).toHaveCount(0);

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  const saved = await request.get(`/api/v1/solutions/${solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: {
      equipments: { id: string }[];
      ports: {
        id: string;
        equip_id?: string;
        equipment_port_id?: string;
        comm_id?: string;
        direct_comm?: { protocol_id: string; timeout_overrides?: Record<string, number>; protocol_name?: string; protocol_medium?: string };
      }[];
    };
  };
  expect(doc.data.equipments).toHaveLength(1);
  expect(doc.data.ports).toHaveLength(1);
  const placedPort = doc.data.ports[0];
  expect(placedPort.equipment_port_id).toBe('A1');
  expect(placedPort.direct_comm?.protocol_id).toBe(protocolId);
  expect(placedPort.direct_comm?.timeout_overrides).toEqual({ '2': 240 });
  expect(placedPort.direct_comm?.protocol_name).toBe('프로브 표준 이재 RF');
  expect(placedPort.direct_comm?.protocol_medium).toBe('RF');

  // 설비 카드의 포트 행에서 그 포트를 고르면 개체 포트 카드가 선다 — 개체의 값은
  // 읽기 행이고, 통신 ID 는 아직 비어 있다(현장 결선 전).
  await page.getByTestId('equipment-unit-ports').getByRole('button').first().click();
  await expect(page.getByTestId('port-unit-card')).toContainText('A1');
  // 규약 매체(RF)에 맞춘 읽기 표시와 경고는 시안 회신 뒤(TASK-182 S5) — 지금 확인하는
  // 것은 값이 개체에서 온다는 계약이다. 승격이 통신 ID 없는 RF 포트를 막는 것은
  // 서버 통합 테스트가 덮는다(결정 10).
  const commIdRow = page.getByTestId('port-card');
  await expect(commIdRow).toContainText('통신 ID');

  // 통신 ID 는 개체가 든다 — 기준정보에서 채우면 배치가 그것을 읽는다(화면은 S5).
  const filled = await request.put(`/api/v1/equipments/${unitId}`, { ...auth, data: unitPort('STK02-A') });
  expect(filled.ok(), `unit comm id (${filled.status()})`).toBeTruthy();
  const reread = await request.get(`/api/v1/solutions/${solutionId}/overlay`, auth);
  const after = (await reread.json()) as { data: { ports: { comm_id?: string }[] } };
  expect(after.data.ports[0].comm_id).toBe('STK02-A');
  await page.reload();
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();

  // 규약 쪽 참조: `GET /protocols/{id}/pins` 가 이 초안을 든다 — 핀은 아직 없다.
  const refsRes = await request.get(`/api/v1/protocols/${protocolId}/pins`, auth);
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
  await rowByName(page, '프로브 표준 이재 RF').getByTestId('protocol-name').click();
  // 목록의 참조 칸도 그 초안을 센다(뷰의 `total` 은 draft 를 든다) — 0 이 아니면
  // 단위를 붙여 말한다. 다른 스펙이 남긴 초안이 더 있을 수 있어 수는 묶지 않는다.
  await expect(rowByName(page, '프로브 표준 이재 RF')).toContainText(/\d+곳/);

  await page.getByTestId('detail-tab-references').click();
  const refRow = page.getByTestId('protocol-references').getByRole('row').filter({ hasText: solutionName });
  await expect(refRow).toBeVisible();
  await expect(refRow).toContainText('예정');
  await expect(refRow).toContainText('1대');
});
