import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { apiToken } from './helpers';
import { expect, test } from './fixtures';

const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/solution.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/solution.json');

/**
 * Stopping a solution (PROP-003 D5) from its detail header.
 *
 * The run state comes from a fleet this suite does not start, so the solution's reads and its stop
 * and confirm-stop calls are intercepted and answered like the server would; the seeded live
 * solution itself is never stopped, so other specs keep it.
 */
test('solution stop - a live solution stops gracefully, and an administrator can confirm a stop the fleet never did', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const list = await request.get('/api/v1/solutions?page=0&page_size=100', {
    headers: { authorization: `Bearer ${token}` },
  });
  const rows = ((await list.json()) as { items: Array<{ id: string; lifecycle: string }> }).items;
  const live = rows.find((r) => r.lifecycle === 'live');
  test.skip(!live, 'no live solution in the seed');
  const id = live!.id;

  let state = 'Running';
  let updatedAt = new Date().toISOString();
  const calls: Array<{ path: string; body: unknown }> = [];
  await page.route(new RegExp(`/api/v1/solutions/${id}(/stop|/confirm-stop)?$`), async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname;
    if (request.method() === 'POST') {
      calls.push({ path, body: request.postDataJSON() as unknown });
      state = path.endsWith('/confirm-stop') ? 'Stopped' : 'Stopping';
      updatedAt = new Date().toISOString();
    }
    const real = await route.fetch({ method: 'GET', url: request.url().replace(/\/(stop|confirm-stop)$/, '') });
    const body = { ...((await real.json()) as Record<string, unknown>), state, updated_at: updatedAt };
    return route.fulfill({ status: 200, headers: { ...real.headers(), etag: '"e2e"' }, json: body });
  });

  await page.goto(`/solutions/${id}`);
  await page.getByRole('button', { name: ko.detail.stop, exact: true }).click();

  const dialog = page.getByRole('dialog');
  // Live: finishing the work is the only way; "stop now" stays for a simulation.
  await expect(dialog.locator('[data-stop-mode="immediate"] input')).toBeDisabled();
  await dialog.getByRole('button', { name: ko.detail.stopDialog.submit }).click();
  await expect(dialog).toBeHidden();
  expect(calls).toEqual([{ path: `/api/v1/solutions/${id}/stop`, body: { mode: 'graceful' } }]);

  const band = page.locator('[data-stopping-band]');
  await expect(band).toContainText(ko.detail.stoppingBand.title);
  await expect(band).toContainText(ko.detail.stoppingBand.pending);

  await band.locator('[data-confirm-stop]').click();
  await page.getByRole('dialog').getByRole('button', { name: ko.detail.stoppingBand.confirm }).click();
  await expect(band).toHaveCount(0);
  expect(calls.at(-1)).toEqual({ path: `/api/v1/solutions/${id}/confirm-stop`, body: null });
});
