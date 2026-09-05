import { apiToken, rowByName } from './helpers';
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

test('솔루션 생성→승격→클론→라이브 스위칭 + 이력', async ({ page, request, cleanup }) => {
  const mapName = 'e2e-sol-bg';
  const solName = 'e2e-sol';
  const cloneName = `${solName} (복사)`;
  // 라이브가 될 복사본이 이 spec 의 잔재 본체다. 배경은 솔루션이 사라진 뒤에야
  // 지워지므로 순서는 픽스처가 정한다(solutions → maps).
  const orgName = 'e2e-sol-org';
  cleanup.track('solutions', solName);
  cleanup.track('solutions', cloneName);
  cleanup.track('maps', mapName);
  cleanup.track('organizations', orgName);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();

  // ── API 시드: 조직 + 배경 + 월드팩 ────────────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const orgRes = await request.post('/api/v1/organizations', { ...auth, data: { name: orgName } });
  expect(orgRes.ok(), `org seed (${orgRes.status()})`).toBeTruthy();
  const mapRes = await request.post('/api/v1/maps', {
    ...auth,
    data: { name: mapName },
  });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };
  const packRes = await request.post(`/api/v1/maps/${map.id}/world-packs`, {
    ...auth,
    data: { world_ir: {} },
  });
  expect(packRes.ok(), `world pack seed (${packRes.status()})`).toBeTruthy();

  await page.goto('/solutions');
  await expect(page.getByRole('heading', { name: '솔루션', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 생성: 배경 선택 → 그 배경의 월드팩(버전) 선택 ─────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('솔루션 생성')).toBeVisible();
  await dialog.getByLabel('이름').fill(solName);
  // 조직은 화면 규칙으로 필수다(마스터 1차 수정 시안).
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  // MUI Select 는 숨은 input 이 라벨을 받아 getByLabel 로는 안 잡힌다 — combobox role 로 연다.
  await dialog.getByRole('combobox', { name: '배경', exact: true }).click();
  await page.getByRole('option', { name: mapName }).click();
  // 발행된 배경 버전이 없는 배경 — 버전 칸은 잠기고 핀 없이 만들어진다(발행 전 배경).
  await expect(dialog.getByTestId('solution-map-version')).toBeDisabled();
  await dialog.getByRole('combobox', { name: '배경 버전(월드팩)' }).click();
  await page.getByRole('option').first().click();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  // ── 행 등장 → 상세(J5): Draft 배지 + 배경 핀 표기 ────────────────────────
  await page.getByPlaceholder('이름으로 검색').fill(solName);
  await expect(rowByName(page, solName)).toBeVisible();
  await page.getByRole('gridcell', { name: solName, exact: true }).click();
  await expect(page.getByRole('heading', { name: solName })).toBeVisible();
  await expect(page.getByText('Draft', { exact: true })).toBeVisible();
  // 배경 핀은 구성 탭 첫 행 한 자리다(머리의 핀 줄은 마스터 1차 수정으로 걷혔다).
  await expect(page.getByTestId('solution-background-pin')).toContainText(mapName);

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
    data: {
      data: {
        zones: [
          {
            id: 'z1',
            name: 'work-area',
            taxonomy: 'work',
            polygon: [
              [0, 0],
              [1, 0],
              [1, 1],
            ],
          },
        ],
      },
    },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();

  // ── Promotion Gate(J6): 체크리스트 → 승격 실행 → Live ────────────────────
  await page.getByRole('button', { name: '승격', exact: true }).click();
  await expect(dialog.getByText('검증 체크리스트')).toBeVisible();
  await expect(dialog.getByText('이 배경의 첫 라이브입니다')).toBeVisible();
  await dialog.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Live', { exact: true })).toBeVisible();

  // ── 복사(clone): 새 Draft 상세로 이동, 배경 핀 유지 ──────────────────────
  await page.getByRole('button', { name: '복사' }).click();
  await expect(page.getByRole('heading', { name: cloneName })).toBeVisible();
  await expect(page.getByText('Draft', { exact: true })).toBeVisible();
  await expect(page.getByTestId('solution-background-pin')).toContainText(mapName);

  // ── 복사본 승격 = 라이브 스위칭: 대체 안내 → 원본 Retired ────────────────
  await page.getByRole('button', { name: '승격', exact: true }).click();
  await expect(dialog.getByText(`현재 라이브: ${solName} → 전환됨`)).toBeVisible();
  await dialog.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Live', { exact: true })).toBeVisible();

  // 이력 탭: 승격 기록(감사 타임라인, 두 축 혼재 #092).
  await page.getByRole('tab', { name: '실행 이력' }).click();
  await expect(page.getByText('승격 (라이브 전환)')).toBeVisible();

  // 목록에서 원본 = Retired (ADR-022 단일 라이브 스위칭).
  await page.goto('/solutions');
  await page.getByPlaceholder('이름으로 검색').fill(solName);
  await expect(rowByName(page, solName).getByText('Retired')).toBeVisible();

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

  // 정합이 깨진 솔루션을 API 로 시드: 배경 A 의 월드팩을 배경 B 에 핀한다.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const mkMap = async (name: string) => {
    const res = await request.post('/api/v1/maps', { ...auth, data: { name } });
    expect(res.ok()).toBeTruthy();
    return (await res.json()) as { id: string };
  };
  const mapA = await mkMap('e2e-force-a');
  const mapB = await mkMap('e2e-force-b');
  const packRes = await request.post(`/api/v1/maps/${mapA.id}/world-packs`, {
    ...auth,
    data: { world_ir: {} },
  });
  const pack = (await packRes.json()) as { world_pack_hash: string };
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: solName, map_id: mapB.id, world_pack_hash: pack.world_pack_hash },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const sol = (await solRes.json()) as { id: string };

  await page.goto(`/solutions/${sol.id}`);
  await expect(page.getByRole('heading', { name: solName })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // 승격 시도 → Layout Integrity 실패 행 + 강제 승인 영역 노출.
  await page.getByRole('button', { name: '승격', exact: true }).click();
  await dialog.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(dialog.getByText('핀된 월드팩이 이 배경에 속하지 않습니다')).toBeVisible();
  await expect(dialog.getByText('일부 검증 항목이 실패했습니다')).toBeVisible();

  // 사유 + 확인 체크 전에는 비활성, 채우면 강제 승격 가능.
  const forceBtn = dialog.getByRole('button', { name: '강제 승격 실행' });
  await expect(forceBtn).toBeDisabled();
  await dialog.getByLabel('사유').fill('E2E 강제 승인 검증');
  await dialog.getByRole('checkbox').check();
  await expect(forceBtn).toBeEnabled();
  await forceBtn.click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Live', { exact: true })).toBeVisible();
});
