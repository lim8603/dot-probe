import { expect, test } from '@playwright/test';
import { apiToken, rowByName } from './helpers';

/**
 * 조직 Pattern A 단일 마스터 실서버 E2E (TASK-155).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 명칭 필수 검증 → 생성(명칭·코드·연락처) → 행 등장 → 편집(명칭 변경)
 * → API 로 라벨 값 결속 확인 → 삭제 → 행 소멸.
 *
 * 성공 판정은 토스트 대신 다이얼로그 닫힘 + 행 등장/소멸로 한다(연속 생성/삭제
 * 시 토스트 겹침 strict 위반 회피 — 058D 관용구).
 */

test('조직 CRUD — 필수 검증 + 생성/편집/삭제 + 라벨 결속', async ({ page, request }) => {
  const name = `e2e-org-${Date.now()}`;
  const renamed = `${name}-renamed`;
  const code = `E2E-${Date.now()}`;
  await page.goto('/master/organizations');
  await expect(page.getByRole('heading', { name: '조직', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 명칭 필수 검증 ────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('조직 추가')).toBeVisible();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();

  // ── 생성 (명칭·코드·연락처) ───────────────────────────────────────────────
  await dialog.getByLabel('명칭').fill(name);
  await dialog.getByLabel('코드').fill(code);
  await dialog.getByLabel('연락처').fill('김현수 010-0000-0000');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();

  // ── 편집 (명칭 변경) ──────────────────────────────────────────────────────
  await rowByName(page, name).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('조직 편집')).toBeVisible();
  await dialog.getByLabel('명칭').fill(renamed);
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(renamed);
  await expect(rowByName(page, renamed)).toBeVisible();

  // ── API 확인: 라벨 값이 그대로 결속됐다 ───────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/organizations?filter[code]=${encodeURIComponent(code)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{ id: string; name: string; code: string; contact: string }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0]).toMatchObject({
    name: renamed,
    code,
    contact: '김현수 010-0000-0000',
  });

  // ── 정리: 삭제 ────────────────────────────────────────────────────────────
  await rowByName(page, renamed).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, renamed)).toHaveCount(0);
});

/**
 * 조직 라벨 스레딩 (ADR-030, #112).
 *
 * 화면에서만 성립하는 것들을 지킨다 — 서버 계약은 `crud.rs` 가 이미 덮으므로
 * 여기서는 **사람이 겪는 순서**를 본다: 라벨을 달고 → 통계로 보이고 → 지우려
 * 하면 사유와 대안이 뜨고 → 비활성으로 접는다.
 */
test('조직 라벨 스레딩 — 통계 · 삭제 거부 사유 · 비활성 전환', async ({ page, request }) => {
  const orgName = `e2e-thread-${Date.now()}`;
  const mapName = `e2e-thread-map-${Date.now()}`;

  // ── 조직 생성 ─────────────────────────────────────────────────────────────
  await page.goto('/master/organizations');
  const dialog = page.getByRole('dialog');
  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByLabel('명칭').fill(orgName);
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(orgName);
  await rowByName(page, orgName).click();
  // 선택 전에는 통계가 없다 — 상세가 열려야 "이 조직의 데이터"가 선다.
  await expect(page.getByText('이 조직의 데이터')).toBeVisible();
  // 아직 아무것도 안 달렸어도 여덟 칸이 0 으로 서 있어야 한다: 카드가 사라지면
  // "아직 없음"과 "못 셌다"가 구분되지 않는다. 문구가 아니라 엔티티 키로 잡는다
  // — 라벨은 SideNav 와 겹치고 번역마다 달라진다(#109).
  await expect(page.locator('[data-org-stat]')).toHaveCount(8);

  // ── 배경에 라벨 달기 ──────────────────────────────────────────────────────
  await page.goto('/master/backgrounds');
  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByLabel('명칭').fill(mapName);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  // ── 조직 필터가 실제로 거른다 ─────────────────────────────────────────────
  await page.getByRole('combobox', { name: '조직' }).click();
  await page.getByRole('option', { name: orgName }).click();
  await expect(rowByName(page, mapName)).toBeVisible();

  // ── 삭제 거부: 사유와 대안이 함께 뜬다 ────────────────────────────────────
  await page.goto('/master/organizations');
  await page.getByPlaceholder('이름으로 검색…').fill(orgName);
  await rowByName(page, orgName).getByRole('button', { name: '삭제' }).click();
  await expect(dialog.getByText('이 조직을 참조하는 데이터가 있어 삭제할 수 없습니다')).toBeVisible();
  // 무엇이 막고 있는지 화면이 말한다 — 이게 없으면 아홉 화면을 뒤지게 된다.
  await expect(dialog.getByText('참조 중인 데이터')).toBeVisible();
  await expect(dialog.locator('[data-org-ref="maps"]')).toBeVisible();

  // ── 대안: 비활성 전환 ─────────────────────────────────────────────────────
  await dialog.getByRole('button', { name: '비활성으로 전환' }).click();
  await expect(dialog).toBeHidden();
  await rowByName(page, orgName).click();
  await expect(
    page.getByText('비활성 — 새로운 데이터에 이 조직을 지정할 수 없습니다', { exact: false }),
  ).toBeVisible();

  // ── 정리 ──────────────────────────────────────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const maps = await (
    await request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(mapName)}`, auth)
  ).json();
  for (const row of maps.items as Array<{ id: string }>) {
    await request.delete(`/api/v1/maps/${row.id}`, auth);
  }
  const orgs = await (
    await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(orgName)}`, auth)
  ).json();
  for (const row of orgs.items as Array<{ id: string }>) {
    await request.delete(`/api/v1/organizations/${row.id}`, auth);
  }
});
