import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * Work instruction master-detail and version model live-server e2e. Assumptions and
 * helpers: ./helpers.ts; cleanup: ./fixtures.ts.
 *
 * First spec: add a blank draft → add and save a rich step (the server recomputes the hash;
 * with no pinning solution v1 is saved in place) → the versions tab shows one row → API
 * confirms the version row → delete. There is no approval workflow (ADR-065).
 * Second spec: add by pack file import; the server's `PackDetail` JSON is fed back as is,
 * giving a draft with its steps, and the empty name field fills with the file's name.
 *
 * Success is judged by button state and API binding rather than by toasts, since toasts
 * overlap and trip strict mode. Only a pack pinned by a solution refuses deletion.
 */

interface PackRow {
  id: string;
  name: string;
  version: number;
  pack_hash: string;
}
interface PackDetail {
  pack: PackRow;
  steps: Array<{ step_type: string; parameters: { body: string } }>;
}

test('work instruction: add blank draft, save a step (v1 in place), delete', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-wi';
  cleanup.track('work-instructions', name);
  // Fixed name, so first remove a row a crashed previous run left behind.
  await cleanup.reclaim();
  const body = '지정된 랙 앞에 정차하고 QR 코드를 스캔하여 위치를 확인한다.';
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const dialog = page.getByRole('dialog');

  await page.goto('/master/work-instructions');
  await expect(page.getByRole('button', { name: '추가' })).toBeVisible();

  // Add = source pack file or blank draft. A blank draft needs only a name.
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업지시서 추가')).toBeVisible();
  // The default source is a pack file; submit stays disabled without a file.
  await expect(dialog.getByRole('button', { name: '추가' })).toBeDisabled();
  await dialog.getByRole('radio', { name: '빈 것에서 시작' }).click();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await expect(dialog.getByText('빈 초안이 v1 로 섭니다')).toBeVisible();
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // Right after creation the card opens read-only (sorted by modified desc, so the top row is auto-selected): v1 with no steps.
  await expect(page.getByRole('heading', { name })).toBeVisible();
  await expect(page.getByText('등록된 스텝이 없습니다')).toBeVisible();
  await expect(rowByName(page, name).getByText('v1')).toBeVisible();

  // Edit → add a rich step and save (the server recomputes the hash; with no pinning solution v1 stays in place).
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('edit-toggle-note')).toHaveText('고정한 솔루션이 없어 v1 제자리에서 저장됩니다');
  await page.getByRole('button', { name: '스텝 추가' }).click();
  await page.getByLabel('지시 본문').fill(body);
  // Attachments have no server contract yet: the chip shows, disabled.
  await expect(page.locator('.MuiChip-root', { hasText: '첨부 추가' })).toHaveClass(/Mui-disabled/);
  await page.getByTestId('edit-toggle-save').click();
  // Save succeeded once the card is back to read-only (the save bar is gone and the PUT committed).
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  await expect(page.getByText(body)).toBeVisible();

  // Versions tab: saved in place, so one v1 row, and the latest row has no restore button.
  await page.getByTestId('detail-tab-versions').click();
  const versionTable = page.getByRole('table', { name: '작업지시서 버전' });
  await expect(versionTable.locator('[data-version-row]')).toHaveCount(1);
  await expect(versionTable.getByText('현재')).toBeVisible();
  await expect(versionTable.getByRole('button', { name: '되돌리기' })).toHaveCount(0);
  await page.getByTestId('detail-tab-compose').click();

  // API binding: still v1, one step (body follows the { body } convention), a hash, and one version row.
  const found = await request.get(
    `/api/v1/work-instructions?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const list = (await found.json()) as { items: PackRow[] };
  const pack = list.items.find((p) => p.name === name);
  expect(pack, 'created pack visible via API').toBeTruthy();
  expect(pack?.version).toBe(1);

  const draftRes = await request.get(`/api/v1/work-instructions/${pack!.id}`, auth);
  const draft = (await draftRes.json()) as PackDetail;
  expect(draft.steps.length).toBe(1);
  expect(draft.steps[0].parameters.body).toBe(body);
  expect(draft.pack.pack_hash.length).toBeGreaterThan(0);
  const versions = (await (
    await request.get(`/api/v1/work-instructions/${pack!.id}/versions`, auth)
  ).json()) as Array<{ version: number; created_by_name: string | null; restored_from: number | null }>;
  expect(versions.map((v) => v.version)).toEqual([1]);
  expect(versions[0].restored_from).toBeNull();

  // Cleanup: delete (no pinning solution, so it goes).
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page.getByTestId('detail-edit')).toHaveCount(0);
  const afterRes = await request.get(
    `/api/v1/work-instructions?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  expect(((await afterRes.json()) as { items: PackRow[] }).items.length).toBe(0);
});

test('work instruction pack file import: server PackDetail JSON round trip gives a draft with steps and a prefilled name', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-wi-import';
  cleanup.track('work-instructions', name);
  await cleanup.reclaim();
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const dialog = page.getByRole('dialog');

  // Exactly what the server returns: the GET response is the pack file, not a hand-made format.
  const packFile: PackDetail = {
    pack: {
      id: '00000000-0000-0000-0000-000000000000',
      name,
      version: 3,
      pack_hash: 'deadbeef',
    },
    steps: [
      { step_type: 'move', parameters: { body: '입고 랙 앞으로 이동한다.' } },
      { step_type: 'verify', parameters: { body: 'QR 을 읽어 위치를 확인한다.' } },
    ],
  };

  await page.goto('/master/work-instructions');
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업지시서 추가')).toBeVisible();
  // The default is a blank draft; the file field appears once import is chosen.
  await dialog.getByRole('radio', { name: '파일에서 가져오기' }).click();

  // A wrong file shows the reason on the spot, and submit stays disabled.
  await dialog.getByTestId('work-instruction-file-input').setInputFiles({
    name: 'not-a-pack.json',
    mimeType: 'application/json',
    buffer: Buffer.from('{"name":"x"}'),
  });
  await expect(dialog.getByText('팩 꼴이 아닙니다', { exact: false })).toBeVisible();
  await expect(dialog.getByRole('button', { name: '추가' })).toBeDisabled();

  // Picking a pack file summarizes the step count and fills the empty name field with the file's name.
  await dialog.getByTestId('work-instruction-file-input').setInputFiles({
    name: `${name}.json`,
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify(packFile)),
  });
  await expect(dialog.getByText('스텝 2개')).toBeVisible();
  await expect(dialog.getByRole('textbox', { name: '이름', exact: true })).toHaveValue(name);
  await expect(dialog.getByText('가져온 지시서가 v1 로 섭니다')).toBeVisible();
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // The card opens read-only with the imported step bodies.
  await expect(page.getByRole('heading', { name })).toBeVisible();
  await expect(page.getByText('QR 을 읽어 위치를 확인한다.')).toBeVisible();

  // API binding: v1, two steps, step types and bodies as in the file (the file's version number is not carried over).
  const found = await request.get(
    `/api/v1/work-instructions?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const pack = ((await found.json()) as { items: PackRow[] }).items.find((p) => p.name === name);
  expect(pack?.version).toBe(1);
  const detail = (await (
    await request.get(`/api/v1/work-instructions/${pack!.id}`, auth)
  ).json()) as PackDetail;
  expect(detail.steps.map((s) => [s.step_type, s.parameters.body])).toEqual([
    ['move', '입고 랙 앞으로 이동한다.'],
    ['verify', 'QR 을 읽어 위치를 확인한다.'],
  ]);
});
