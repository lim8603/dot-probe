import type { APIRequestContext, Browser, Page } from '@playwright/test';
import { apiToken, E2E_BASE_URL, laterFilesOf } from './helpers';
import { expect, test } from './fixtures';

/**
 * The console's language around signing in, against a real Solution: the browser's own before anyone
 * signs in, the one picked there from then on, and the account's while its owner is signed in.
 */

const PASSWORD = 'e2e-first-language-pw-1';

/** Runs `body` on a page without a session, in a browser set to `locale`. */
async function inBrowserOf(browser: Browser, locale: string, body: (page: Page) => Promise<void>) {
  const context = await browser.newContext({ locale, storageState: { cookies: [], origins: [] } });
  try {
    await body(await context.newPage());
  } finally {
    await context.close();
  }
}

/** The sign-in page's title, by console language. */
const TITLE = { ko: '로그인', en: 'Sign in', zh: '登录' } as const;

async function expectSignInIn(page: Page, lang: keyof typeof TITLE) {
  await expect(page.getByRole('heading', { name: TITLE[lang], exact: true })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', lang);
}

const switcher = (page: Page) => page.getByRole('button', { name: /^(언어|Language|语言) — / });

async function pick(page: Page, label: string) {
  await switcher(page).click();
  await page.getByRole('menuitem', { name: label }).click();
}

/** Signs in on the page as it stands, whichever language it is in. */
async function signIn(page: Page, username: string, password = PASSWORD) {
  await page.locator('form input').nth(0).fill(username);
  await page.locator('form input').nth(1).fill(password);
  await page.locator('form button[type=submit]').click();
}

async function createOperator(request: APIRequestContext, username: string) {
  const created = await request.post('/api/v1/users', {
    headers: { Authorization: `Bearer ${await apiToken(request)}` },
    data: { username, password: PASSWORD, role: 'Operator' },
  });
  expect(created.status(), await created.text()).toBe(201);
}

const shot = async (page: Page, name: string) => {
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}.png` });
};

for (const [locale, lang] of [
  ['ko-KR', 'ko'],
  ['en-GB', 'en'],
  ['zh-TW', 'zh'],
  ['fr-FR', 'en'],
] as const) {
  test(`a browser set to ${locale} opens in ${lang} and shows no other language first`, async ({ browser }) => {
    await inBrowserOf(browser, locale, async (page) => {
      // Collects every title the page shows, from its first render on.
      await page.addInitScript(() => {
        const seen: string[] = [];
        Object.assign(window, { __titles: seen });
        new MutationObserver(() => {
          const title = document.querySelector('h5')?.textContent;
          if (title && seen.at(-1) !== title) seen.push(title);
        }).observe(document, { childList: true, subtree: true, characterData: true });
      });
      await page.goto('/login');
      await expectSignInIn(page, lang);
      expect(await page.evaluate(() => (window as unknown as { __titles: string[] }).__titles)).toEqual([TITLE[lang]]);
      await shot(page, `login-${locale}`);

      await page.goto('/signup');
      await expect(switcher(page)).toHaveText(lang.toUpperCase());
      await expect(page.locator('html')).toHaveAttribute('lang', lang);
      await shot(page, `signup-${locale}`);
    });
  });
}

test('a language whose texts do not load leaves the page in Korean and says so', async ({ browser }) => {
  await inBrowserOf(browser, 'en-US', async (page) => {
    const [texts] = await laterFilesOf(page, '/login', 'locales/en', ['src/locales/en/index.ts']);
    await page.route((url) => url.pathname === `/${texts}`, (route) => route.abort());
    await page.goto('/login');
    await expectSignInIn(page, 'ko');
    await expect(switcher(page)).toHaveText('KO');
  });
});

test('a language whose texts fail once turns on all the same', async ({ browser }) => {
  await inBrowserOf(browser, 'en-US', async (page) => {
    const [texts] = await laterFilesOf(page, '/login', 'locales/en', ['src/locales/en/index.ts']);
    let asked = 0;
    await page.route(
      (url) => url.pathname === `/${texts}`,
      (route) => ((asked += 1) === 1 ? route.abort('connectionrefused') : route.continue()),
    );
    await page.goto('/login');
    await expectSignInIn(page, 'en');
    expect(asked).toBeGreaterThan(1);
  });
});

/** Which requests are for the texts of `lang`: files of their own on the development server, one in a build. */
async function textsOf(page: Page, lang: string) {
  const html = await (await page.request.get(`${E2E_BASE_URL}/login`)).text();
  const list = /id="later-files">(.*?)<\/script>/s.exec(html)?.[1];
  const built = list ? (JSON.parse(list) as Record<string, string[]>)[`locales/${lang}`] : null;
  return (url: URL) => (built ? built.includes(url.pathname.slice(1)) : url.pathname.includes(`/locales/${lang}/`));
}

/** Holds every answer for the texts of `lang` until the returned function is called. */
async function heldTexts(page: Page, lang: string) {
  let release = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  await page.route(await textsOf(page, lang), async (route) => {
    await released;
    await route.continue();
  });
  return release;
}

/** Past the console's own wait for a language, short of two of them. */
const ONE_WAIT = { timeout: 7_000 };

test('a language whose texts do not answer keeps no one from the sign-in page, and turns on when they come', async ({
  browser,
}) => {
  await inBrowserOf(browser, 'en-US', async (page) => {
    const release = await heldTexts(page, 'en');
    await page.goto('/login', { waitUntil: 'commit' });
    await expect(page.getByRole('heading', { name: TITLE.ko, exact: true })).toBeVisible(ONE_WAIT);
    await page.locator('form input').nth(0).fill('someone');
    release();
    await expectSignInIn(page, 'en');
    await expect(page.locator('form input').nth(0)).toHaveValue('someone');
  });
});

test('a language picked while another does not answer stays when the other comes', async ({ browser }) => {
  await inBrowserOf(browser, 'en-US', async (page) => {
    const release = await heldTexts(page, 'en');
    await page.goto('/login', { waitUntil: 'commit' });
    await expect(switcher(page)).toBeVisible(ONE_WAIT);
    await pick(page, '中文');
    await expectSignInIn(page, 'zh');
    const english = await textsOf(page, 'en');
    const came = page.waitForResponse((r) => english(new URL(r.url())));
    release();
    await came;
    await page.waitForTimeout(500);
    await expectSignInIn(page, 'zh');
  });
});

test('a language picked before signing in stays with the browser, and what was typed stays too', async ({ browser }) => {
  await inBrowserOf(browser, 'ko-KR', async (page) => {
    await page.goto('/login');
    await expectSignInIn(page, 'ko');
    await page.locator('form input').nth(0).fill('someone');
    await pick(page, '中文');
    await expectSignInIn(page, 'zh');
    await expect(page.locator('form input').nth(0)).toHaveValue('someone');
    await page.reload();
    await expectSignInIn(page, 'zh');

    // The page that asks for an account has the same button and keeps the same pick.
    await page.goto('/signup');
    await expect(switcher(page)).toHaveText('ZH');
    await pick(page, 'English');
    await expect(switcher(page)).toHaveText('EN');
    await page.goto('/login');
    await expectSignInIn(page, 'en');
  });
});

test('why a sign-in or a request was refused turns over with the page', async ({ browser }) => {
  await inBrowserOf(browser, 'ko-KR', async (page) => {
    await page.goto('/login');
    await signIn(page, 'e2e-first-language-nobody', 'wrong');
    const said = page.getByRole('alert');
    await expect(said).toHaveText('아이디 또는 비밀번호가 맞지 않습니다');
    await pick(page, 'English');
    await expectSignInIn(page, 'en');
    await expect(said).toBeVisible();
    await expect(said).not.toContainText(/[가-힣]/);

    await page.route('**/api/v1/auth/signup', (route) =>
      route.fulfill({ status: 409, json: { error: 'taken', reason_code: 'user.username_taken', reason_params: {} } }),
    );
    await page.goto('/signup');
    const fields = page.locator('form input');
    await fields.nth(0).fill('e2e-first-language-taken');
    await fields.nth(1).fill(PASSWORD);
    await fields.nth(2).fill(PASSWORD);
    await page.locator('form button[type=submit]').click();
    await expect(fields.nth(0)).toHaveAttribute('aria-invalid', 'true');
    await pick(page, '한국어');
    await expect(page.getByText(/이미 쓰는 사용자명입니다/)).toBeVisible();
  });
});

test('signing out of a restored session shows no word of the sign-in page in the language of who left', async ({
  browser,
  request,
  cleanup,
}) => {
  const username = 'e2e-first-language-left';
  cleanup.track('users', username);
  await cleanup.reclaim();
  await createOperator(request, username);

  await inBrowserOf(browser, 'zh-CN', async (page) => {
    await page.goto('/login');
    await signIn(page, username);
    await page.waitForURL('**/fleet');
    const saved = page.waitForResponse((r) => r.url().endsWith('/auth/me/language') && r.status() === 204);
    await pick(page, '한국어');
    await saved;
    // Opened again the page has fetched the account's language alone, and the browser's comes late.
    await page.route(await textsOf(page, 'zh'), async (route) => {
      await new Promise((resolve) => setTimeout(resolve, 1_500));
      await route.continue();
    });
    await page.addInitScript(() => {
      const seen: string[] = [];
      Object.assign(window, { __titles: seen });
      new MutationObserver(() => {
        const title = location.pathname === '/login' ? document.querySelector('h5')?.textContent : null;
        if (title && seen.at(-1) !== title) seen.push(title);
      }).observe(document, { childList: true, subtree: true, characterData: true });
    });
    await page.reload();
    await expect(switcher(page)).toHaveText('KO');

    await page.getByRole('button', { name: username }).click();
    await page.getByRole('menuitem', { name: '로그아웃' }).click();
    await expectSignInIn(page, 'zh');
    expect(await page.evaluate(() => (window as unknown as { __titles: string[] }).__titles)).toEqual([TITLE.zh]);
    await expect(page.locator('form input').first()).toBeFocused();
  });
});

test('signing out while the browser’s language does not answer still brings the sign-in page', async ({
  browser,
  request,
  cleanup,
}) => {
  const username = 'e2e-first-language-held';
  cleanup.track('users', username);
  await cleanup.reclaim();
  await createOperator(request, username);

  await inBrowserOf(browser, 'zh-CN', async (page) => {
    await page.goto('/login');
    await signIn(page, username);
    await page.waitForURL('**/fleet');
    const saved = page.waitForResponse((r) => r.url().endsWith('/auth/me/language') && r.status() === 204);
    await pick(page, '한국어');
    await saved;
    const release = await heldTexts(page, 'zh');
    await page.reload();
    await expect(switcher(page)).toHaveText('KO');

    await page.getByRole('button', { name: username }).click();
    await page.getByRole('menuitem', { name: '로그아웃' }).click();
    await page.waitForURL('**/login');
    await expect(page.getByRole('heading', { name: TITLE.ko, exact: true })).toBeVisible(ONE_WAIT);
    release();
    await expectSignInIn(page, 'zh');
  });
});

test('an account without a language keeps the one it signed in with', async ({ browser, request, cleanup }) => {
  const username = 'e2e-first-language-none';
  cleanup.track('users', username);
  await cleanup.reclaim();
  await createOperator(request, username);

  await inBrowserOf(browser, 'fr-FR', async (page) => {
    await page.goto('/login');
    await expectSignInIn(page, 'en');
    await pick(page, '中文');
    await expectSignInIn(page, 'zh');
    await signIn(page, username);
    await page.waitForURL('**/fleet');
    await expect(switcher(page)).toHaveText('ZH');
    await page.reload();
    await expect(switcher(page)).toHaveText('ZH');
    await expect(page.locator('html')).toHaveAttribute('lang', 'zh');
  });
});

test('the language of an account wins while it is signed in, and leaves with it', async ({ browser, request, cleanup }) => {
  const username = 'e2e-first-language-own';
  cleanup.track('users', username);
  await cleanup.reclaim();
  await createOperator(request, username);

  await inBrowserOf(browser, 'en-US', async (page) => {
    await page.goto('/login');
    await signIn(page, username);
    await page.waitForURL('**/fleet');
    await expect(switcher(page)).toHaveText('EN');
    const saved = page.waitForResponse((r) => r.url().endsWith('/auth/me/language') && r.status() === 204);
    await pick(page, '한국어');
    await saved;
    await expect(switcher(page)).toHaveText('KO');

    // The next person at this browser finds it as it was, not in the language of who left.
    await page.getByRole('button', { name: username }).click();
    await page.getByRole('menuitem', { name: '로그아웃' }).click();
    await page.waitForURL('**/login');
    await expectSignInIn(page, 'en');
    await page.reload();
    await expectSignInIn(page, 'en');

    await signIn(page, username);
    await page.waitForURL('**/fleet');
    await expect(switcher(page)).toHaveText('KO');
    await expect(page.locator('html')).toHaveAttribute('lang', 'ko');
  });
});
