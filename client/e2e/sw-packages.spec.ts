import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { DEVELOPER_PASS, DEVELOPER_USER, loginAs, rowByName } from './helpers';
import { createSeries, developerToken, serverUsesFixtureKey, signHex } from './software';

/**
 * 소프트웨어 릴리즈 등록 실서버 E2E (TASK-058C → TASK-160 슬라이스 0).
 *
 * 0031 이 소프트웨어를 세 층으로 갈랐으므로 **등록이 두 걸음**이다 — 계열을
 * 세우고(`/sw-packages`, JSON) 그 아래에 **OS 빌드**를 올린다(`/sw-releases`,
 * multipart). 화면의 다이얼로그도 이름 입력이 아니라 **계열 선택 + OS 선택**이다.
 * 화면은 세 탭(패키지 · 릴리즈 · 인스턴스)이고 등록은 **「릴리즈」 탭**의 「추가」다 —
 * 첫 탭의 「추가」는 계열 등록이다.
 *
 * **Developer 로 돈다 (#205 · B65).** 계열·릴리즈의 등록과 회수는 Developer 전용이다
 * (ADR-046 §3-1 · `solution:package:register`) — Administrator 는 API 에서 403 이고 화면에서도
 * 「추가」가 잠긴다. 그래서 이 파일은 admin 세션을 물려받지 않고 부트스트랩 `developer` 자리로
 * 로그인한다(UI 도 API 도). 그 자리가 없는 DB(#140 이전에 첫 기동한 것)에서는 통째로 skip 된다.
 *
 * 전제/헬퍼 = ./helpers.ts. 추가 전제: **서버가 E2E 픽스처 OTA 공개키로 떠
 * 있어야 성공 경로가 돈다** (playwright.config.ts 헤더 참조):
 *
 *   OTA_PUBLIC_KEY=032fcd2723f63c50d7d2838bdfb7030369b4832952e802d6b3e9c02d7e49a5d4
 *
 * 그 키와 쌍인 **테스트 전용 픽스처 개인키**(비밀 아님 — 운영 키와 무관)와 계열 ·
 * 릴리즈 시드는 [`./software.ts`] 에 있다 — 솔루션 spec 도 SW 핀(B47)을 시드하느라
 * 같은 것을 쓴다. 서버가 다른 키로 떠 있으면 성공 경로 테스트는 자동 skip 되고,
 * 실패 경로(잘못된 서명 → 422 배너)는 키와 무관하게 항상 돈다.
 */

/** 소프트웨어 화면의 「릴리즈」 탭으로 간다 — 목록 제목이 설 때까지 기다린다. */
async function openReleasesTab(page: Page): Promise<void> {
  await page.goto('/master/sw-packages');
  await page.getByRole('tab', { name: '릴리즈', exact: true }).click();
  await expect(page.getByRole('tab', { name: '릴리즈', exact: true })).toHaveAttribute('aria-selected', 'true');
}

// admin storageState 를 물려받으면 「추가」가 잠긴 화면을 본다 — 빈 세션에서 Developer 로 들어간다.
test.use({ storageState: { cookies: [], origins: [] } });

test.beforeEach(async ({ page, request }) => {
  test.skip(
    (await developerToken(request)) === null,
    '부트스트랩 developer 자리가 없는 DB — 파일 헤더 참조',
  );
  await loginAs(page, DEVELOPER_USER, DEVELOPER_PASS);
});

test('소프트웨어 릴리즈 등록 — 서명 검증 성공 + 목록 + 삭제', async ({ page, request, cleanup }) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    '서버가 E2E 픽스처 OTA_PUBLIC_KEY 로 기동되지 않음 — 파일 헤더 참조',
  );
  const name = 'e2e-pkg';
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  cleanup.track('sw-packages', name);
  await cleanup.reclaim();
  await createSeries(request, name);
  const fileBytes = Buffer.from(`e2e package payload ${name}`);

  await openReleasesTab(page);

  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('릴리즈 추가')).toBeVisible();
  // 계열은 고르는 것이지 타이핑하는 것이 아니다 (0031).
  await dialog.getByRole('combobox', { name: /^패키지/ }).click();
  await page.getByRole('option', { name, exact: true }).click();
  await dialog.getByLabel('버전').fill('1.0.0');
  await dialog
    .locator('input[type="file"]')
    .setInputFiles({ name: `${name}.bin`, mimeType: 'application/octet-stream', buffer: fileBytes });
  await expect(dialog.getByText(`${name}.bin`)).toBeVisible();
  await dialog.getByLabel('서명').fill(signHex(fileBytes));
  await dialog.getByRole('button', { name: '추가', exact: true }).click();

  // 성공 배너: 검증 칩 + SHA-256 축약 해시.
  await expect(dialog.getByText('릴리즈가 추가되었습니다')).toBeVisible();
  await expect(dialog.getByText('서명 검증됨')).toBeVisible();
  await expect(dialog.getByText('SHA-256')).toBeVisible();
  await dialog.getByRole('button', { name: '닫기', exact: true }).first().click();

  // 목록에 나타나고, 행을 고르면 상세 헤더(계열 + 버전)에 불변 · 서명 칩 + 아티팩트 표(행마다 검증됨)가 선다.
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();
  await rowByName(page, name).click();
  await expect(page.getByRole('heading', { name: `${name} 1.0.0`, exact: true })).toBeVisible();
  await expect(page.getByText('불변 이력', { exact: true })).toBeVisible();
  await expect(page.getByText('서명 모두 검증됨', { exact: true })).toBeVisible();
  const artifactTable = page.getByRole('table', { name: '아티팩트' });
  await expect(artifactTable.getByRole('row').nth(1).getByText('검증됨', { exact: true })).toBeVisible();

  // 정리: 릴리즈를 지운다. 계열은 `cleanup` 이 회수한다.
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제되었습니다.')).toBeVisible();
  await expect(rowByName(page, name)).toHaveCount(0);
});

test('소프트웨어 릴리즈 등록 — 서명 검증 실패는 등록되지 않고 배너로 안내', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-badsig';
  cleanup.track('sw-packages', name);
  await cleanup.reclaim();
  await createSeries(request, name);

  await openReleasesTab(page);
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('combobox', { name: /^패키지/ }).click();
  await page.getByRole('option', { name, exact: true }).click();
  await dialog.getByLabel('버전').fill('1.0.0');
  await dialog.locator('input[type="file"]').setInputFiles({
    name: 'bad.bin',
    mimeType: 'application/octet-stream',
    buffer: Buffer.from('tampered payload'),
  });
  // 형식은 유효(hex 128자)하지만 내용과 안 맞는 서명 → 서버 422(BR-SOL-04).
  await dialog.getByLabel('서명').fill('ab'.repeat(64));
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog.getByText(/서명 검증에 실패했습니다/)).toBeVisible();
  // 입력은 유지된다 — 수정 후 재시도 가능.
  await expect(dialog.getByLabel('버전')).toHaveValue('1.0.0');
  await dialog.getByRole('button', { name: '취소' }).click();
});
