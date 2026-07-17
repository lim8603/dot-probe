import { expect, test } from '@playwright/test';
import { apiToken, loginAsAdmin, rowByName } from './helpers';

/**
 * 솔루션 라이프사이클 실서버 E2E (TASK-058E).
 * 전제/헬퍼 = ./helpers.ts. 배경(레이아웃)·월드팩은 UI 가 아직 없어 API 로 시드한다.
 *
 * 커버 흐름: 생성(배경 핀) → 상세(J5 탭) → Promotion Gate(J6) 승격 → Live →
 * 복사(clone) → 복사본 승격 = 라이브 스위칭(원본 Retired, ADR-022 단일 라이브)
 * → 이력 탭 승격 기록 → 정합 깨진 솔루션의 게이트 실패 + 강제 승인 경로.
 *
 * 정리 노트: 라이브 솔루션은 설계상 삭제가 거부된다(단일 라이브 보호) —
 * 시드가 실행마다 고유 배경이라 잔존 라이브가 다른 실행과 충돌하지 않는다.
 */

test('솔루션 생성→승격→클론→라이브 스위칭 + 이력', async ({ page, request }) => {
  const stamp = Date.now();
  const layoutName = `e2e-bg-${stamp}`;
  const solName = `e2e-sol-${stamp}`;
  const cloneName = `${solName} (복사)`;

  // ── API 시드: 배경 + 월드팩 ───────────────────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const layoutRes = await request.post('/api/v1/layouts', {
    ...auth,
    data: { name: layoutName },
  });
  expect(layoutRes.ok(), `layout seed (${layoutRes.status()})`).toBeTruthy();
  const layout = (await layoutRes.json()) as { id: string };
  const packRes = await request.post(`/api/v1/layouts/${layout.id}/world-packs`, {
    ...auth,
    data: { world_ir: {} },
  });
  expect(packRes.ok(), `world pack seed (${packRes.status()})`).toBeTruthy();

  await loginAsAdmin(page);
  await page.goto('/solutions');
  await expect(page.getByRole('heading', { name: '솔루션' })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 생성: 배경 선택 → 그 배경의 월드팩(버전) 선택 ─────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('솔루션 생성')).toBeVisible();
  await dialog.getByLabel('이름').fill(solName);
  // MUI Select 는 숨은 input 이 라벨을 받아 getByLabel 로는 안 잡힌다 — combobox role 로 연다.
  await dialog.getByRole('combobox', { name: '배경', exact: true }).click();
  await page.getByRole('option', { name: layoutName }).click();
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
  await expect(page.getByText(`배경 ${layoutName}`)).toBeVisible();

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
  await expect(page.getByText(`배경 ${layoutName}`)).toBeVisible();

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

test('게이트 실패 → 강제 승인 경로 (Layout Integrity)', async ({ page, request }) => {
  const stamp = Date.now();
  const solName = `e2e-force-${stamp}`;

  // 정합이 깨진 솔루션을 API 로 시드: 배경 A 의 월드팩을 배경 B 에 핀한다.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const mkLayout = async (name: string) => {
    const res = await request.post('/api/v1/layouts', { ...auth, data: { name } });
    expect(res.ok()).toBeTruthy();
    return (await res.json()) as { id: string };
  };
  const layoutA = await mkLayout(`e2e-force-a-${stamp}`);
  const layoutB = await mkLayout(`e2e-force-b-${stamp}`);
  const packRes = await request.post(`/api/v1/layouts/${layoutA.id}/world-packs`, {
    ...auth,
    data: { world_ir: {} },
  });
  const pack = (await packRes.json()) as { world_pack_hash: string };
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: solName, layout_id: layoutB.id, world_pack_hash: pack.world_pack_hash },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const sol = (await solRes.json()) as { id: string };

  await loginAsAdmin(page);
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
