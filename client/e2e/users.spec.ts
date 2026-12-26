import { type Page } from '@playwright/test';
import { ADMIN_USER, apiToken, loginAs, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * User management live-server e2e. Assumptions and helpers: ./helpers.ts; cleanup: ./fixtures.ts.
 *
 * Flow: login → user CRUD → concurrent-edit 412 conflict (conflict message → re-read →
 * save again) → delete → status filter (listing soft-deleted users) → reserved username
 * rejected → self-delete guard.
 *
 * Cleanup: deleting a user is a soft delete (BR-SOL-05; the username stays taken so it
 * cannot be registered again). The last step of this spec checks exactly that, so the row
 * can go only through the `cleanup` fixture's force delete, never the product path.
 */

async function searchUsername(page: Page, username: string) {
  const search = page.getByPlaceholder('이름으로 검색…');
  await search.fill(username);
}

/**
 * The user form requires an organization (ADR-030). Pick an active one by name up front:
 * picking by position (nth) would quietly choose "unassigned" as soon as the option order
 * changes, and saving would be blocked.
 */
async function firstActiveOrganizationName(request: Parameters<typeof apiToken>[0]) {
  const token = await apiToken(request);
  const res = await request.get('/api/v1/organizations?page=0&page_size=50&sort=name:asc', {
    headers: { Authorization: `Bearer ${token}` },
  });
  const body = (await res.json()) as { items: Array<{ name: string; state: string }> };
  const active = body.items.find((o) => o.state === 'Active');
  expect(active, 'the user form needs at least one active organization').toBeTruthy();
  return active!.name;
}

test('user CRUD, 412 conflict and soft delete', async ({ page, request, cleanup }) => {
  const username = 'e2e-user';
  // The scenario ends in a soft delete, so the product path never removes this row.
  cleanup.track('users', username);
  // Fixed name, so first remove a row a crashed previous run left behind.
  await cleanup.reclaim();
  const orgName = await firstActiveOrganizationName(request);
  await page.goto('/master/users');
  await expect(page.getByRole('heading', { name: '사용자', exact: true })).toBeVisible();

  // Create.
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('사용자 추가')).toBeVisible();
  await dialog.getByLabel('사용자명').fill(username);
  await dialog.getByRole('textbox', { name: '비밀번호', exact: true }).fill('e2e-password');
  // A slip in the confirmation is caught in the form; nothing is sent.
  await dialog.getByRole('textbox', { name: '비밀번호 확인', exact: true }).fill('e2e-passwordx');
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog.getByText('두 값이 다릅니다')).toBeVisible();
  await dialog.getByRole('textbox', { name: '비밀번호 확인', exact: true }).fill('e2e-password');
  // The user form requires an organization (ADR-030). The schema is nullable, but this
  // screen's policy blocks saving without one.
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  // Confirm the pick actually reached the form: if the menu only closed and the value stayed
  // empty, the save would quietly go out as "unassigned".
  await expect(dialog.getByRole('combobox', { name: '조직' })).toHaveValue(orgName);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(page.getByText('생성되었습니다.')).toBeVisible();

  // Find it in the list by search (the default filter is active).
  await searchUsername(page, username);
  await expect(rowByName(page, username)).toBeVisible();

  // Inline card editing and the 412 conflict. There is no edit dialog: select the row, and
  // the card's edit button unlocks contact, role and organization.
  await rowByName(page, username).getByRole('gridcell', { name: username, exact: true }).click();
  await expect(page.getByRole('heading', { name: username })).toBeVisible();
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();

  // While the card is open, another session (the API) edits the same user first.
  const token = await apiToken(request);
  const auth = { Authorization: `Bearer ${token}` };
  const listRes = await request.get(
    `/api/v1/users?filter[username]=${encodeURIComponent(username)}`,
    { headers: auth },
  );
  const listed = (await listRes.json()) as { items: Array<{ id: string }> };
  expect(listed.items.length).toBe(1);
  const userId = listed.items[0].id;
  const getRes = await request.get(`/api/v1/users/${userId}`, { headers: auth });
  const etag = getRes.headers()['etag'];
  expect(etag, 'user GET returns an ETag').toBeTruthy();
  // PUT is a full replace, so leaving out the organization would clear the label. The card
  // would then re-read, fail the required check and block the save because of the empty
  // organization rather than the conflict flow.
  const current = (await getRes.json()) as { organization_id: string | null };
  const putRes = await request.put(`/api/v1/users/${userId}`, {
    headers: { ...auth, 'If-Match': etag },
    data: { username, role: 'Manager', organization_id: current.organization_id },
  });
  expect(putRes.status(), 'concurrent PUT succeeds').toBe(200);

  // Now save with stale state: a conflict toast, the draft is dropped and the card re-reads the latest.
  // The list's role filter carries the same name; the card's field comes after it.
  await page.getByRole('combobox', { name: '역할' }).last().click();
  await page.getByRole('option', { name: '매니저' }).click();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('다른 사용자가 이 항목을 먼저 수정했습니다')).toBeVisible();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(rowByName(page, username).getByText('매니저')).toBeVisible();

  // Edit again and save successfully. A user can grant roles only up to their own level; in
  // an Administrator session the Developer option cannot be picked and is marked locked.
  await page.getByTestId('detail-edit').click();
  // The list's role filter carries the same name; the card's field comes after it.
  await page.getByRole('combobox', { name: '역할' }).last().click();
  await expect(page.getByRole('option', { name: /개발자/ })).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByRole('option', { name: /개발자/ })).toContainText('잠김');
  // Why it is locked is said in the open list only, not under the field all the time.
  await expect(page.locator('[data-role-lock-note]')).toContainText('자기 등급 이하만');
  await page.getByRole('option', { name: '오퍼레이터' }).click();
  await expect(page.getByText('자기 등급 이하만')).toHaveCount(0);
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('저장되었습니다.')).toBeVisible();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(rowByName(page, username).getByText('오퍼레이터')).toBeVisible();

  // Soft delete and the status filter.
  await rowByName(page, username).getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제 확인')).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제되었습니다.')).toBeVisible();
  // It disappears under the default (active) filter.
  await expect(rowByName(page, username)).toHaveCount(0);
  // Switching the status filter to deleted shows the soft-deleted row.
  await page.getByRole('combobox', { name: '상태' }).click();
  await page.getByRole('option', { name: '삭제됨' }).click();
  await expect(rowByName(page, username)).toBeVisible();
  await expect(rowByName(page, username).getByText('삭제됨')).toBeVisible();
  // A deleted row cannot be deleted again, and the disabled button says why.
  const deleteButton = rowByName(page, username).getByRole('button', { name: '삭제' });
  await expect(deleteButton).toBeDisabled();
  await deleteButton.locator('xpath=ancestor::span[1]').hover();
  await expect(page.getByRole('tooltip')).toHaveText('이미 삭제된 계정입니다');
});

test('the form rejects a reserved username', async ({ page }) => {
  await page.goto('/master/users');
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('사용자명').fill('administrator');
  await dialog.getByRole('textbox', { name: '비밀번호', exact: true }).fill('e2e-password');
  await dialog.getByRole('textbox', { name: '비밀번호 확인', exact: true }).fill('e2e-password');
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog.getByText(/예약된 이름/)).toBeVisible();
  await dialog.getByRole('button', { name: '취소' }).click();
});

test('the delete icon on your own row is disabled', async ({ page }) => {
  await page.goto('/master/users');
  await searchUsername(page, ADMIN_USER);
  const adminRow = rowByName(page, ADMIN_USER);
  await expect(adminRow).toBeVisible();
  await expect(adminRow.getByRole('button', { name: '삭제' })).toBeDisabled();
  // Editing lives on the card, not the row; your own account is editable, so the edit button shows.
  await expect(adminRow.getByRole('button', { name: '편집' })).toHaveCount(0);
  await adminRow.getByRole('gridcell', { name: ADMIN_USER, exact: true }).click();
  await expect(page.getByTestId('detail-edit')).toBeVisible();
});

/** Fields without a contract are not drawn; fails if a "contract pending *" field or its legend comes back. */
test('fields without a contract do not show in the detail grid', async ({ page }) => {
  await page.goto('/master/users');
  await searchUsername(page, ADMIN_USER);
  await rowByName(page, ADMIN_USER).getByRole('gridcell', { name: ADMIN_USER, exact: true }).click();
  await expect(page.getByTestId('detail-edit')).toBeVisible();
  await expect(page.getByText('계약 준비 중')).toHaveCount(0);
  await expect(page.getByText('* 표시 항목은', { exact: false })).toHaveCount(0);
});

/**
 * Contact, password change, account lock and unlock, and user activity (the
 * `UserMasterDetail` mockup). Server contract: `contact`, `PUT /users/{id}/password`,
 * `PUT /users/{id}/lock`, `GET /users/{id}/activities`.
 *
 * Activity is what that account did: an administrator changing the password belongs to the
 * administrator's activity, so this account's activity shows the logins made directly
 * through the API.
 */
test('contact, password change, lock toggle and activity', async ({ page, request, cleanup }) => {
  const username = 'e2e-user-account';
  cleanup.track('users', username);
  await cleanup.reclaim();
  const orgName = await firstActiveOrganizationName(request);
  await page.goto('/master/users');

  // Create, with a contact and a note of two lines.
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('사용자명').fill(username);
  await dialog.getByLabel('연락처').fill('내선 1234');
  await dialog.getByRole('textbox', { name: '메모' }).fill('야간조 교대 책임\n지게차 면허 있음');
  await dialog.getByRole('textbox', { name: '비밀번호', exact: true }).fill('e2e-password');
  await dialog.getByRole('textbox', { name: '비밀번호 확인', exact: true }).fill('e2e-password');
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(page.getByText('생성되었습니다.')).toBeVisible();

  await searchUsername(page, username);
  await rowByName(page, username).getByRole('gridcell', { name: username, exact: true }).click();
  await expect(page.getByRole('heading', { name: username })).toBeVisible();
  await expect(page.getByText('내선 1234')).toBeVisible();
  // The note keeps its line breaks in the card.
  await expect(page.getByText('야간조 교대 책임')).toBeVisible();
  await expect(page.getByText('지게차 면허 있음')).toBeVisible();
  // Fields without a contract are not drawn.
  await expect(page.locator('[data-attr-pending]')).toHaveCount(0);

  // Password change: a mismatch is rejected; after a match only the new password logs in.
  await page.getByRole('button', { name: '비밀번호 변경' }).click();
  const pwDialog = page.getByRole('dialog');
  // Required labels carry `*`, which breaks an exact label-text match, so find by accessible name.
  const newPassword = pwDialog.getByRole('textbox', { name: '새 비밀번호', exact: true });
  const confirmPassword = pwDialog.getByRole('textbox', { name: '새 비밀번호 확인', exact: true });
  await newPassword.fill('e2e-new-password');
  await confirmPassword.fill('e2e-new-password-x');
  await pwDialog.getByRole('button', { name: '변경' }).click();
  await expect(pwDialog.getByText('두 값이 다릅니다')).toBeVisible();
  await confirmPassword.fill('e2e-new-password');
  await pwDialog.getByRole('button', { name: '변경' }).click();
  await expect(page.getByText('비밀번호를 변경했습니다.')).toBeVisible();

  const oldLogin = await request.post('/api/v1/auth/login', {
    data: { username, password: 'e2e-password' },
  });
  expect(oldLogin.ok(), 'the old password is rejected').toBeFalsy();
  const newLogin = await request.post('/api/v1/auth/login', {
    data: { username, password: 'e2e-new-password' },
  });
  expect(newLogin.status(), 'login with the new password').toBe(200);

  // Lock → login gets 423 → unlock.
  await page.getByRole('button', { name: '계정 잠금' }).click();
  await expect(page.getByText('계정을 잠갔습니다.')).toBeVisible();
  await expect(page.getByRole('button', { name: '잠금 해제' })).toBeVisible();
  const lockedLogin = await request.post('/api/v1/auth/login', {
    data: { username, password: 'e2e-new-password' },
  });
  expect(lockedLogin.status(), 'a locked account gets 423').toBe(423);
  await page.getByRole('button', { name: '잠금 해제' }).click();
  await expect(page.getByText('잠금을 해제했습니다.')).toBeVisible();
  await expect(page.getByRole('button', { name: '계정 잠금' })).toBeVisible();

  // Activity: the login category shows a failure and a success.
  const activity = page.getByTestId('user-activity');
  await activity.getByRole('group').getByRole('button', { name: '로그인' }).click();
  await expect(activity.getByText('로그인 실패')).toBeVisible();
  await expect(activity.getByRole('cell', { name: '실패', exact: true })).toBeVisible();
  await expect(activity.getByRole('cell', { name: '성공', exact: true }).first()).toBeVisible();
  // The permission category has nothing yet, so the empty-state text holds its place.
  await activity.getByRole('group').getByRole('button', { name: '권한' }).click();
  await expect(activity.getByText('해당 구분의 이력이 없습니다')).toBeVisible();
});

test('an activity history that cannot be read says why, and does not read as empty', async ({ page }) => {
  await page.route('**/api/v1/users/*/activities?*', (route) =>
    route.fulfill({ status: 500, json: { error: 'the history is locked' } }),
  );
  await page.goto('/master/users');
  await searchUsername(page, ADMIN_USER);
  await rowByName(page, ADMIN_USER).getByRole('gridcell', { name: ADMIN_USER, exact: true }).click();
  const activity = page.getByTestId('user-activity');
  await expect(activity.getByText('활동 이력을 불러오지 못했습니다: the history is locked')).toBeVisible();
  await expect(activity.getByText('해당 구분의 이력이 없습니다')).toHaveCount(0);
});

test('an activity history names what was done to fleets, software and settings, and to what', async ({ page }) => {
  const row = (id: number, action: string, target_type: string, target_id: string, detail: object) => ({
    id, kind: 'action', action, target_type, target_id, detail, created_at: '2026-12-26T10:00:00Z',
  });
  const items = [
    row(2, 'sw_instance.other_seen_stopped', 'sw_instance', '1234abcd-0000-4000-8000-000000000001', {
      action: 'start', host: 'fleet-1a', other: 'fleet-1b', other_install: 'b',
    }),
    row(1, 'setting.set', 'setting', '00000000-0000-0000-0000-000000000000', { key: 'e2e_key', before: 1, after: 2 }),
  ];
  await page.route('**/api/v1/users/*/activities?*', (route) =>
    route.fulfill({ json: { items, page: 0, page_size: 20, total: items.length } }),
  );
  await page.goto('/master/users');
  await searchUsername(page, ADMIN_USER);
  await rowByName(page, ADMIN_USER).getByRole('gridcell', { name: ADMIN_USER, exact: true }).click();
  const activity = page.getByTestId('user-activity');
  const word = activity.getByRole('row').filter({ hasText: '상대 관제가 멈춘 것을 확인함' });
  await expect(word).toContainText('설치본 · 1234abcd · host=fleet-1a · other=fleet-1b');
  const setting = activity.getByRole('row').filter({ hasText: '설정 변경' });
  await expect(setting).toContainText('key=e2e_key');
  // A setting is known by its key: its id says nothing.
  await expect(setting).not.toContainText('00000000');
});

test('you cannot lock your own account: the button is disabled', async ({ page }) => {
  await page.goto('/master/users');
  await searchUsername(page, ADMIN_USER);
  await rowByName(page, ADMIN_USER).getByRole('gridcell', { name: ADMIN_USER, exact: true }).click();
  await expect(page.getByRole('button', { name: '계정 잠금' })).toBeDisabled();
  await expect(page.getByRole('button', { name: '비밀번호 변경' })).toBeEnabled();
});

test('a person’s language opens with them: after a reload and on the next sign-in', async ({
  browser,
  request,
  cleanup,
}) => {
  const username = 'e2e-language';
  cleanup.track('users', username);
  await cleanup.reclaim();
  const token = await apiToken(request);
  const created = await request.post('/api/v1/users', {
    headers: { Authorization: `Bearer ${token}` },
    data: { username, password: 'e2e-password', role: 'Operator' },
  });
  expect(created.status(), await created.text()).toBe(201);

  // Its own browser context: the stored admin session must not be the one that changes.
  const context = await browser.newContext({ storageState: { cookies: [], origins: [] } });
  const page = await context.newPage();
  try {
    await loginAs(page, username, 'e2e-password');
    const switcher = page.getByRole('button', { name: /^언어/ });
    await switcher.click();
    const saved = page.waitForResponse((r) => r.url().endsWith('/auth/me/language') && r.status() === 204);
    await page.getByRole('menuitem', { name: 'English' }).click();
    await saved;
    await expect(page.getByRole('button', { name: /^Language/ })).toHaveText('EN');
    // The page says which language it is in, for a screen reader and the Korean line-break rule.
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');

    await page.reload();
    await expect(page.getByRole('button', { name: /^Language/ })).toHaveText('EN');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');

    // A new device: no saved session, so the sign-in page is Korean until the account says otherwise.
    await page.evaluate(() => localStorage.clear());
    await loginAs(page, username, 'e2e-password');
    await expect(page.getByRole('button', { name: /^Language/ })).toHaveText('EN');
  } finally {
    await context.close();
  }
});
