import { readFileSync } from 'node:fs';
import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * Job template (pattern A) and mission skeleton live-server e2e (ADR-021). Assumptions and
 * helpers: ./helpers.ts.
 *
 * First spec: add a blank skeleton (name required) → row appears → in card edit add a
 * Primitive step with an empty action → client skeleton validation gate (error banner, edit
 * stays open) → fill action and node ({slot}) → save → versions tab restores v1 as v3 → API
 * confirms the v2 snapshot's mission_skeleton (with target) → delete → row disappears.
 * Second spec: add by JSON import; a skeleton array file shows the slot chips right away.
 * Third spec: a PackRef step's select lists work instructions (card edit).
 * Fourth spec: the payload type of a template is picked in card edit and kept by the versions; the
 * type is not deleted while a template carries it, and a version whose type is gone is not restored.
 *
 * Success is judged by the dialog closing and the row appearing or disappearing, since
 * toasts overlap.
 */

test('job template: add blank skeleton, then skeleton validation gate, Primitive step and binding in edit', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-jt';
  cleanup.track('job-templates', name);
  // Fixed name, so first remove a row a crashed previous run left behind.
  await cleanup.reclaim();
  await page.goto('/master/job-templates');
  await expect(page.getByRole('heading', { name: '작업양식', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // Add = source JSON or blank skeleton. Submit stays disabled while the name is empty.
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업양식 추가')).toBeVisible();
  await dialog.getByRole('radio', { name: '빈 것에서 시작' }).click();
  await expect(dialog.getByRole('button', { name: '추가' })).toBeDisabled();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // The new template opens with no steps.
  await expect(page.getByText('등록된 스텝이 없습니다')).toBeVisible();

  // Card edit → add a step (Primitive, empty action) → skeleton validation gate. Every save of
  // a job template is a new version (ADR-065), so the save bar says it will become v2.
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('edit-toggle-note')).toHaveText('저장하면 v2');
  await page.getByRole('button', { name: '스텝 추가' }).click();
  await page.getByTestId('edit-toggle-save').click();
  // An empty action is invalid: an error banner shows and editing stays open.
  await expect(page.getByText('고정작업은 동작이', { exact: false })).toBeVisible();
  await expect(page.getByTestId('edit-toggle-bar')).toBeVisible();

  // Fill action and node ({slot}) → save → the card goes read-only at v2.
  await page.getByLabel('동작', { exact: true }).fill('navigate');
  // Author a slot in the node; the server derives the slot (station) from this target.
  await page.getByLabel('노드').fill('{station}');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();
  // The version is read in the detail; the list row gives the name its width.
  await expect(rowByName(page, name)).not.toContainText('v2');

  // Versions tab: v2 current; restoring v1 gives v3 (a job template always gets a new
  // version) with source "restored from v1".
  await page.getByTestId('detail-tab-versions').click();
  const versionTable = page.getByRole('table', { name: '작업양식 버전' });
  await expect(versionTable.locator('[data-version-row]')).toHaveCount(2);
  await versionTable.locator('[data-version-row="1"]').getByRole('button', { name: '되돌리기' }).click();
  await expect(page.getByTestId('version-restore-outcome')).toHaveText('되돌리면 v3 이 됩니다 — 출처에 「v1 에서 복원」이 적힙니다.');
  await dialog.getByRole('button', { name: '되돌리기' }).click();
  await expect(page.getByText('v1 을 v3 으로 복원했습니다.')).toBeVisible();
  await expect(versionTable.locator('[data-version-row="3"]')).toContainText('v1 에서 복원');
  await page.getByTestId('detail-tab-compose').click();
  // The restored v3 is v1's blank skeleton, with no steps.
  await expect(page.getByText('등록된 스텝이 없습니다')).toBeVisible();

  // API check: the v2 snapshot holds mission_skeleton with its target.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/job-templates?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{
      id: string;
      name: string;
      mission_skeleton: Array<{ kind: string; action?: string; target?: string }>;
      placeholders: string[];
    }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0].mission_skeleton).toEqual([]);
  const v2 = (await (
    await request.get(`/api/v1/job-templates/${body.items[0].id}/versions/2`, auth)
  ).json()) as { mission_skeleton: Array<{ kind: string; action?: string; target?: string }> };
  expect(v2.mission_skeleton).toEqual([{ kind: 'Primitive', action: 'navigate', target: '{station}' }]);

  // Detail: the derived slot (station) chip belonged to v2; v3 (blank skeleton) has none.
  await expect(page.locator('[data-template-slot="station"]')).toHaveCount(0);

  // Cleanup: delete.
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, name)).toHaveCount(0);
});

test('job template JSON import: a skeleton array file shows steps and slot chips right away', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-jt-import';
  cleanup.track('job-templates', name);
  await cleanup.reclaim();
  const dialog = page.getByRole('dialog');

  await page.goto('/master/job-templates');
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업양식 추가')).toBeVisible();
  // The default is a blank skeleton; the file field appears once import is chosen.
  await dialog.getByRole('radio', { name: '파일에서 가져오기' }).click();

  // A skeleton that breaks the rules is caught when the file is picked, before the server's 422.
  await dialog.getByTestId('job-template-file-input').setInputFiles({
    name: 'bad.json',
    mimeType: 'application/json',
    buffer: Buffer.from('[{"kind":"Primitive","action":"go","target":"{}"}]'),
  });
  await expect(dialog.getByText('골격이 규칙에 맞지 않습니다', { exact: false })).toBeVisible();

  // The JobTemplate shape the server returns: name and description fill the empty fields, and the skeleton comes along.
  await dialog.getByTestId('job-template-file-input').setInputFiles({
    name: `${name}.json`,
    mimeType: 'application/json',
    buffer: Buffer.from(
      JSON.stringify({
        name,
        description: '야간 반송',
        mission_skeleton: [
          { kind: 'Primitive', action: 'navigate', target: '{from}' },
          { kind: 'Primitive', action: 'pick', target: '{from}' },
          { kind: 'Primitive', action: 'drop', target: '{to}' },
        ],
      }),
    ),
  });
  await expect(dialog.getByText('총 3 스텝')).toBeVisible();
  await expect(dialog.getByRole('textbox', { name: '이름', exact: true })).toHaveValue(name);
  await expect(dialog.getByLabel('설명')).toHaveValue('야간 반송');
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // The detail opens with the two slots (from, to) as chips.
  await expect(page.locator('[data-template-slot="from"]')).toBeVisible();
  await expect(page.locator('[data-template-slot="to"]')).toBeVisible();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/job-templates?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{ description: string | null; placeholders: string[]; mission_skeleton: unknown[] }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0].description).toBe('야간 반송');
  expect(body.items[0].mission_skeleton).toHaveLength(3);
  expect(body.items[0].placeholders).toEqual(['from', 'to']);
});

/**
 * Regression guard: a PackRef (work instruction) step's select actually lists work
 * instructions. If `usePacks` calls a wrong endpoint, it swallows the 404, the options stay
 * empty and only the no-packs notice shows. Seeds a pack through the API, then checks that
 * its name appears as an option in the card edit's select.
 */
test('job template PackRef step: work instructions show as select options', async ({
  page,
  request,
  cleanup,
}) => {
  const packName = 'e2e-jt-pack';
  const templateName = 'e2e-jt-packref';
  cleanup.track('work-instructions', packName);
  cleanup.track('job-templates', templateName);
  // Fixed names, so first remove rows a crashed previous run left behind.
  await cleanup.reclaim();
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };

  // Seed a work instruction. There is no approval step (ADR-065): the head id is the reference.
  const created = await request.post('/api/v1/work-instructions', {
    ...auth,
    data: { name: packName, steps: [{ step_type: 'Move', parameters: { to: 'dock-1' } }] },
  });
  expect(created.ok()).toBeTruthy();
  // A template whose steps to edit; steps are edited in card edit (add does not take a skeleton).
  expect(
    (
      await request.post('/api/v1/job-templates', {
        ...auth,
        data: { name: templateName, mission_skeleton: [] },
      })
    ).ok(),
  ).toBeTruthy();

  // Open the PackRef step's select from card edit.
  await page.goto('/master/job-templates');
  await page.getByPlaceholder('이름으로 검색…').fill(templateName);
  await page.getByRole('gridcell', { name: templateName, exact: true }).click();
  await page.getByTestId('detail-edit').click();
  await page.getByRole('button', { name: '스텝 추가' }).click();

  // Switch the kind to work instruction (PackRef).
  await page.getByLabel('종류').click();
  await page.getByRole('option', { name: '작업지시서' }).click();

  // Opening the select shows the seeded pack as an option, without the no-packs notice. The
  // kind combo's displayed value is also the work-instruction label, so target only the pack
  // select by its exact name (the label alone, with no value).
  await expect(page.getByText('등록된 작업지시서가 없습니다')).toHaveCount(0);
  await page.getByRole('combobox', { name: '작업지시서', exact: true }).click();
  await expect(page.getByRole('option', { name: packName })).toBeVisible();

  // Cleanup: cancel the edit. The cleanup fixture removes the pack.
  await page.keyboard.press('Escape');
  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
});

test('job template payload type: picked in card edit, kept by each version, and held while a template carries it', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-jt-payload';
  const payloadName = 'e2e-jt-cart';
  cleanup.track('payloads', payloadName);
  cleanup.track('job-templates', name);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const payload = await request.post('/api/v1/payloads', { ...auth, data: { name: payloadName } });
  expect(payload.ok(), await payload.text()).toBeTruthy();
  const payloadId = ((await payload.json()) as { id: string }).id;
  const created = await request.post('/api/v1/job-templates', {
    ...auth,
    data: { name, mission_skeleton: [{ kind: 'Primitive', action: 'navigate', target: '{to}' }] },
  });
  expect(created.ok()).toBeTruthy();
  const at = `/api/v1/job-templates/${((await created.json()) as { id: string }).id}`;
  const saved = async () => ((await (await request.get(at, auth)).json()) as { payload_id: string | null }).payload_id;

  await page.goto('/master/job-templates');
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).click();
  const pick = page.locator('[data-template-payload]');
  const save = async (note: string) => {
    await expect(page.getByTestId('edit-toggle-note')).toHaveText(note);
    await page.getByTestId('edit-toggle-save').click();
    await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  };

  // Unset, it reads so; picked by typing, it is saved.
  await page.getByTestId('detail-edit').click();
  await expect(pick).toHaveValue('정하지 않음');
  await pick.fill(payloadName);
  await page.getByRole('option', { name: payloadName }).click();
  await save('저장하면 v2');
  await expect(page.getByText(payloadName, { exact: true })).toBeVisible();
  expect(await saved()).toBe(payloadId);

  // An edit of something else keeps it.
  await page.getByTestId('detail-edit').click();
  await page.getByLabel('설명').fill('한 줄');
  await save('저장하면 v3');
  expect(await saved()).toBe(payloadId);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/template-payload.png` });

  // The file an export writes names it.
  const download = page.waitForEvent('download');
  await page.getByTestId('job-template-export').click();
  const file = JSON.parse(readFileSync(await (await download).path(), 'utf8')) as { payload: string };
  expect(file.payload).toBe(payloadName);

  // A template carries it, so it is not deleted, and the refusal names no constraint.
  await page.goto('/master/payloads');
  await page.getByPlaceholder('이름으로 검색…').fill(payloadName);
  await rowByName(page, payloadName).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('작업양식이 싣는 운반물이라 지울 수 없습니다', { exact: false })).toBeVisible();
  await expect(page.getByText('fkey', { exact: false })).toHaveCount(0);

  // Taken off the template it goes, and the versions that said it are not restored.
  await page.goto('/master/job-templates');
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).click();
  await page.getByTestId('detail-edit').click();
  await pick.click();
  await page.getByRole('option', { name: '정하지 않음' }).click();
  await save('저장하면 v4');
  expect(await saved()).toBeNull();
  expect((await request.delete(`/api/v1/payloads/${payloadId}`, auth)).ok()).toBeTruthy();
  await page.reload();
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).click();
  await page.getByTestId('detail-tab-versions').click();
  const restore = (version: number) =>
    page.locator(`[data-version-row="${version}"]`).getByRole('button', { name: '되돌리기' });
  await expect(restore(1)).toBeEnabled();
  await expect(restore(2)).toBeDisabled();
  await expect(restore(3)).toBeDisabled();
  await restore(2).locator('..').hover();
  await expect(page.getByRole('tooltip')).toHaveText('이 버전의 운반물이 지워져 되돌릴 수 없습니다');
});
