import type { APIRequestContext } from '@playwright/test';
import { apiToken, rowByName } from './helpers';
import { SEED } from './seed-data';
import { createRelease, createSeries, serverUsesFixtureKey } from './software';
import { publishBackgroundVersion } from './background';
import { expect, test } from './fixtures';

/**
 * 솔루션 라이프사이클 실서버 E2E (TASK-058E).
 * 전제/헬퍼 = ./helpers.ts, 뒷정리 = ./fixtures.ts (#113).
 * 배경(레이아웃)·월드팩은 UI 가 아직 없어 API 로 시드한다.
 *
 * 커버 흐름: 생성(배경 핀) → 상세(J5 탭) → Promotion Gate(J6) 승격 → Live →
 * 복사(clone) → 복사본 승격 = 라이브 스위칭(원본 Retired, ADR-022 단일 라이브)
 * → 이력 탭 승격 기록 → 정합 깨진 솔루션의 게이트 실패 + 강제 승인 경로.
 *
 * 정리 노트: 승격된 라이브 솔루션은 **공개 API 로 삭제할 수 없다**(단일 라이브
 * 보호). 이 spec 이 실행마다 라이브 1건 + 그것이 핀한 배경 1건을 개발 DB 에
 * 남겨 왔고(#109 시점 솔루션 43건), 그래서 `cleanup` 픽스처의 강제 삭제 경로가
 * 필요하다 — 제품 규칙은 그대로 두고 테스트만 뒷문으로 치운다.
 */

/** 승격 가능한 최소 레이아웃 — 존 하나 + 노드 하나. S1 게이트(TASK-165)는 로봇마다 설 노드를 요구한다. */
const PROMOTABLE_OVERLAY = {
  zones: [{ id: 'z1', name: 'work-area', taxonomy: 'work', polygon: [[0, 0], [1, 0], [1, 1]] }],
  nodes: [{ id: 'N1', position: { x: 0, y: 0, theta: 0 } }],
};

/** 시드 데모 로봇 한 대를 배정한다 — S1 게이트는 로봇 0대를 막는다(`robots_assigned`). */
async function assignSeedRobot(
  request: APIRequestContext,
  auth: { headers: Record<string, string> },
  solutionId: string,
) {
  const units = (await (
    await request.get(
      `/api/v1/robot-instances?filter[serial_number]=${encodeURIComponent(SEED.robotSerial)}`,
      auth,
    )
  ).json()) as { items: Array<{ id: string; model_id: string }> };
  expect(units.items.length, 'seed demo robot').toBe(1);
  const res = await request.put(`/api/v1/solutions/${solutionId}/robot-assignments`, {
    ...auth,
    data: { robot_assignments: [{ model_id: units.items[0].model_id, instances: [units.items[0].id] }] },
  });
  expect(res.ok(), `roster (${res.status()})`).toBeTruthy();
}

test('솔루션 생성→승격→클론→라이브 스위칭 + 이력', async ({ page, request, cleanup }) => {
  const mapName = 'e2e-sol-bg';
  const solName = 'e2e-sol';
  const cloneName = `${solName} (복사)`;
  // 라이브가 될 복사본이 이 spec 의 잔재 본체다. 배경은 솔루션이 사라진 뒤에야
  // 지워지므로 순서는 픽스처가 정한다(solutions → maps).
  const orgName = 'e2e-sol-org';
  const wiName = 'e2e-sol-wi';
  const swName = 'e2e-sol-sw';
  cleanup.track('work-instructions', wiName);
  cleanup.track('solutions', solName);
  cleanup.track('solutions', cloneName);
  // 솔루션 뒤에 등재한다 — 픽스처는 **등재 순서대로** 치우고, 계열을 먼저 지우면
  // 그 판을 핀한 솔루션이 남은 채 원장이 갈린다.
  cleanup.track('sw-packages', swName);
  cleanup.track('maps', mapName);
  cleanup.track('organizations', orgName);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();

  // ── API 시드: 조직 + 배경 + 월드팩 ────────────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const orgRes = await request.post('/api/v1/organizations', { ...auth, data: { name: orgName } });
  expect(orgRes.ok(), `org seed (${orgRes.status()})`).toBeTruthy();
  const org = (await orgRes.json()) as { id: string };
  // 선언 후보 — 시드 작업지시서를 쓰면 이 spec 의 승격이 그것을 핀해 버려서 다른
  // spec 의 편집이 v2 로 갈린다. 이 spec 이 제 것을 만들고 제가 치운다.
  // SW 핀 (B47) — 계열 하나에 판 둘. 등록은 Developer 자리라 시드가 토큰을 갈아
  // 끼운다(화면 조작은 admin 세션 그대로). 서버가 픽스처 OTA 키로 떠 있지 않으면
  // 업로드가 422 이므로 그 단언만 건너뛴다 — spec 전체를 skip 하지 않는다.
  const swReady = await serverUsesFixtureKey(request);
  if (swReady) {
    const seriesId = await createSeries(request, swName, org.id);
    // 두 판 — 승격이 고르는 것은 **등록 시각 기준 최신**이다(0031: 문자열 정렬은
    // `1.10.0 < 1.9.0` 이라 거짓말을 한다).
    await createRelease(request, seriesId, '1.0.0');
    await createRelease(request, seriesId, '1.1.0');
  }

  const wiRes = await request.post('/api/v1/work-instructions', {
    ...auth,
    data: {
      name: wiName,
      organization_id: org.id,
      steps: [{ step_type: 'Move', parameters: { to: 'dock-1' } }],
    },
  });
  expect(wiRes.ok(), `work instruction seed (${wiRes.status()})`).toBeTruthy();
  const mapRes = await request.post('/api/v1/maps', {
    ...auth,
    data: { name: mapName },
  });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };
  // 승격 게이트 (a) 는 핀된 배경 버전 위에서 월드 IR 을 조립한다(ADR-067) — 발행 버전 하나.
  await publishBackgroundVersion(request, auth, map.id);

  await page.goto('/solutions');
  await expect(page.getByRole('heading', { name: '솔루션 관리', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 생성: 배경 선택 → 그 배경의 월드팩(버전) 선택 ─────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('솔루션 추가')).toBeVisible();
  await dialog.getByLabel('이름').fill(solName);
  // 조직은 화면 규칙으로 필수다(마스터 1차 수정 시안).
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  // 고른 조직이 아래 후보를 좁힌다 (TASK-162 ⓐ). 좁힌 뒤에도 이 배경이 남는 것은
  // 조직 라벨을 안 달고 시드했기 때문이고, 시드 배경은 다른 조직 소속이라 빠진다.
  await expect(dialog.getByText('다른 조직')).toBeVisible();
  // MUI Select 는 숨은 input 이 라벨을 받아 getByLabel 로는 안 잡힌다 — combobox role 로 연다.
  await dialog.getByRole('combobox', { name: '배경', exact: true }).click();
  await expect(page.getByRole('option', { name: SEED.map })).toHaveCount(0);
  await page.getByRole('option', { name: mapName }).click();
  // 발행 버전이 있는 배경 — 버전 칸이 최신(v1)으로 채워진다(ADR-020 §4 초안부터 핀).
  // 월드팩 칸은 없다: 승격 산출물이지 고르는 것이 아니다(ADR-067).
  await expect(dialog.getByTestId('solution-map-version')).toBeEnabled();
  await expect(dialog.getByRole('combobox', { name: '배경 버전' })).toContainText('v1');
  await expect(dialog.getByRole('combobox', { name: '배경 버전(월드팩)' })).toHaveCount(0);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // ── 행 등장: 한 줄이 조직 · 배경 @ 버전 · 로봇 수를 든다 (TASK-178 S1) ──────
  await page.getByPlaceholder('이름으로 검색').fill(solName);
  const row = rowByName(page, solName);
  await expect(row).toBeVisible();
  await expect(row).toContainText(`${orgName} · 배경 ${mapName} @ v1 · 로봇 0대`);
  await expect(row.getByTestId('solution-update-available')).toHaveCount(0);

  // 배경에 새 버전이 발행되면 그 행이 「업데이트 가능」을 말한다 — 핀은 움직이지 않는다.
  await publishBackgroundVersion(request, auth, map.id, 1);
  await page.reload();
  await page.getByPlaceholder('이름으로 검색').fill(solName);
  await expect(row.getByTestId('solution-update-available')).toBeVisible();
  await expect(row).toContainText(`${mapName} @ v1`);

  // ── 행을 고르면 상세가 **같은 페이지 오른쪽**에 선다(주소가 선택을 든다) ────
  await page.getByRole('gridcell', { name: solName, exact: true }).click();
  const detail = page.getByTestId('solution-detail');
  await expect(detail.getByRole('heading', { name: solName })).toBeVisible();
  await expect(page.getByRole('heading', { name: '솔루션 관리', exact: true })).toBeVisible();
  await expect(page).toHaveURL(/\/solutions\/[0-9a-f-]{36}$/);
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('초안');
  // 배경 핀은 구성 탭 첫 행 한 자리다(머리의 핀 줄은 마스터 1차 수정으로 걷혔다).
  await expect(page.getByTestId('solution-background-pin')).toContainText(mapName);

  // 정의는 「편집」 토글로 카드 안에서 고치고 저장 막대가 한 번에 저장한다(규칙 13 · 14).
  await detail.getByTestId('detail-edit').click();
  await expect(detail.getByTestId('detail-editing')).toBeVisible();

  // SW 는 **계열**을 선언한다 — 판을 고르는 것은 승격이다 (B47 · ADR-020 §4).
  if (swReady) {
    const swPicker = page.getByTestId('solution-detail').getByPlaceholder('소프트웨어 선택');
    await swPicker.click();
    await page.getByRole('option', { name: swName }).click();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('solution-detail')).toContainText(
      '승격 시 각 계열의 최신 버전으로 핀합니다',
    );
  }

  // ── 선언 (TASK-162 ⓑ): 초안이 선언하고, 승격이 그것을 머리 버전으로 얼린다 ──
  const wiPicker = page.getByTestId('solution-work-instructions-editor');
  await wiPicker.getByRole('combobox').click();
  // 후보는 이 솔루션의 조직으로 좁는다 — 시드 작업양식은 다른 조직 소속이라 없다.
  await expect(page.getByRole('option', { name: SEED.jobTemplate })).toHaveCount(0);
  await page.getByRole('option', { name: wiName }).click();
  await page.keyboard.press('Escape');
  await expect(wiPicker).toContainText('승격 시 head 버전으로 핀합니다');

  // ── 운반물 선언 (TASK-165 S3): 버전이 없어 핀이 없다 — 라이브도 선언을 그대로 읽는다 ──
  const payloadPicker = page.getByTestId('solution-payloads-editor');
  await payloadPicker.getByRole('combobox').click();
  await page.getByRole('option', { name: SEED.payload }).click();
  await page.keyboard.press('Escape');
  await expect(payloadPicker).not.toContainText('승격 시 head 버전으로 핀합니다');
  await detail.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('솔루션을 저장했습니다')).toBeVisible();
  await expect(detail.getByTestId('edit-toggle-bar')).toHaveCount(0);

  // ── 승격 전 오버레이 시드 ────────────────────────────────────────────────
  // A3(#106) 이후 Layout Integrity 는 핀 팩뿐 아니라 **저장된 오버레이의 구조
  // 재검증**까지 요구한다 — 레이아웃이 비어 있는 솔루션은 라이브로 못 간다.
  // (이 규칙이 들어온 #106 은 E2E 를 돌리지 않아 여기서 #107 에 표면화됐다.)
  const solList = (await (
    await request.get(`/api/v1/solutions?filter[name]=${encodeURIComponent(solName)}`, auth)
  ).json()) as { items: Array<{ id: string }> };
  expect(solList.items.length).toBe(1);
  const overlayRes = await request.put(`/api/v1/solutions/${solList.items[0].id}/overlay`, {
    ...auth,
    // 봉투는 `{ data: {...} }` 다 (#106 에서 시드가 틀렸던 지점).
    data: { data: PROMOTABLE_OVERLAY },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();
  await assignSeedRobot(request, auth, solList.items[0].id);

  // ── 승격 게이트 = 상세 탭 (Master #198): 체크리스트 → 승격 실행 → Live ───
  //    머리에는 승격 버튼이 없다 — 같은 행위의 입구를 둘로 두지 않는다.
  await expect(page.getByRole('button', { name: '승격', exact: true })).toHaveCount(0);
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  const gatePanel = page.getByTestId('solution-gate-panel');
  await expect(gatePanel.getByText('검증 체크리스트')).toBeVisible();
  await expect(gatePanel.getByText('이 배경의 첫 라이브입니다')).toBeVisible();
  // 판정 전에는 체크리스트가 비어 있고, 그 사실을 글자로 말한다(색만으로 말하지 않기).
  await expect(page.getByTestId('gate-verdict-age')).toContainText('아직 판정한 적이 없습니다');
  await gatePanel.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('라이브');
  // 판정이 남았다 — 탭은 이제 방금 돌린 결과를 들고 있다.
  await expect(page.getByTestId('gate-verdict-age')).toContainText('방금 판정한 결과입니다');

  // 선언이 핀이 됐다: 라이브는 고를 칸이 아니라 얼린 `이름@v{n}` 을 읽는다.
  await page.getByRole('tab', { name: '구성' }).click();
  await expect(page.getByTestId('solution-work-instructions-pinned')).toContainText(`${wiName}@v1`);
  await expect(page.getByTestId('solution-payloads-pinned')).toContainText(SEED.payload);
  // SW 도 같다 — 계열 이름만 있던 자리에 **등록 시각 기준 최신 판**이 붙는다.
  if (swReady) {
    await expect(page.getByTestId('solution-sw-pinned')).toContainText(`${swName}@1.1.0`);
  }

  // ── 복사(clone): 새 Draft 상세로 이동, 배경 핀 유지 ──────────────────────
  // 행에도 같은 버튼이 서므로 상세 머리의 것을 고른다.
  await detail.getByRole('button', { name: '복사' }).click();
  await expect(detail.getByRole('heading', { name: cloneName })).toBeVisible();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('초안');
  await expect(page.getByTestId('solution-background-pin')).toContainText(mapName);

  // ── 복사본 승격 = 라이브 스위칭: 대체 안내 → 원본 Retired ────────────────
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  const clonePanel = page.getByTestId('solution-gate-panel');
  await expect(clonePanel.getByText(`현재 라이브: ${solName} → 전환됨`)).toBeVisible();
  await clonePanel.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('라이브');

  // 이력 탭: 승격 기록(감사 타임라인, 두 축 혼재 #092).
  await page.getByRole('tab', { name: '실행 이력' }).click();
  await expect(page.getByText('승격 (라이브 전환)')).toBeVisible();

  // 목록에서 원본 = Retired (ADR-022 단일 라이브 스위칭).
  await page.goto('/solutions');
  await page.getByPlaceholder('이름으로 검색').fill(solName);
  await expect(rowByName(page, solName).getByText('보관')).toBeVisible();

  // ── 정리: Retired 원본은 삭제 가능(라이브 복사본은 설계상 삭제 불가) ──────
  const listRes = await request.get(
    `/api/v1/solutions?filter[name]=${encodeURIComponent(solName)}`,
    auth,
  );
  const list = (await listRes.json()) as { items: Array<{ id: string; lifecycle: string }> };
  const retired = list.items.find((s) => s.lifecycle === 'retired');
  expect(retired).toBeTruthy();
  const delRes = await request.delete(`/api/v1/solutions/${retired!.id}`, auth);
  expect(delRes.status()).toBe(204);
});

test('게이트 실패 → 강제 승인 경로 (Layout Integrity)', async ({ page, request, cleanup }) => {
  const solName = 'e2e-force';
  // 이 테스트는 끝이 Live 다 — 공개 삭제 경로가 없어 매 실행 잔재가 확정이었다.
  cleanup.track('solutions', solName);
  cleanup.track('maps', 'e2e-force-a');
  cleanup.track('maps', 'e2e-force-b');
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();

  // 정합이 깨진 솔루션을 API 로 시드: **발행 버전이 없는 배경** 위의 솔루션 — 핀할
  // 버전이 없으니 게이트 (a) 의 월드 IR 조립이 설 자리가 없다(ADR-067).
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const mkMap = async (name: string) => {
    const res = await request.post('/api/v1/maps', { ...auth, data: { name } });
    expect(res.ok()).toBeTruthy();
    return (await res.json()) as { id: string };
  };
  const mapA = await mkMap('e2e-force-a');
  await mkMap('e2e-force-b');
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: solName, map_id: mapA.id },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const sol = (await solRes.json()) as { id: string };
  // 오버레이는 유효하게 — 실패 사유가 (a) 하나로 좁혀지도록.
  const overlayRes = await request.put(`/api/v1/solutions/${sol.id}/overlay`, {
    ...auth,
    data: {
      data: {
        zones: [{ id: 'z1', name: 'work-area', taxonomy: 'work', polygon: [[0, 0], [1, 0], [1, 1]] }],
      },
    },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();

  await page.goto(`/solutions/${sol.id}`);
  await expect(page.getByRole('heading', { name: solName })).toBeVisible();
  // 초안은 월드팩이 아직 없다 — 승격 산출물이라는 한 줄이 그 자리에 선다.
  await expect(page.getByTestId('solution-pack-pending')).toContainText('월드팩은 승격 시 생성됩니다');

  // 승격 시도 → Layout Integrity 실패 행(서버 사유 = 핀된 배경 버전 없음) + 강제 승인 영역 노출.
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  const gate = page.getByTestId('solution-gate-panel');
  await gate.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(gate.getByText(/핀된 배경 버전이 없습니다/)).toBeVisible();
  await expect(gate.getByText('일부 검증 항목이 실패했습니다')).toBeVisible();

  // 사유 + 확인 체크 전에는 비활성, 채우면 강제 승격 가능.
  const forceBtn = gate.getByRole('button', { name: '강제 승격 실행' });
  await expect(forceBtn).toBeDisabled();
  await gate.getByLabel('사유').fill('E2E 강제 승인 검증');
  await gate.getByRole('checkbox').check();
  await expect(forceBtn).toBeEnabled();
  await forceBtn.click();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('라이브');

  // 판정 기록은 남는다 — 탭을 떠났다 돌아오면 지난 판정이 시각과 함께 선다.
  await page.getByRole('tab', { name: '구성' }).click();
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  // 라이브가 된 뒤라 「승격을 실행할 때 다시 검증합니다」는 닿을 곳이 없다 — 시각만 남는다.
  await expect(page.getByTestId('gate-verdict-age')).toContainText('판정 시각:');
});

/**
 * 게이트 항목 단위 예외 (ADR-075 결정 4 — Master #209 「옵션으로 예외 허용」).
 *
 * 좁은 링크 하나 때문에 게이트 전체를 강제 승인하지 않는다: 실패한 행 하나에 사유를 달아
 * 예외로 두면 다음 판정에서 그 행은 「예외」로 서고(통과가 아니다 · 실패 사유와 예외 사유가
 * 함께 남는다) 나머지가 막지 않는 한 승격된다. 시뮬 셋은 「미실행」으로 회색이다.
 */
test('게이트 실패 → 항목 예외 → 승격 (예외는 통과가 아니다)', async ({ page, request, cleanup }) => {
  const solName = 'e2e-waive';
  cleanup.track('solutions', solName);
  cleanup.track('maps', 'e2e-waive-a');
  await cleanup.reclaim();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name: 'e2e-waive-a' } });
  expect(mapRes.ok()).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: solName, map_id: map.id },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const sol = (await solRes.json()) as { id: string };
  const overlayRes = await request.put(`/api/v1/solutions/${sol.id}/overlay`, {
    ...auth,
    data: { data: PROMOTABLE_OVERLAY },
  });
  expect(overlayRes.ok()).toBeTruthy();
  await assignSeedRobot(request, auth, sol.id);

  await page.goto(`/solutions/${sol.id}`);
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  const gate = page.getByTestId('solution-gate-panel');
  // 판정 전에도 카탈로그가 체크리스트를 채운다 — 그룹 머리와 항목이 선다.
  await expect(gate.getByTestId('gate-group-simulation')).toBeVisible();
  await expect(gate.getByTestId('gate-check-background_assembles')).toBeVisible();

  await gate.getByRole('button', { name: '승격 실행', exact: true }).click();
  const failedRow = gate.getByTestId('gate-check-background_assembles');
  await expect(failedRow).toContainText('실패 — 핀된 배경 버전이 없습니다');
  // 미실행은 초록이 아니다 — 시뮬 셋이 「미실행 — MS-006 …」 으로 선다.
  await expect(gate.getByTestId('gate-check-replay')).toContainText('미실행');

  // 실패한 행 하나만 예외로 — 사유 없이는 기록할 수 없다.
  await failedRow.getByRole('button', { name: '예외 허용' }).click();
  const form = gate.getByTestId('gate-waive-form');
  await expect(form.getByRole('button', { name: '예외 기록' })).toBeDisabled();
  await form.getByLabel('예외 사유').fill('E2E — 배경 발행 전 임시 라이브');
  await form.getByRole('button', { name: '예외 기록' }).click();
  await expect(failedRow).toContainText('예외 등록됨 — 다음 판정부터 적용');
  await expect(failedRow.getByRole('button', { name: '예외 해제' })).toBeVisible();

  // 강제 승인 없이 다시 실행 — 예외 행은 「예외」이고 승격된다.
  await gate.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('라이브');
  await expect(failedRow).toContainText('예외 사유: E2E — 배경 발행 전 임시 라이브');
  await expect(failedRow).toContainText('핀된 배경 버전이 없습니다');
  // 라이브에서는 예외를 바꾸지 않는다 — 버튼이 사라진다.
  await expect(failedRow.getByRole('button', { name: '예외 해제' })).toHaveCount(0);
});

/**
 * 실행 모드 (ADR-070 결정 2 · TASK-180 S13) — 솔루션이 시뮬레이터를 **소유한다**.
 *
 * **모드는 고르는 값이 아니다** (Master #198): 새 솔루션은 초안이고 초안은 시뮬레이션이며,
 * 라이브로 올리는 것은 **승격 게이트 하나**다(`promote` 가 라이프사이클과 프로파일을 함께
 * 세운다). 초안의 프로파일만 라이브로 돌리면 시작도 승격도 못 하는 막다른 상태가 된다.
 *
 * 한 바퀴로 보는 것 넷: ① 추가 다이얼로그는 모드를 **묻지 않고** 시뮬레이터 둘만 받는다
 * ② 시뮬레이터가 비어도 **만들 수는 있다**(막는 것은 시작이다) ③ 시작이 거절될 때 빠진
 * 쪽을 이름으로 부른다 ④ 구성 탭은 모드를 읽기로 보이고 바꾸는 길을 가리키며, 배정 탭도
 * 같은 사실을 비춘다.
 */
test('실행 모드 — 만들 때 묻지 않고 · 구성 탭은 읽기 · 라이브는 승격이 세운다', async ({
  page,
  request,
  cleanup,
}) => {
  const mapName = 'e2e-runmode-bg';
  const solName = 'e2e-runmode';
  const orgName = 'e2e-runmode-org';
  cleanup.track('solutions', solName);
  cleanup.track('maps', mapName);
  cleanup.track('organizations', orgName);
  await cleanup.reclaim();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  expect((await request.post('/api/v1/organizations', { ...auth, data: { name: orgName } })).ok()).toBeTruthy();
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name: mapName } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };
  await publishBackgroundVersion(request, auth, map.id);

  const dialog = page.getByRole('dialog');
  await page.goto('/solutions');
  await page.getByRole('button', { name: '추가' }).click();

  // ① 모드를 묻는 칸은 **없다** — 새 솔루션은 초안이고 초안은 시뮬레이션이다.
  //    시뮬레이터 두 칸만 서고, 라이브로 올리는 길은 승격 게이트다.
  await expect(dialog.getByTestId('solution-run-mode')).toHaveCount(0);
  await expect(dialog.getByRole('combobox', { name: /오더 시뮬레이터/ })).toBeVisible();
  await expect(dialog.getByRole('combobox', { name: /로봇 시뮬레이터/ })).toBeVisible();

  // ② 시뮬레이터를 고르지 않아도 만들어진다 — 설치본이 아직 없는 현장이 있다.
  await dialog.getByLabel('이름').fill(solName);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  await dialog.getByRole('combobox', { name: '배경', exact: true }).click();
  await page.getByRole('option', { name: mapName }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  const list = (await (
    await request.get(`/api/v1/solutions?filter[name]=${encodeURIComponent(solName)}`, auth)
  ).json()) as {
    items: Array<{
      id: string;
      environment_profile: string;
      sim_order_sw_instance_id?: string | null;
      sim_robot_sw_instance_id?: string | null;
    }>;
  };
  const created = list.items[0];
  expect(created.environment_profile).toBe('SIMULATION');
  expect(created.sim_order_sw_instance_id ?? null).toBeNull();
  expect(created.sim_robot_sw_instance_id ?? null).toBeNull();

  // ③ 머리 속성 줄이 모드를 말하고, 시작은 **빠진 쪽을 이름으로 부르며** 거절된다.
  await page.goto(`/solutions/${created.id}`);
  await expect(page.getByTestId('solution-run-mode-attr')).toHaveText('시뮬레이션');
  const runModeRow = page.getByTestId('solution-run-mode-row');
  await expect(runModeRow).toBeVisible();
  await page.getByRole('button', { name: '시작', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('오더 시뮬레이터 · 로봇 시뮬레이터');

  // ④ 구성 탭의 모드는 **읽기**다 — 두 칸이 보이되 눌리지 않고, 바꾸는 길을 옆에서 말한다.
  const segment = runModeRow.getByTestId('solution-run-mode');
  await expect(segment.getByRole('button', { name: '라이브' })).toBeDisabled();
  await expect(segment.getByRole('button', { name: '시뮬레이션' })).toBeDisabled();
  await expect(runModeRow).toContainText('라이브로 올리는 것은 승격 게이트입니다');
  // 시뮬레이터는 초안에서 「편집」으로 고친다(이 개발 DB 에 설치본이 없으면 목록만 비어 있다).
  await page.getByTestId('detail-edit').click();
  await expect(runModeRow.getByRole('combobox', { name: /오더 시뮬레이터/ })).toBeVisible();
  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();

  // 배정 탭은 같은 사실을 **읽기로** 비추고, 고치는 자리를 가리킨다.
  await page.getByRole('tab', { name: '로봇 배정' }).click();
  await expect(page.getByTestId('solution-run-mode-mirror')).toContainText('시뮬레이션');
  await expect(page.getByText('실행 모드와 시뮬레이터는 구성 탭에서 바꿉니다')).toBeVisible();
});
