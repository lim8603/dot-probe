import { apiToken } from './helpers';
import { publishBackgroundVersion } from './background';
import { createRelease, createSeries, developerToken, dropSeries, serverUsesFixtureKey } from './software';
import { expect, test } from './fixtures';

/**
 * A solution chooses the fleet installs it runs on (ADR-082), against the real server.
 *
 * Flow: the create dialog's fleet fields (redundancy needs two, the pair is made) -> an install
 * of that pair refused alone, on its own field -> the detail names the fleet and "Change fleet"
 * turns redundancy off -> an install's console address is where the console reaches the fleet.
 *
 * The installs are ledger rows with no fleet behind them: nothing here starts a solution.
 */
test('fleet choice - redundancy, a refused install on its field, change fleet, console address', async ({
  page,
  request,
  cleanup,
}) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    'server not started with the e2e fixture OTA_PUBLIC_KEY; see software.ts',
  );
  const mapName = 'e2e-fleet-bg';
  const solName = 'e2e-fleet';
  const orgName = 'e2e-fleet-org';
  cleanup.track('solutions', solName);
  cleanup.track('maps', mapName);
  cleanup.track('organizations', orgName);
  await cleanup.reclaim();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const dev = { headers: { Authorization: `Bearer ${(await developerToken(request))!}` } };
  expect((await request.post('/api/v1/organizations', { ...auth, data: { name: orgName } })).ok()).toBeTruthy();
  const map = (await (await request.post('/api/v1/maps', { ...auth, data: { name: mapName } })).json()) as {
    id: string;
  };
  await publishBackgroundVersion(request, auth, map.id);

  const seriesId = await createSeries(request, 'e2e-fleet-pkg');
  const installs: Record<'a' | 'b', string> = { a: '', b: '' };
  try {
    const releaseId = await createRelease(request, seriesId, '1.0.0');
    const release = (await (await request.get(`/api/v1/sw-releases/${releaseId}`, dev)).json()) as {
      artifacts: { id: string }[];
    };
    for (const key of ['a', 'b'] as const) {
      const created = await request.post('/api/v1/sw-instances', {
        ...dev,
        data: {
          artifact_id: release.artifacts[0].id,
          host_name: `e2e-fleet-host-${key}`,
          host_address: `10.9.9.${key === 'a' ? 1 : 2}`,
          organization_id: null,
        },
      });
      expect(created.status(), await created.text()).toBe(201);
      installs[key] = ((await created.json()) as { id: string }).id;
    }
    const label = (key: 'a' | 'b') => `e2e-fleet-pkg 1.0.0 · e2e-fleet-host-${key}`;
    // A select's accessible name carries its shown value, so the fleet combos are found by place.
    const fleetCombo = (n: number) => page.getByRole('dialog').getByTestId('solution-fleet').getByRole('combobox').nth(n);

    // (1) Create: the server's fleet address until redundancy is on; then two fields and no "Add" until both are chosen.
    const dialog = page.getByRole('dialog');
    await page.goto('/solutions');
    await page.getByRole('button', { name: '추가' }).click();
    await expect(fleetCombo(0)).toContainText('서버 설정 주소');
    await dialog.getByLabel('이름').fill(solName);
    await dialog.getByLabel('조직').click();
    await page.getByRole('option', { name: orgName }).click();
    await dialog.getByRole('combobox', { name: '배경', exact: true }).click();
    await page.getByRole('option', { name: mapName }).click();
    await dialog.getByLabel('이중화').click();
    await expect(dialog.getByText('이중화는 관제 둘을 골라야 합니다')).toBeVisible();
    await expect(dialog.getByRole('button', { name: '추가', exact: true })).toBeDisabled();
    await fleetCombo(0).click();
    await page.getByRole('option', { name: label('a') }).click();
    await fleetCombo(1).click();
    await page.getByRole('option', { name: label('b') }).click();
    await dialog.getByRole('button', { name: '추가', exact: true }).click();
    await expect(dialog).toBeHidden();

    const list = (await (
      await request.get(`/api/v1/solutions?filter[name]=${encodeURIComponent(solName)}`, auth)
    ).json()) as { items: Array<{ id: string; fleet_sw_instance_id?: string; fleet_backup_sw_instance_id?: string }> };
    const created = list.items[0];
    expect(created.fleet_sw_instance_id).toBe(installs.a);
    expect(created.fleet_backup_sw_instance_id).toBe(installs.b);

    // (2) The pair's standby cannot run another solution alone: the field says whose pair it is.
    await page.getByRole('button', { name: '추가' }).click();
    await fleetCombo(0).click();
    await page.getByRole('option', { name: new RegExp(label('b')) }).click();
    await expect(dialog.getByText(`${solName} 이중화 짝의 대기 관제입니다`, { exact: false })).toBeVisible();
    await expect(dialog.getByRole('button', { name: '추가', exact: true })).toBeDisabled();
    await dialog.getByRole('button', { name: '취소' }).click();

    // (3) The detail names the fleet; "Change fleet" (a stopped draft) turns redundancy off.
    await page.goto(`/solutions/${created.id}`);
    await expect(page.getByTestId('solution-fleet-attr')).toHaveText(`이중화 · 메인 ${label('a')}`);
    await expect(page.getByTestId('solution-fleet-mode')).toHaveText('이중화');
    await page.getByTestId('solution-fleet-change').click();
    await dialog.getByLabel('이중화').click();
    await dialog.getByRole('button', { name: '저장' }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByTestId('solution-fleet-mode')).toHaveText('단독');
    const saved = (await (await request.get(`/api/v1/solutions/${created.id}`, auth)).json()) as {
      fleet_sw_instance_id?: string;
      fleet_backup_sw_instance_id?: string | null;
    };
    expect(saved.fleet_sw_instance_id).toBe(installs.a);
    expect(saved.fleet_backup_sw_instance_id ?? null).toBeNull();

    // (4) The console reaches the fleet at the install's console address once it is written.
    const console = async () =>
      ((await (await request.get(`/api/v1/solutions/${created.id}/fleet-console`, auth)).json()) as { urls: string[] })
        .urls;
    expect(await console()).toEqual([expect.stringContaining('10.9.9.1:8081/ws')]);
    await page.goto('/master/sw-packages');
    await page.getByRole('tab', { name: '설치본', exact: true }).click();
    await page.getByPlaceholder('호스트 · 개체 이름 · 주소로 찾기').fill('e2e-fleet-host-a');
    await page.getByRole('row').filter({ hasText: 'e2e-fleet-host-a' }).click();
    await page.getByTestId('detail-edit').click();
    await page.getByTestId('sw-instance-console_url').fill('wss://floor-e2e.local/ws');
    await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '저장' }).click();
    await expect(page.getByText('wss://floor-e2e.local/ws')).toBeVisible();
    expect(await console()).toEqual(['wss://floor-e2e.local/ws']);
  } finally {
    // The solution goes first: an install a solution names is not deleted under it.
    await cleanup.reclaim();
    for (const id of Object.values(installs)) {
      if (id) await request.delete(`/api/v1/test-support/sw-instances/${id}`, dev);
    }
    await dropSeries(request, seriesId);
  }
});
