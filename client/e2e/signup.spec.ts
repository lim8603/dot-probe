import type { APIRequestContext, Browser, Page } from '@playwright/test';
import { apiToken, firstActiveOrganizationName, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * Asking for an account before signing in, and the administrator's answer, against a real Solution:
 * request → sign-in refused → activation → sign-in, and a request turned down whose username is free
 * again.
 */

const PASSWORD = 'e2e-signup-pw-1';

/** Runs `body` on a page without a session, as a person who has no account opens the console. */
async function withoutSession(browser: Browser, body: (page: Page) => Promise<void>) {
  const context = await browser.newContext({ storageState: { cookies: [], origins: [] } });
  try {
    await body(await context.newPage());
  } finally {
    await context.close();
  }
}

async function signIn(page: Page, username: string, password: string) {
  await page.getByLabel('아이디').fill(username);
  await page.getByLabel('비밀번호', { exact: true }).fill(password);
  await page.getByRole('button', { name: '로그인', exact: true }).click();
}

async function fillRequest(page: Page, username: string, contact = '') {
  await page.getByLabel('아이디').fill(username);
  await page.getByLabel('비밀번호', { exact: true }).fill(PASSWORD);
  await page.getByLabel('비밀번호 확인', { exact: true }).fill(PASSWORD);
  await page.getByLabel(/^연락처/).fill(contact);
}

const askThroughApi = (request: APIRequestContext, username: string, contact?: string) =>
  request.post('/api/v1/auth/signup', { data: { username, password: PASSWORD, contact } });

const shot = async (page: Page, name: string) => {
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}.png` });
};

test('an account asked for signs in once an administrator activates it', async ({ page, browser, request, cleanup }) => {
  const username = 'e2e-signup';
  const contact = '생산2팀 김하늘 · 내선 4021';
  cleanup.track('users', username);
  await cleanup.reclaim();
  const orgName = await firstActiveOrganizationName(request);

  await withoutSession(browser, async (guest) => {
    await guest.goto('/login');
    await guest.getByRole('link', { name: '계정 신청' }).click();
    await expect(guest.getByRole('heading', { name: '계정 신청' })).toBeVisible();

    // What the server would refuse is said in the form, and nothing is sent.
    let sent = 0;
    guest.on('request', (r) => {
      if (r.url().endsWith('/auth/signup')) sent += 1;
    });
    const send = guest.getByRole('button', { name: '신청', exact: true });
    await send.click();
    await expect(guest.getByText('필수 항목입니다')).toHaveCount(2);
    await fillRequest(guest, 'Administrator', contact);
    await guest.getByLabel('비밀번호 확인', { exact: true }).fill(`${PASSWORD}x`);
    await expect(guest.getByText(/예약된 이름/)).toBeVisible();
    await expect(guest.getByText('두 값이 다릅니다')).toBeVisible();
    await send.click();
    expect(sent).toBe(0);

    await fillRequest(guest, username, contact);
    await shot(guest, 'signup-form');
    await send.click();
    await expect(guest.getByRole('status')).toContainText(`관리자가 활성화하면 「${username}」 아이디로 로그인할 수 있습니다`);
    await shot(guest, 'signup-done');

    await guest.getByRole('link', { name: '로그인 화면으로' }).click();
    // Whether the account exists is told only to one who knows its password.
    await signIn(guest, username, 'wrong-password');
    await expect(guest.getByRole('alert')).toHaveText('아이디 또는 비밀번호가 맞지 않습니다');
    await signIn(guest, username, PASSWORD);
    await expect(guest.getByRole('alert')).toContainText('활성화를 기다리는 계정입니다');
    await shot(guest, 'signup-login-refused');
  });

  // The administrator: the default list leaves the account out, and the title says one waits.
  await page.goto('/master/users');
  await expect(rowByName(page, 'admin').first()).toBeVisible();
  await expect(rowByName(page, username)).toHaveCount(0);
  const waiting = page.getByTestId('users-waiting');
  await expect(waiting).toContainText(/활성화 대기 \d+건/);
  await shot(page, 'signup-users-waiting');
  // The filters in the way go: a name search left behind would show an empty list.
  await page.getByPlaceholder('이름으로 검색…').fill('admin');
  await waiting.click();
  await expect(page.getByPlaceholder('이름으로 검색…')).toHaveValue('');
  await expect(page.getByRole('combobox', { name: '상태' })).toHaveText('대기');
  const row = rowByName(page, username);
  await expect(row.getByText('대기', { exact: true })).toBeVisible();
  // It holds no role yet, whatever its row says.
  await expect(row.getByText('오퍼레이터')).toHaveCount(0);

  await row.getByRole('gridcell', { name: username, exact: true }).click();
  await expect(page.getByRole('heading', { name: username })).toBeVisible();
  await expect(page.getByText(contact)).toBeVisible();
  await expect(page.getByTestId('detail-edit')).toHaveCount(0);
  await expect(page.getByRole('button', { name: '계정 잠금' })).toHaveCount(0);
  await expect(page.getByTestId('user-permission-matrix')).toHaveCount(0);
  await shot(page, 'signup-detail');

  await page.getByRole('button', { name: '활성화', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: '활성화', exact: true }).click();
  await expect(dialog.getByText('조직을 선택하세요')).toBeVisible();
  await dialog.getByRole('combobox', { name: '역할' }).click();
  await expect(page.getByRole('option', { name: /개발자/ })).toHaveAttribute('aria-disabled', 'true');
  await page.getByRole('option', { name: '매니저' }).click();
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  await shot(page, 'signup-activate');
  await dialog.getByRole('button', { name: '활성화', exact: true }).click();
  await expect(page.getByText(`${username} 계정을 활성화했습니다.`)).toBeVisible();
  await expect(rowByName(page, username)).toHaveCount(0);

  // It is an account like any other now, with the role and the organization it was given.
  await page.getByRole('combobox', { name: '상태' }).click();
  await page.getByRole('option', { name: '활성', exact: true }).click();
  await page.getByPlaceholder('이름으로 검색…').fill(username);
  await expect(rowByName(page, username).getByText('매니저')).toBeVisible();
  // It is still the row picked, so its detail is open again with it.
  await expect(page.getByTestId('detail-edit')).toBeVisible();
  await expect(page.getByTestId('user-permission-matrix')).toBeVisible();

  await withoutSession(browser, async (guest) => {
    await guest.goto('/login');
    await signIn(guest, username, PASSWORD);
    await guest.waitForURL('**/fleet');
    // The page for asking is not for one who is signed in.
    await guest.goto('/signup');
    await guest.waitForURL('**/fleet');
  });
});

test('a request turned down removes the account, and its username can be asked for again', async ({
  page,
  browser,
  request,
  cleanup,
}) => {
  const username = 'e2e-signup-refused';
  cleanup.track('users', username);
  await cleanup.reclaim();
  expect((await askThroughApi(request, username, '모르는 사람')).status()).toBe(201);

  // While it waits its name is taken, which the form says under the field.
  await withoutSession(browser, async (guest) => {
    await guest.goto('/signup');
    await fillRequest(guest, username);
    await guest.getByRole('button', { name: '신청', exact: true }).click();
    await expect(guest.getByText(/이미 쓰는 사용자명입니다/)).toBeVisible();
    await expect(guest.getByLabel('아이디')).toHaveAttribute('aria-invalid', 'true');
    // Another name is another question.
    await guest.getByLabel('아이디').fill(`${username}-2`);
    await expect(guest.getByText(/이미 쓰는 사용자명입니다/)).toHaveCount(0);
  });

  await page.goto('/master/users');
  await page.getByTestId('users-waiting').click();
  await rowByName(page, username).getByRole('gridcell', { name: username, exact: true }).click();
  await page.getByRole('button', { name: '거절', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('같은 아이디로 다시 신청할 수 있습니다');
  await shot(page, 'signup-refuse');
  await dialog.getByRole('button', { name: '거절', exact: true }).click();
  await expect(rowByName(page, username)).toHaveCount(0);

  // The row is gone, not kept as deleted.
  const token = await apiToken(request);
  const listed = await request.get(`/api/v1/users?filter[username]=${username}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  expect(((await listed.json()) as { total: number }).total).toBe(0);
  expect((await askThroughApi(request, username)).status()).toBe(201);

  // What the administrator did reads in words in their own history.
  await page.getByRole('combobox', { name: '상태' }).click();
  await page.getByRole('option', { name: '활성', exact: true }).click();
  await rowByName(page, 'admin').getByRole('gridcell', { name: 'admin', exact: true }).click();
  await expect(
    page.getByTestId('user-activity').getByRole('row').filter({ hasText: '계정 신청 거절' }).filter({ hasText: `username=${username}` }).first(),
  ).toBeVisible();
});

test('a request the server has no room for says so and keeps what was typed', async ({ browser }) => {
  await withoutSession(browser, async (guest) => {
    await guest.route('**/api/v1/auth/signup', (route) =>
      route.fulfill({
        status: 429,
        json: { error: 'full', reason_code: 'auth.signups_full', reason_params: { max: '100' } },
      }),
    );
    await guest.goto('/signup');
    await fillRequest(guest, 'e2e-signup-full', '내선 1');
    await guest.getByRole('button', { name: '신청', exact: true }).click();
    await expect(guest.getByRole('alert')).toContainText('활성화를 기다리는 계정이 100개라 더 신청할 수 없습니다');
    await expect(guest.getByLabel(/^연락처/)).toHaveValue('내선 1');
  });
});
