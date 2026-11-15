import { expect, test } from './fixtures';
import { apiToken } from './helpers';
import { SEED } from './seed-data';

/**
 * Solution global settings live-server e2e.
 *
 * An administrator changes the default prefix for batch-adding robot instances → it stays
 * after reopening → the robots screen's batch add dialog is prefilled with it. At the end
 * the seeded value is restored through the API, since the setting is global and other specs
 * see it.
 */

const KEY = 'batch.default_prefix.robot';
const SEEDED = 'RBT-';

test('the prefix default in settings prefills the batch add dialog', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const restore = async () => {
    await request.put(`/api/v1/settings/${KEY}`, { ...auth, data: { value: SEEDED } });
  };
  await restore();

  try {
    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: '설정', exact: true })).toBeVisible();
    // Exactly "로봇" (with the required mark): the charger ratio's label also starts with it.
    const robotField = page.getByRole('textbox', { name: /^로봇\s*\*?$/ });
    await expect(robotField).toHaveValue(SEEDED);
    // Save stays disabled while nothing has changed.
    await expect(page.getByRole('button', { name: '저장' })).toBeDisabled();
    await robotField.fill('e2e-RBT-');
    // The field previews the first serial the prefix makes.
    await expect(page.getByText('예: e2e-RBT-001')).toBeVisible();
    await page.getByRole('button', { name: '저장' }).click();
    await expect(page.getByText('설정을 저장했습니다.')).toBeVisible();

    await page.reload();
    await expect(robotField).toHaveValue('e2e-RBT-');

    // Robots screen: the seeded model's batch add dialog opens with the new default.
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
