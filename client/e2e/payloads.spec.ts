import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';

/**
 * 페이로드 Pattern B 실서버 E2E (TASK-058D).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 추적 타입 생성(instance_tracking=on) → 선택 시 개체 하위 목록 노출
 * → 개체 생성 → "운영" 딥링크 → API 로 payload_id 결속 확인 → 개체·타입 정리 →
 * 비추적 타입은 개체 목록 대신 안내(notTracked)만.
 *
 * 성공 판정은 토스트 대신 다이얼로그 닫힘 + 행 등장/소멸로 한다(연속 생성/삭제
 * 시 토스트가 겹쳐 쌓이는 strict 위반 회피).
 */

test('페이로드 타입→개체 마스터-디테일 + 추적 게이팅 + 운영 링크', async ({ page, request, cleanup }) => {
  const tracked = 'e2e-tote';
  const untracked = 'e2e-box';
  const serial = 'e2e-PL-0001';
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  cleanup.track('payload-instances', serial);
  cleanup.track('payloads', tracked);
  cleanup.track('payloads', untracked);
  await cleanup.reclaim();
  await page.goto('/master/payloads');
  // `exact` — 미선택 안내("페이로드를 선택하세요")도 heading 이라 부분일치로는
  // 목록 제목과 구분되지 않는다(#110 2단 마스터-디테일 이후).
  await expect(page.getByRole('heading', { name: '페이로드', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 추적 타입 생성 (개체 추적 on) ─────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('페이로드 타입 추가')).toBeVisible();
  await dialog.getByLabel('이름').fill(tracked);
  await dialog.getByLabel('중량 (kg)').fill('12.5');
  await dialog.getByLabel('개체를 시리얼로 추적').check();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  // 선택 → 개체(인스턴스) 섹션 노출.
  await page.getByPlaceholder('이름으로 검색…').fill(tracked);
  await expect(rowByName(page, tracked)).toBeVisible();
  await page.getByRole('gridcell', { name: tracked, exact: true }).click();
  await expect(page.getByText('개체 (인스턴스)')).toBeVisible();

  // ── 개체 생성 (상세 영역의 "추가" = 마지막) ───────────────────────────────
  await page.getByRole('button', { name: '추가' }).last().click();
  await expect(dialog.getByText(`개체 추가 — ${tracked}`)).toBeVisible();
  await dialog.getByLabel('시리얼 번호').fill(serial);

  // 058D 리뷰 회귀: max_usage 는 서버가 int32 — 소수는 폼에서 막아야 한다
  // (서버까지 보내면 원인 불명 실패가 된다).
  await dialog.getByLabel('최대 사용횟수').fill('3.7');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('0 이상의 정수만 입력할 수 있습니다')).toBeVisible();

  await dialog.getByLabel('최대 사용횟수').fill('10');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();
  await expect(rowByName(page, serial)).toBeVisible();
  await expect(rowByName(page, serial).getByRole('link', { name: '운영' })).toBeVisible();

  // ── API 확인: 개체가 이 타입에 결속됐다 ───────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const typesRes = await request.get(
    `/api/v1/payloads?filter[name]=${encodeURIComponent(tracked)}`,
    auth,
  );
  const types = (await typesRes.json()) as {
    items: Array<{ id: string; instance_tracking: boolean }>;
  };
  expect(types.items.length).toBe(1);
  expect(types.items[0].instance_tracking).toBe(true);
  const payloadId = types.items[0].id;
  const instRes = await request.get(
    `/api/v1/payload-instances?filter[payload_id]=${payloadId}`,
    auth,
  );
  const instances = (await instRes.json()) as {
    items: Array<{ serial_number: string; payload_id: string; max_usage: number | null }>;
  };
  expect(instances.items.length).toBe(1);
  expect(instances.items[0]).toMatchObject({
    serial_number: serial,
    payload_id: payloadId,
    max_usage: 10,
  });

  // ── 정리: 개체(타입 선택 유지) → 타입 삭제 ────────────────────────────────
  await rowByName(page, serial).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, serial)).toHaveCount(0);
  await rowByName(page, tracked).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, tracked)).toHaveCount(0);

  // ── 비추적 타입: 개체 목록 대신 안내만 ────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).first().click();
  await expect(dialog.getByText('페이로드 타입 추가')).toBeVisible();
  await dialog.getByLabel('이름').fill(untracked);
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(untracked);
  await expect(rowByName(page, untracked)).toBeVisible();
  await page.getByRole('gridcell', { name: untracked, exact: true }).click();
  await expect(page.getByText(/개체 추적을 하지 않습니다/)).toBeVisible();
  await expect(page.getByText('개체 (인스턴스)')).toHaveCount(0);

  // ── 정리: 비추적 타입 삭제 ────────────────────────────────────────────────
  await rowByName(page, untracked).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, untracked)).toHaveCount(0);
});
