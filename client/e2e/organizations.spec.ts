import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * Organization single-master (pattern A) live-server e2e. Assumptions and helpers:
 * ./helpers.ts; cleanup: ./fixtures.ts.
 *
 * Flow: name-required check → create (name, code, location) → row appears → edit (rename)
 * → API confirms the label values → delete → row disappears.
 *
 * Success is judged by the dialog closing and the row appearing or disappearing rather than
 * by toasts, since toasts from back-to-back creates and deletes overlap and trip strict mode.
 */

test('organization CRUD: required check, create, edit, delete, label binding', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-org';
  const renamed = `${name}-renamed`;
  const code = 'E2E-ORG';
  // Deleting through the UI at the end is what this test checks, but a failure before that
  // leaves the organization behind; track both names so it is removed wherever the run stops.
  cleanup.track('organizations', name);
  cleanup.track('organizations', renamed);
  // Fixed names, so first remove rows a crashed previous run left behind.
  await cleanup.reclaim();
  await page.goto('/master/organizations');
  await expect(page.getByRole('heading', { name: '조직', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // Name and code are required; the state is not asked, as a new organization starts active.
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('조직 추가')).toBeVisible();
  await expect(dialog.getByLabel('상태')).toHaveCount(0);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();

  // Create (name, code, location): the added organization is selected and its card opens.
  await dialog.getByLabel('코드').fill(code);
  await dialog.getByLabel('위치').fill('경기 이천 · 3동');
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByTestId('detail-edit')).toBeVisible();

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();

  // Edit (rename). Editing happens inside the card, so the row has no edit icon.
  await expect(rowByName(page, name).getByRole('button', { name: '편집' })).toHaveCount(0);
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await page.getByRole('textbox', { name: '이름', exact: true }).fill(renamed);
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(renamed);
  await expect(rowByName(page, renamed)).toBeVisible();

  // API check: the label values are bound as entered.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/organizations?filter[code]=${encodeURIComponent(code)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{ id: string; name: string; code: string; location: string }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0]).toMatchObject({
    name: renamed,
    code,
    location: '경기 이천 · 3동',
  });

  // Cleanup: delete.
  await rowByName(page, renamed).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, renamed)).toHaveCount(0);
});

/**
 * Organization label threading (ADR-030).
 *
 * Guards what holds only on screen; the server contract is covered by the server
 * integration tests. This follows the order a person goes through: attach the label → see
 * it in the stats → try to delete and get the reason and the alternative → fold it to
 * inactive.
 */
test('organization label threading: stats, delete refusal reason, switch to inactive', async ({ page, cleanup }) => {
  const orgName = 'e2e-thread-org';
  const mapName = 'e2e-thread-map';
  // Even a full run cannot delete the organization (a remaining reference folding it to
  // inactive is the scenario), so the fixture must remove both rows.
  cleanup.track('organizations', orgName);
  cleanup.track('maps', mapName);
  // Fixed names, so first remove rows a crashed previous run left behind.
  await cleanup.reclaim();

  // Create the organization.
  await page.goto('/master/organizations');
  const dialog = page.getByRole('dialog');
  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(orgName);
  await dialog.getByLabel('코드').fill('E2E-THREAD');
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // The added organization is already selected.
  await page.getByPlaceholder('이름으로 검색…').fill(orgName);
  await expect(rowByName(page, orgName)).toBeVisible();
  // No stats before a selection; "this organization's data" appears once the detail opens.
  await expect(page.getByText('이 조직의 데이터')).toBeVisible();
  // Every stat card shows even at 0: without the card, "none yet" and "could not count" look
  // the same. Match by entity key, not text, since the labels overlap the SideNav and change
  // with the language.
  // 10 = the 8 threaded entities (ADR-030) + protocols (ADR-063) + software (installed copies, ADR-046).
  await expect(page.locator('[data-org-stat]')).toHaveCount(10);

  // Attach the label to a background, through Add with a blank background.
  await page.goto('/master/backgrounds');
  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByRole('radio', { name: '빈 배경' }).click();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(mapName);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  await dialog.getByLabel('폭 (m)').fill('10');
  await dialog.getByLabel('높이 (m)').fill('10');
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(page.getByText('빈 배경이 v1 로 만들어졌습니다.')).toBeVisible({ timeout: 30_000 });
  await expect(dialog).toBeHidden();

  // The organization filter actually filters.
  await page.getByRole('combobox', { name: '조직' }).click();
  await page.getByRole('option', { name: orgName }).click();
  await expect(rowByName(page, mapName)).toBeVisible();

  // Delete refusal: the reason and the alternative show together.
  await page.goto('/master/organizations');
  await page.getByPlaceholder('이름으로 검색…').fill(orgName);
  await rowByName(page, orgName).getByRole('button', { name: '삭제' }).click();
  await expect(dialog.getByText('이 조직을 참조하는 데이터가 있어 삭제할 수 없습니다')).toBeVisible();
  // The screen says what is blocking; without it a person would search every screen.
  await expect(dialog.getByText('참조 중인 데이터')).toBeVisible();
  await expect(dialog.locator('[data-org-ref="maps"]')).toBeVisible();

  // Alternative: switch to inactive.
  await dialog.getByRole('button', { name: '비활성으로 전환' }).click();
  await expect(dialog).toBeHidden();
  // Row and detail chips carry the state; the strip under the detail header carries the current reason (cannot be assigned to new data).
  await expect(rowByName(page, orgName).getByText('비활성')).toBeVisible();
  await rowByName(page, orgName).click();
  await expect(page.getByTestId('organization-inactive-notice')).toContainText('새로운 데이터에 이 조직을 지정할 수 없습니다');

  // The `cleanup` fixture does the cleanup: inline, one failing assertion above would skip
  // it and leave rows behind.
});
