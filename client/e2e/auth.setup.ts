import { expect, test as setup } from '@playwright/test';
import { STORAGE_STATE, apiToken, loginAsAdmin } from './helpers';
import { forceDeletePath } from './fixtures';

/**
 * Auth setup project.
 *
 * Signs in as admin through the UI exactly once and saves the session (localStorage tokens)
 * to the storageState file. The chromium project inherits that file, so every spec starts
 * without logging in; see projects and dependencies in playwright.config.ts.
 *
 * Every spec starts from the same saved pair. The access token lasts `AUTH_ACCESS_TTL_SECS`
 * (900 s by default) and the client renews it with the saved refresh token; refresh is
 * stateless on the server (no revocation), so that token stays valid for every spec until
 * `AUTH_REFRESH_TTL_SECS` (7 days by default). Server-side revocation would need a re-login
 * per spec group.
 */
setup('saves the admin login session', async ({ page }) => {
  await loginAsAdmin(page);
  await page.context().storageState({ path: STORAGE_STATE });
});

/**
 * Confirms the force-delete path exists.
 *
 * If the server runs without `--features test-support`, every spec's cleanup fails quietly
 * with 404 and the dev DB fills up again. Stopping here beats passing the whole suite in that
 * state: when the setup project fails, no spec runs.
 *
 * Probes with a nonexistent uuid: 204 (idempotent) with the feature, 404 without it.
 */
setup('the test-support force-delete path exists', async ({ request }) => {
  const token = await apiToken(request);
  const res = await request.delete(
    forceDeletePath('solutions', '00000000-0000-0000-0000-000000000000'),
    { headers: { Authorization: `Bearer ${token}` } },
  );
  expect(
    res.status(),
    [
      'The Solution server has no test-support force-delete path.',
      'Running e2e without it leaves the data it creates in the dev DB.',
      '',
      '  cargo run -p probe-solution-server --bin solution-serve-test --features test-support,insecure-plaintext',
      '',
      'Run `solution-serve-test`, not `solution-serve`: the latter is the shipping binary and has no such path.',
    ].join('\n'),
  ).toBe(204);
});
