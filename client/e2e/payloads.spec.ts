import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * Payload pattern B live-server e2e. Assumptions and helpers: ./helpers.ts.
 *
 * Flow: create a tracked type (instance_tracking on) → selecting it shows the instance
 * sub-list → edit the type inline → create an instance → API confirms the payload_id
 * binding → swap the instance to another tracked type → clean up → an untracked type
 * shows a notice instead of the instance list.
 *
 * Success is judged by the dialog closing and the row appearing or disappearing rather than
 * by toasts, since toasts from back-to-back creates and deletes stack and trip strict mode.
 */

test('payload type to instance master-detail, tracking gate and type swap', async ({ page, request, cleanup }) => {
  const tracked = 'e2e-tote';
  const untracked = 'e2e-box';
  const serial = 'e2e-PL-0001';
  // Fixed names, so first remove rows a crashed previous run left behind.
  cleanup.track('payload-instances', serial);
  cleanup.track('payloads', tracked);
  cleanup.track('payloads', untracked);
  await cleanup.reclaim();
  await page.goto('/master/payloads');
  // `exact`: the no-selection notice ("select a payload") is also a heading, so a partial
  // match cannot tell it from the list title.
  await expect(page.getByRole('heading', { name: '운반물', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // Create a tracked type (instance tracking on).
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('운반물 타입 추가')).toBeVisible();
  await dialog.getByLabel('이름').fill(tracked);
  // Dimensions go W · D · H; D is the server's `length_mm`. Each axis has a unit cell.
  await dialog.getByLabel('폭 W (mm)').fill('400');
  await dialog.getByLabel('깊이 D (mm)').fill('300');
  await dialog.getByLabel('높이 H (mm)').fill('150');
  await dialog.getByLabel('중량 (kg)').fill('12.5');
  // Handling is a closed vocabulary (ADR-074): a combo with no manual entry. The stored value is a code; the screen shows the label.
  await dialog.getByRole('combobox', { name: '적재 방식' }).click();
  await expect(page.getByRole('option', { name: '직접 입력…' })).toHaveCount(0);
  await page.getByRole('option', { name: '표준 슬롯 · 단일 적재' }).click();
  await dialog.getByLabel('개체를 시리얼로 추적').check();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // Select → the instance section shows.
  await page.getByPlaceholder('이름으로 검색…').fill(tracked);
  await expect(rowByName(page, tracked)).toBeVisible();
  await page.getByRole('gridcell', { name: tracked, exact: true }).click();
  await expect(page.getByRole('tab', { name: /^개체/ })).toBeVisible();
  // Detail attributes: dimensions, weight, handling. The list's dimensions (mm) column and
  // the detail value both show without a unit.
  await expect(page.getByText('400 × 300 × 150', { exact: true })).toHaveCount(2);
  await expect(page.getByText('표준 슬롯 · 단일 적재')).toBeVisible();

  // Editing the type happens inline on the card: the edit button unlocks the grid and the save bar closes it.
  await expect(rowByName(page, tracked).getByRole('button', { name: '편집' })).toHaveCount(0);
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await page.getByLabel('중량 (kg)').fill('13');
  // Recognition method is a kind combo (ADR-074) with no escape hatch.
  await page.getByRole('combobox', { name: '인식 방식' }).click();
  await expect(page.getByRole('option', { name: 'RFID 태그' })).toBeVisible();
  await page.getByRole('option', { name: 'QR', exact: true }).click();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('저장되었습니다.')).toBeVisible();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  // Exact match, so a longer text containing the same characters does not also match.
  await expect(page.getByText('13 kg', { exact: true })).toBeVisible();
  await expect(page.getByText('QR', { exact: true })).toBeVisible();

  // Instance creation is the batch dialog (prefix, start number, quantity). The detail's add
  // button is the last one. The digits typed as `0001` carry into the serial.
  await page.getByRole('button', { name: '추가' }).last().click();
  await expect(dialog.getByText('개체 추가 · ')).toBeVisible();
  await dialog.getByRole('textbox', { name: '시리얼 접두어', exact: true }).fill('e2e-PL-');
  await dialog.getByRole('textbox', { name: '시작 번호', exact: true }).fill('0001');
  await expect(dialog.getByTestId('batch-preview')).toContainText(serial);
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(page.getByText('개체 1개를 만들었습니다.')).toBeVisible();
  await expect(rowByName(page, serial)).toBeVisible();

  // max_usage is int32 on the server, so the form must block decimals; sent to the server they
  // fail for no visible reason. Set it in edit after creation.
  await rowByName(page, serial).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('개체 편집')).toBeVisible();
  await dialog.getByLabel('최대 사용횟수').fill('3.7');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('0 이상의 정수만 입력할 수 있습니다')).toBeVisible();

  await dialog.getByLabel('최대 사용횟수').fill('10');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();
  // A payload row's location is a value; an instance not seen yet shows location unknown.
  await expect(rowByName(page, serial)).toContainText('위치 미확인');

  // API check: the instance is bound to this type.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const typesRes = await request.get(
    `/api/v1/payloads?filter[name]=${encodeURIComponent(tracked)}`,
    auth,
  );
  const types = (await typesRes.json()) as {
    items: Array<{ id: string; instance_tracking: boolean; length_mm: number | null; handling: string | null }>;
  };
  expect(types.items.length).toBe(1);
  expect(types.items[0].instance_tracking).toBe(true);
  expect(types.items[0]).toMatchObject({ width_mm: 400, length_mm: 300, handling: 'standard_single', weight_kg: 13, label_rule: 'qr' });
  const payloadId = types.items[0].id;
  const instRes = await request.get(
    `/api/v1/payload-instances?filter[payload_id]=${payloadId}`,
    auth,
  );
  const instances = (await instRes.json()) as {
    items: Array<{ serial_number: string; payload_id: string; max_usage: number | null }>;
  };
  expect(instances.items.length).toBe(1);
  expect(instances.items[0]).toMatchObject({
    serial_number: serial,
    payload_id: payloadId,
    max_usage: 10,
  });

  // Swap type (ADR-069): move the instance to another tracked type. Only types that track
  // instances are offered; types run by type alone are not listed.
  const otherTracked = 'e2e-tote-b';
  cleanup.track('payloads', otherTracked);
  const otherRes = await request.post('/api/v1/payloads', {
    ...auth,
    data: { name: otherTracked, instance_tracking: true, length_mm: 600, width_mm: 400, height_mm: 200, weight_kg: 5 },
  });
  expect(otherRes.status()).toBe(201);
  await rowByName(page, serial).getByRole('button', { name: '타입 교체' }).click();
  await expect(dialog.getByText('타입 교체', { exact: true })).toBeVisible();
  await expect(dialog.getByText(`${serial} 가 가리키는 타입을 바꿉니다`)).toBeVisible();
  await expect(dialog.getByRole('button', { name: '타입을 고르세요' })).toBeDisabled();
  const candidate = dialog.getByRole('radio', { name: new RegExp(otherTracked) });
  // W × D × H = width · length · height.
  await expect(candidate).toContainText('400 × 600 × 200 mm · 5 kg');
  await candidate.click();
  await dialog.getByRole('button', { name: '타입 교체' }).click();
  await expect(dialog).toBeHidden();
  await expect(rowByName(page, serial)).toHaveCount(0);

  const swappedRes = await request.get(
    `/api/v1/payload-instances?filter[serial_number]=${encodeURIComponent(serial)}`,
    auth,
  );
  const swapped = (await swappedRes.json()) as {
    items: Array<{ payload_id: string; type_swapped_from: { id: string; name: string } | null }>;
  };
  expect(swapped.items.length).toBe(1);
  expect(swapped.items[0].payload_id).not.toBe(payloadId);
  expect(swapped.items[0].type_swapped_from).toMatchObject({ id: payloadId, name: tracked });

  // Cleanup: delete the first type (its instance moved). The cleanup fixture removes the moved instance and the second type.
  await rowByName(page, tracked).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, tracked)).toHaveCount(0);

  // Untracked type: a notice instead of the instance list.
  await page.getByRole('button', { name: '추가' }).first().click();
  await expect(dialog.getByText('운반물 타입 추가')).toBeVisible();
  await dialog.getByLabel('이름').fill(untracked);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(untracked);
  await expect(rowByName(page, untracked)).toBeVisible();
  await page.getByRole('gridcell', { name: untracked, exact: true }).click();
  await expect(page.getByText(/개체 추적을 하지 않습니다/)).toBeVisible();
  await expect(page.getByRole('grid')).toHaveCount(1);

  // Cleanup: delete the untracked type.
  await rowByName(page, untracked).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, untracked)).toHaveCount(0);
});

test('payload unit - its place and uses are listed, and a person corrects each apart from the other', async ({
  page,
  request,
  cleanup,
}) => {
  const type = 'e2e-carrier';
  const serial = 'e2e-CR-0001';
  cleanup.track('payload-instances', serial);
  cleanup.track('payloads', type);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const typeRes = await request.post('/api/v1/payloads', { ...auth, data: { name: type, instance_tracking: true } });
  expect(typeRes.status()).toBe(201);
  const { id: payload_id } = (await typeRes.json()) as { id: string };
  const unitRes = await request.post('/api/v1/payload-instances', {
    ...auth,
    data: { payload_id, serial_number: serial, max_usage: 3 },
  });
  expect(unitRes.status()).toBe(201);
  const { id } = (await unitRes.json()) as { id: string };
  const unit = async () =>
    (await (await request.get(`/api/v1/payload-instances/${id}`, auth)).json()) as Record<string, unknown>;

  await page.goto('/master/payloads');
  await page.getByPlaceholder('이름으로 검색…').fill(type);
  await page.getByRole('gridcell', { name: type, exact: true }).click();
  const row = rowByName(page, serial);
  await expect(row).toContainText('위치 미확인');
  await expect(row).toContainText('0 / 3');
  await expect(row.locator('[data-max-usage-reached]')).toHaveCount(0);

  // A place the site does not have, in a person's words, and a count that comes to the maximum.
  const correct = row.getByRole('button', { name: '위치 · 사용횟수 바로잡기' });
  await correct.click();
  const dialog = page.getByRole('dialog');
  const submit = dialog.getByRole('button', { name: '바로잡기', exact: true });
  await expect(submit).toBeDisabled();
  await dialog.locator('[data-usage-count]').fill('2.5');
  await expect(dialog.getByText('0 이상의 정수만 입력할 수 있습니다')).toBeVisible();
  await expect(submit).toBeDisabled();
  await dialog.locator('[data-usage-count]').fill('3');
  await dialog.locator('[data-place-id]').fill('창고 뒤편');
  await submit.click();
  await expect(dialog).toBeHidden();
  await expect(row).toContainText('창고 뒤편');
  await expect(row.locator('[data-max-usage-reached]')).toHaveText('최대에 닿음');

  // A corrected count goes alone: a fleet may have moved the unit since the dialog was opened.
  await correct.click();
  await expect(dialog.locator('[data-usage-count]')).toHaveValue('3');
  await dialog.locator('[data-usage-count]').fill('1');
  const sent = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith(`/${id}/tracking`));
  await submit.click();
  expect((await sent).postDataJSON()).toEqual({ usage_count: 1, seen_usage_count: 3 });
  await expect(dialog).toBeHidden();
  expect(await unit()).toMatchObject({ usage_count: 1, place_kind: 'unknown', place_id: '창고 뒤편' });

  // A port is picked from the site of a solution.
  await correct.click();
  await dialog.getByRole('combobox', { name: '위치' }).click();
  await page.getByRole('option', { name: '포트', exact: true }).click();
  await expect(submit).toBeDisabled();
  await dialog.locator('[data-place-solution]').click();
  await page.getByRole('option').filter({ hasText: SEED.solution }).first().click();
  await dialog.locator('[data-place-id]').click();
  const port = page.getByRole('option').first();
  const label = (await port.innerText()).split(' · ')[0];
  await port.click();
  await submit.click();
  await expect(dialog).toBeHidden();
  await expect(row).toContainText(`포트 ${label}`);
  await expect(row.getByTitle(new RegExp(`^포트 ${label} · .*${SEED.solution}`))).toBeVisible();
  expect(await unit()).toMatchObject({ usage_count: 1, place_kind: 'port', place_id: label });

  // Used and moved while the dialog is open: neither is written over, and the dialog shows them.
  await correct.click();
  await dialog.locator('[data-usage-count]').fill('5');
  const read = await unit();
  const meanwhile = await request.put(`/api/v1/payload-instances/${id}/tracking`, {
    ...auth,
    data: {
      usage_count: 2,
      seen_usage_count: 1,
      place: { kind: 'unknown', id: '검사실' },
      seen_last_tracked_at: read.last_tracked_at,
    },
  });
  expect(meanwhile.status()).toBe(200);
  await submit.click();
  await expect(dialog.locator('[data-tracking-reread]')).toBeVisible();
  await expect(dialog.locator('[data-usage-count]')).toHaveValue('2');
  await expect(dialog.locator('[data-place-id]')).toHaveValue('검사실');
  await expect(submit).toBeDisabled();
  expect(await unit()).toMatchObject({ usage_count: 2, place_id: '검사실' });
  await dialog.locator('[data-usage-count]').fill('1');
  await dialog.locator('[data-place-id]').fill('창고');
  await submit.click();
  await expect(dialog).toBeHidden();
  expect(await unit()).toMatchObject({ usage_count: 1, place_kind: 'unknown', place_id: '창고' });

  // Saving the registration sends neither.
  await row.getByRole('button', { name: '편집' }).click();
  await dialog.getByLabel('최대 사용횟수').fill('9');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();
  await expect(row).toContainText('1 / 9');
  expect(await unit()).toMatchObject({ usage_count: 1, place_kind: 'unknown', place_id: '창고', max_usage: 9 });
});

test('payload type - a save keeps what the screen did not change, and the exposure limit and the answer to a cancel are set and cleared', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-exposed';
  const renamed = 'e2e-exposed-2';
  cleanup.track('payloads', name);
  cleanup.track('payloads', renamed);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const created = await request.post('/api/v1/payloads', {
    ...auth,
    data: {
      name,
      length_mm: 300,
      width_mm: 400,
      height_mm: 150,
      cog_height_mm: 60,
      weight_kg: 12.5,
      volume_m3: 0.02,
      material: 'e2e-foil',
      handling: 'standard_single',
      label_rule: 'qr',
      handling_notes: 'keep dry',
      max_exposure_secs: 1800,
    },
  });
  expect(created.status(), await created.text()).toBe(201);
  const { id } = (await created.json()) as { id: string };
  const stored = async (): Promise<Record<string, unknown>> => {
    const row = (await (await request.get(`/api/v1/payloads/${id}`, auth)).json()) as Record<string, unknown>;
    // The two that a rename is to change.
    return { ...row, name: undefined, updated_at: undefined };
  };
  const before = await stored();
  expect(before.max_exposure_secs).toBe(1800);
  // Two solutions run and answer alike, so what following the policy means is said.
  const running = (id: string) => ({ id, name: id, state: 'RunningLive', lifecycle: 'live', policy_json: { payload_hold: { on_cancel: 'refuse_wait' } } });
  await page.route(/\/api\/v1\/solutions\?/, (route) =>
    route.fulfill({ json: { items: [running('s1'), running('s2')], page: 0, page_size: 100, total: 2 } }),
  );

  await page.goto('/master/payloads');
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await page.getByRole('gridcell', { name, exact: true }).click();
  await page.getByTestId('detail-edit').click();
  await page.getByRole('textbox', { name: '이름', exact: true }).fill(renamed);
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  expect(await stored()).toEqual(before);
  await expect(page.getByText('1800 초', { exact: true })).toBeVisible();

  // Zero is no limit to the reader and a refusal to the server, so the field asks for an empty one.
  const limit = page.getByLabel('노출 한도');
  await page.getByTestId('detail-edit').click();
  await expect(limit).toHaveValue('1800');
  await limit.fill('0');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('1 이상의 정수(초)만 입력할 수 있습니다. 한도가 없으면 비웁니다')).toBeVisible();
  await limit.fill('900');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  expect(await stored()).toEqual({ ...before, max_exposure_secs: 900 });

  await page.getByTestId('detail-edit').click();
  await limit.fill('');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(page.getByText('한도 없음', { exact: true })).toBeVisible();
  expect(await stored()).toEqual({ ...before, max_exposure_secs: null });

  const said = page.getByText('솔루션 정책을 따름 · 지금 정책: 거절하고 서서 새 목적지를 기다림');
  await expect(said).toBeVisible();
  expect(await said.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  const answer = page.getByRole('combobox', { name: '운반물을 실은 주문의 취소' });
  const answerWith = async (option: string) => {
    await page.getByTestId('detail-edit').click();
    await answer.click();
    await page.getByRole('option', { name: option }).click();
    await page.getByTestId('edit-toggle-save').click();
    await expect(page.getByTestId('detail-editing')).toBeHidden();
  };
  await answerWith('받고, 둘 곳이 정해질 때까지 보류');
  await expect(page.getByText('받고, 둘 곳이 정해질 때까지 보류')).toBeVisible();
  expect(await stored()).toEqual({ ...before, max_exposure_secs: null, on_cancel: 'accept_hold' });
  await answerWith('솔루션 정책을 따름');
  expect(await stored()).toEqual({ ...before, max_exposure_secs: null });
});

test('payloads - a tracked type says itself what becomes of a wrong and of an unread payload', async ({ page, request, cleanup }) => {
  const name = 'e2e-payload-identity';
  cleanup.track('payloads', name);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const created = await request.post('/api/v1/payloads', { ...auth, data: { name, label_rule: 'qr', instance_tracking: true } });
  expect(created.status(), await created.text()).toBe(201);
  const { id } = (await created.json()) as { id: string };
  const stored = async () => {
    const row = (await (await request.get(`/api/v1/payloads/${id}`, auth)).json()) as Record<string, unknown>;
    return { on_mismatch: row.on_mismatch, carry_unread: row.carry_unread };
  };
  const running = { id: 's1', name: 's1', state: 'RunningLive', lifecycle: 'live', policy_json: { payload_hold: { on_mismatch: 'put_away' } } };
  await page.route(/\/api\/v1\/solutions\?/, (route) =>
    route.fulfill({ json: { items: [running], page: 0, page_size: 100, total: 1 } }),
  );
  await page.goto('/master/payloads');
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await page.getByRole('gridcell', { name, exact: true }).click();

  await expect(page.getByText('솔루션 정책을 따름 · 지금 정책: 정리 포트로 옮김')).toBeVisible();
  await expect(page.getByText('대기 노드에서 사람이 ID 를 넣기를 기다림')).toBeVisible();

  await page.getByTestId('detail-edit').click();
  const wrong = page.getByRole('combobox', { name: '다른 운반물을 실었을 때' });
  const unread = page.getByRole('combobox', { name: '운반물 ID 를 읽지 못했을 때' });
  await wrong.click();
  await page.getByRole('option', { name: '대기 노드에서 둘 곳을 기다림' }).click();
  await unread.click();
  await page.getByRole('option', { name: '원래 목적지로 그대로 나름' }).click();
  // Nothing is read off a type that is not tracked: neither applies.
  const tracking = page.getByRole('switch', { name: '개체를 시리얼로 추적' });
  await tracking.click();
  await expect(wrong).toHaveCount(0);
  await expect(unread).toHaveCount(0);
  await tracking.click();
  await page.getByText('운반물 ID 를 읽지 못했을 때', { exact: true }).first().hover();
  await expect(page.getByRole('tooltip')).toContainText('주문은 완료로 끝나며 신원은 「읽지 못함」으로 남습니다');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  expect(await stored()).toEqual({ on_mismatch: 'wait', carry_unread: true });
  await expect(page.getByText('원래 목적지로 그대로 나름')).toBeVisible();
});
