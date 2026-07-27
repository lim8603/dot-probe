import { createPrivateKey, sign as edSign } from 'node:crypto';
import type { APIRequestContext } from '@playwright/test';
import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';

/**
 * SW 패키지 업로드 실서버 E2E (TASK-058C, 시안 J4 `SwPackageUploadDialog`).
 * 전제/헬퍼 = ./helpers.ts. 추가 전제: **서버가 E2E 픽스처 OTA 공개키로 떠
 * 있어야 성공 경로가 돈다** (playwright.config.ts 헤더 참조):
 *
 *   OTA_PUBLIC_KEY=032fcd2723f63c50d7d2838bdfb7030369b4832952e802d6b3e9c02d7e49a5d4
 *
 * 아래 개인키는 위 공개키와 쌍인 **테스트 전용 픽스처**다(비밀 아님 — 운영
 * 키와 무관). 서버가 다른 키로 떠 있으면 성공 경로 테스트는 자동 skip 되고,
 * 실패 경로(잘못된 서명 → 422 배너)는 키와 무관하게 항상 돈다.
 */

/** 픽스처 Ed25519 개인키 (PKCS#8) — 공개키는 파일 헤더 참조. */
const FIXTURE_PRIVATE_KEY = createPrivateKey({
  key: Buffer.from('MC4CAQAwBQYDK2VwBCIEIHkqwQrp+ywZw1VNr1e/efHPkKCSXToZQFhRiubr/Sty', 'base64'),
  format: 'der',
  type: 'pkcs8',
});

function signHex(data: Buffer): string {
  return edSign(null, data, FIXTURE_PRIVATE_KEY).toString('hex');
}

/** 서버가 픽스처 키로 떠 있는지 — 서명 프로브 업로드로 판별 후 정리. */
async function serverUsesFixtureKey(request: APIRequestContext): Promise<boolean> {
  const token = await apiToken(request);
  const bytes = Buffer.from('probe-key-probe');
  const res = await request.post('/api/v1/sw-packages', {
    headers: { Authorization: `Bearer ${token}` },
    multipart: {
      name: 'e2e-key-probe',
      version: '0.0.0',
      target_device_type: 'server',
      signature: signHex(bytes),
      file: { name: 'probe.bin', mimeType: 'application/octet-stream', buffer: bytes },
    },
  });
  if (!res.ok()) return false;
  const created = (await res.json()) as { id: string };
  await request.delete(`/api/v1/sw-packages/${created.id}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  return true;
}

test('SW 패키지 업로드 — 서명 검증 성공 + 목록 + 삭제', async ({ page, request, cleanup }) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    '서버가 E2E 픽스처 OTA_PUBLIC_KEY 로 기동되지 않음 — 파일 헤더 참조',
  );
  const name = 'e2e-pkg';
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  cleanup.track('sw-packages', name);
  await cleanup.reclaim();
  const fileBytes = Buffer.from(`e2e package payload ${name}`);

  await page.goto('/master/sw-packages');
  await expect(page.getByRole('heading', { name: 'SW 패키지', exact: true })).toBeVisible();

  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('SW 패키지 등록')).toBeVisible();
  await dialog.getByLabel('이름').fill(name);
  await dialog.getByLabel('버전').fill('1.0.0');
  await dialog
    .locator('input[type="file"]')
    .setInputFiles({ name: `${name}.bin`, mimeType: 'application/octet-stream', buffer: fileBytes });
  await expect(dialog.getByText(`${name}.bin`)).toBeVisible();
  await dialog.getByLabel('서명').fill(signHex(fileBytes));
  await dialog.getByRole('button', { name: '등록', exact: true }).click();

  // 성공 배너: 검증 칩 + SHA-256 축약 해시.
  await expect(dialog.getByText('패키지가 등록되었습니다')).toBeVisible();
  await expect(dialog.getByText('서명 검증됨')).toBeVisible();
  await expect(dialog.getByText('SHA-256')).toBeVisible();
  await dialog.getByRole('button', { name: '닫기', exact: true }).first().click();

  // 목록에 나타나고, 행을 고르면 상세 헤더에 검증됨 칩이 선다.
  // (#111 2단 전환: 저장된 패키지는 전부 검증을 통과한 것이라 목록의 상수 칩은
  //  452 px 목록에서 자리만 먹었다 — 칩은 상세로 옮겼고, 여기서 선택 흐름까지
  //  함께 확인한다.)
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();
  await rowByName(page, name).click();
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
  await expect(page.getByText('검증됨')).toBeVisible();
  await expect(page.getByText('버전 계열', { exact: true })).toBeVisible();

  // 정리: 삭제.
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제되었습니다.')).toBeVisible();
  await expect(rowByName(page, name)).toHaveCount(0);
});

test('SW 패키지 업로드 — 서명 검증 실패는 등록되지 않고 배너로 안내', async ({ page }) => {
  const name = 'e2e-badsig';
  await page.goto('/master/sw-packages');
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('이름').fill(name);
  await dialog.getByLabel('버전').fill('1.0.0');
  await dialog.locator('input[type="file"]').setInputFiles({
    name: 'bad.bin',
    mimeType: 'application/octet-stream',
    buffer: Buffer.from('tampered payload'),
  });
  // 형식은 유효(hex 128자)하지만 내용과 안 맞는 서명 → 서버 422(BR-SOL-04).
  await dialog.getByLabel('서명').fill('ab'.repeat(64));
  await dialog.getByRole('button', { name: '등록', exact: true }).click();
  await expect(dialog.getByText(/서명 검증에 실패했습니다/)).toBeVisible();
  // 입력은 유지된다 — 수정 후 재시도 가능.
  await expect(dialog.getByLabel('이름')).toHaveValue(name);
  await dialog.getByRole('button', { name: '취소' }).click();
});
