import { expect, test } from './fixtures';
import { apiToken } from './helpers';
import { SEED } from './seed-data';

/**
 * 솔루션 전역 설정 (TASK-176 ⑨ · Master #190 판정 8) 실서버 E2E.
 *
 * 관리자가 로봇 인스턴스 일괄 추가 접두어 기본값을 바꾸면 → 저장 뒤 다시 열어도 남고 →
 * 로봇 화면의 일괄 추가 다이얼로그가 그 값으로 미리 채워진다. 끝에 API 로 시드 값을
 * 되돌린다 — 다른 spec(robots)이 `RBT-` 를 전제한다.
 */

const KEY = 'batch.default_prefix.robot';
const SEEDED = 'RBT-';

test('설정의 접두어 기본값이 일괄 추가 다이얼로그를 미리 채운다', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const restore = async () => {
    await request.put(`/api/v1/settings/${KEY}`, { ...auth, data: { value: SEEDED } });
  };
  await restore();

  try {
    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: '설정', exact: true })).toBeVisible();
    const robotField = page.getByLabel('로봇 인스턴스');
    await expect(robotField).toHaveValue(SEEDED);
    // 바뀐 것이 없으면 저장이 잠긴다.
    await expect(page.getByRole('button', { name: '저장' })).toBeDisabled();
    await robotField.fill('e2e-RBT-');
    await page.getByRole('button', { name: '저장' }).click();
    await expect(page.getByText('설정을 저장했습니다.')).toBeVisible();

    await page.reload();
    await expect(page.getByLabel('로봇 인스턴스')).toHaveValue('e2e-RBT-');

    // 로봇 화면 — 시드 모델의 인스턴스 일괄 추가 다이얼로그가 새 기본값으로 열린다.
    await page.goto('/master/robots');
    await page.getByPlaceholder('모델명으로 검색…').fill(SEED.robotModel);
    await page.getByRole('gridcell', { name: SEED.robotModel, exact: true }).click();
    await expect(page.getByRole('heading', { name: '개체', exact: true })).toBeVisible();
    await page.getByRole('button', { name: '추가' }).last().click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByText('개체 추가 · ')).toBeVisible();
    await expect(dialog.getByLabel('시리얼 접두어')).toHaveValue('e2e-RBT-');
    await expect(dialog.getByText('기본값은 설정에서 바꿉니다', { exact: false })).toBeVisible();
    await dialog.getByRole('button', { name: '취소' }).click();
  } finally {
    await restore();
  }
});
