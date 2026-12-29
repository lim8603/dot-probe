import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { apiToken } from './helpers';

/**
 * Protocol master data E2E against the real server. See ADR-063.
 * Prerequisites and helpers: ./helpers.ts.
 *
 * Flow: standard templates are listed and read-only (no edit button) -> create an
 * organization protocol from a standard template (the dialog takes name, organization,
 * medium and contact; creating opens the detail card) -> **author stages on the detail
 * card and save through the save bar (version note)** -> clone -> delete the organization
 * protocol. Standard templates cannot be deleted (their delete button is disabled).
 *
 * Success is judged by the dialog closing and rows appearing or disappearing, not by toasts.
 */

/**
 * The name cell also carries a secondary line ("standard template · direction"), so the
 * whole cell text never matches exactly; the row is picked by the name element alone
 * (the protocol variant of the shared `rowByName`).
 */
function rowByName(page: Page, name: string) {
  const cell = page.getByTestId('protocol-name').and(page.getByText(name, { exact: true }));
  return page.getByRole('row').filter({ has: cell });
}

test('protocol master-detail - read-only standard templates, create from template, clone, delete', async ({ page, request, cleanup }) => {
  const org = 'e2e-protocol-org';
  const created = 'e2e-이재 규약';
  const cloned = 'e2e-이재 규약 IR';
  // Protocols are owned by an organization and are reclaimed before it (fixtures `order`).
  cleanup.track('protocols', created);
  cleanup.track('protocols', cloned);
  cleanup.track('organizations', org);
  await cleanup.reclaim();

  // The owning organization is created over the API; the organization page is not under test here.
  const token = await apiToken(request);
  const orgRes = await request.post('/api/v1/organizations', {
    headers: { Authorization: `Bearer ${token}` },
    data: { name: org },
  });
  expect(orgRes.ok()).toBeTruthy();
  const dialog = page.getByRole('dialog');

  await page.goto('/master/protocols');
  await expect(page.getByRole('heading', { name: '설비 규약', exact: true })).toBeVisible();

  // ── Standard templates: seeded, read-only ──────────────────────────────
  // A standard template keeps an English name and shows translated; the search finds it by either.
  await page.getByPlaceholder('이름으로 검색…').fill('이재 RF');
  await expect(rowByName(page, '프로브 표준 이재 RF')).toBeVisible();
  await expect(rowByName(page, '프로브 표준 적재 IR')).toHaveCount(0);
  await page.getByPlaceholder('이름으로 검색…').fill('Probe standard');
  await expect(rowByName(page, '프로브 표준 이재 RF')).toBeVisible();
  await expect(rowByName(page, '프로브 표준 적재 IR')).toBeVisible();
  await expect(rowByName(page, '프로브 표준 충전기')).toBeVisible();
  await rowByName(page, '프로브 표준 이재 RF').getByTestId('protocol-name').click();
  const detail = page.locator('[data-protocol-editor="readonly"]');
  await expect(detail).toBeVisible();
  // Stages 0-10 and the equipment -> robot signals follow the contract table. The panel
  // shows one direction at a time.
  await expect(detail.locator('[data-protocol-stage="10"]')).toBeVisible();
  await expect(detail.locator('[data-protocol-signal="MAT"]')).toHaveCount(0);
  await detail.getByRole('button', { name: '설비 → 로봇' }).click();
  await expect(detail.locator('[data-protocol-signal="MAT"]')).toBeVisible();
  await expect(detail.locator('[data-protocol-bit="MAT"]')).toContainText('b4');
  // The template wants the equipment's payload sensor off from the transfer on: a dashed cell with a
  // cross, read through the legend rather than by colour.
  await expect(detail.locator('[data-protocol-signal="MAT"] [data-protocol-cell="must-off"]').first()).toBeVisible();
  await expect(detail.locator('[data-protocol-legend]')).toContainText('꺼져 있어야 함');
  // Standard templates can only be cloned: "Edit" is locked with a reason tooltip. Delete is
  // the single trash button at the end of the list row, and on a standard template row it is
  // **visible but disabled** (the slot is not left empty).
  await expect(page.locator('[data-protocol-action="clone"]')).toBeVisible();
  await expect(page.getByTestId('detail-edit-locked')).toBeVisible();
  await expect(page.getByTestId('detail-edit')).toHaveCount(0);
  const systemTrash = rowByName(page, '프로브 표준 이재 RF').getByRole('button', { name: '삭제' });
  await expect(systemTrash).toBeVisible();
  await expect(systemTrash).toBeDisabled();
  // A disabled button must say why, in this screen's wording. A disabled button gets no
  // events, so the tooltip wraps it in a `span` and the hover target is that parent.
  await systemTrash.locator('xpath=..').hover();
  await expect(page.getByRole('tooltip')).toHaveText('표준 템플릿은 지울 수 없습니다');

  // ── Create from template: the dialog has no grid; creating opens the detail card ──
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('규약 추가')).toBeVisible();
  await dialog.getByLabel('출발 템플릿').click();
  await page.getByRole('option', { name: '프로브 표준 이재 RF' }).click();
  await expect(dialog.locator('[data-protocol-stage]')).toHaveCount(0);
  await dialog.getByLabel('이름').fill(created);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: org }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // The detail card opened even though the row is outside the list filter. It opens
  // **read-only** and carries the template's stages 0-10.
  const locked = page.locator('[data-protocol-editor="readonly"]');
  await expect(locked).toBeVisible();
  await expect(locked.locator('[data-protocol-stage="10"]')).toBeVisible();
  await expect(page.getByText('라이브 0 · 초안 0')).toBeVisible();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  // The header "Edit" unlocks the grid: an "Editing" chip plus the save bar (no pins, so
  // it notes an in-place save; save starts disabled).
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  const authoring = page.locator('[data-protocol-editor="editable"]');
  await expect(authoring).toBeVisible();
  await expect(page.getByTestId('edit-toggle-note')).toHaveText('고정한 솔루션이 없어 v1 제자리에서 저장됩니다');
  await expect(page.getByTestId('edit-toggle-save')).toBeDisabled();
  // An equipment cell turns on, then must be off, then either; three presses bring it back unchanged.
  await authoring.getByRole('button', { name: '설비 → 로봇' }).click();
  const matCell = authoring.locator('[data-protocol-signal="MAT"] td[data-protocol-cell]').nth(1);
  const first = await matCell.getAttribute('data-protocol-cell');
  const seen = new Set<string | null>([first]);
  for (let press = 0; press < 3; press += 1) {
    await matCell.getByRole('button').click();
    seen.add(await matCell.getAttribute('data-protocol-cell'));
  }
  expect([...seen].sort()).toEqual(['must-off', 'off', 'on']);
  await expect(matCell).toHaveAttribute('data-protocol-cell', first ?? '');
  await authoring.getByRole('button', { name: '로봇 → 설비' }).click();
  // Set the most frequently failing stage (2, equipment ready) to a field value, save, and the card returns to read-only.
  await authoring.locator('[data-protocol-stage="2"]').getByLabel('타임아웃').fill('240');
  await expect(page.getByTestId('edit-toggle-save')).toBeEnabled();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  await expect(page.getByTestId('detail-editing')).toHaveCount(0);
  await expect(locked).toBeVisible();

  await page.getByPlaceholder('이름으로 검색…').fill(created);
  await expect(rowByName(page, created)).toBeVisible();
  await expect(rowByName(page, created)).toContainText('v1');
  // The reference cell carries a unit, not a bare number; 0 reads as "none".
  await expect(rowByName(page, created)).toContainText('없음');
  // The new row is already selected (clicking it again would toggle it closed). Once it is
  // listed, the list row (server latest) fills the card, so the saved 240 shows in the grid.
  await expect(page.locator('[data-protocol-editor="readonly"] [data-protocol-stage="2"]')).toContainText('240 s');
  // Versions tab: an in-place save leaves one v1 row (current, publisher admin, source save) with no revert on the latest row.
  await page.getByTestId('detail-tab-versions').click();
  const versions = page.getByRole('table', { name: '규약 버전' });
  await expect(versions.getByRole('columnheader', { name: '발행자' })).toBeVisible();
  await expect(versions.getByRole('columnheader', { name: '출처' })).toBeVisible();
  await expect(versions.locator('[data-version-row]')).toHaveCount(1);
  await expect(versions.getByText('현재')).toBeVisible();
  await expect(versions.getByText('admin')).toBeVisible();
  await expect(versions.getByText('저장', { exact: true })).toBeVisible();
  await expect(versions.getByRole('button', { name: '되돌리기' })).toHaveCount(0);
  // References are the third tab.
  await page.getByTestId('detail-tab-references').click();
  await expect(page.getByTestId('protocol-references')).toContainText('참조하는 솔루션이 없습니다');
  await page.getByTestId('detail-tab-compose').click();
  // An unreferenced organization protocol also unlocks its properties (name, medium, contact, organization) in the card; cancel restores them.
  await page.getByTestId('detail-edit').click();
  const nameInput = page.getByRole('textbox', { name: '이름', exact: true });
  await expect(nameInput).toHaveValue(created);
  await nameInput.fill(`${created}-x`);
  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  await expect(page.getByRole('heading', { name: created })).toBeVisible();

  // ── Clone (medium set to IR) ──────────────────────────────────────────
  await page.locator('[data-protocol-action="clone"]').click();
  await expect(dialog.getByText(`규약 복제 — ${created}`)).toBeVisible();
  await dialog.getByLabel('새 이름').fill(cloned);
  await dialog.getByLabel('매체').click();
  await page.getByRole('option', { name: 'IR' }).click();
  await dialog.getByRole('button', { name: '복제' }).click();
  await expect(dialog).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(cloned);
  await expect(rowByName(page, cloned)).toBeVisible();

  // ── Delete (no references -> 204) ─────────────────────────────────────
  await rowByName(page, cloned).getByRole('button', { name: '삭제' }).click();
  await dialog.getByRole('button', { name: '삭제' }).click();
  await expect(dialog).toBeHidden();
  await expect(rowByName(page, cloned)).toHaveCount(0);
});

/**
 * Bidirectional protocol (ADR-063): the robot speaks first and the equipment's answer
 * picks the branch. The screen must show two things: (1) a grid per branch after the
 * common opening, and (2) **branches carry over when a protocol is created from the
 * template**. (2) is why this test exists: if the save dropped values the form cannot
 * see, a bidirectional protocol would lose a branch the moment it is created.
 */
test('bidirectional protocol - common opening plus branch grids, and branches carry over when created from the template', async ({
  page,
  request,
  cleanup,
}) => {
  const org = 'e2e-bidir-org';
  const created = 'e2e-양방향 규약';
  cleanup.track('protocols', created);
  cleanup.track('organizations', org);
  await cleanup.reclaim();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  expect((await request.post('/api/v1/organizations', { ...auth, data: { name: org } })).ok()).toBeTruthy();

  const dialog = page.getByRole('dialog');
  await page.goto('/master/protocols');
  await page.getByPlaceholder('이름으로 검색…').fill('bidirectional');
  await rowByName(page, '프로브 표준 양방향 RF').getByTestId('protocol-name').click();

  // Direction and source template render as words; the raw `bidirectional` must not leak.
  await expect(page.getByText('양방향', { exact: true }).first()).toBeVisible();
  // Two branches after the common opening, each with its condition and grid.
  await expect(page.getByText('공통 열림')).toBeVisible();
  await expect(page.getByText(/^갈래 · /)).toHaveCount(2);
  await expect(page.getByText(/^조건 · 설비가 세우는 신호 /).first()).toBeVisible();

  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByLabel('출발 템플릿').click();
  await page.getByRole('option', { name: '프로브 표준 양방향 RF' }).click();
  await dialog.getByLabel('이름').fill(created);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: org }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  const list = (await (
    await request.get(`/api/v1/protocols?filter[name]=${encodeURIComponent(created)}`, auth)
  ).json()) as {
    items: Array<{
      template: string;
      direction: string | null;
      body: { stages: unknown[]; branches?: Array<{ key: string; when: string[]; stages: unknown[] }> };
    }>;
  };
  const made = list.items[0];
  expect(made.template).toBe('bidirectional');
  expect(made.direction).toBe('both');
  expect(made.body.branches?.map((b) => b.key).sort()).toEqual(['load', 'transfer']);
  // A branch that arrives with no stages makes the protocol invalid.
  expect(made.body.branches?.every((b) => b.stages.length > 0 && b.when.length > 0)).toBe(true);

  // Editing, a signal that picks a branch is held on in the branch's first stage: the server refuses
  // a branch whose first stage does not expect it, so the cell cannot be turned.
  await page.getByTestId('detail-edit').click();
  const firstBranch = page.locator('[data-protocol-editor="editable"]').nth(1);
  await firstBranch.getByRole('button', { name: '설비 → 로봇' }).click();
  const pick = made.body.branches![0].when[0];
  const held = firstBranch.locator(`[data-protocol-signal="${pick}"] td[data-protocol-cell]`).first();
  await expect(held).toHaveAttribute('data-protocol-cell', 'on');
  await expect(held).toHaveAttribute('aria-label', new RegExp('갈래 조건'));
  await expect(held.getByRole('button')).toHaveCount(0);
  await held.click();
  await expect(held).toHaveAttribute('data-protocol-cell', 'on');
  await expect(page.getByTestId('edit-toggle-save')).toBeDisabled();

  // The signals are the whole protocol's: one renamed on a branch's panel is renamed in every stage
  // that names it, the shared ones and the other branch's among them, and where it picks a branch.
  const renamed = firstBranch.locator(`[data-protocol-bit="${pick}"]`).getByLabel('신호', { exact: true });
  await renamed.fill('E2E_PICK');
  await firstBranch.getByRole('button', { name: '로봇 → 설비' }).click();
  await firstBranch.locator('[data-protocol-bit="VALID"]').getByLabel('신호', { exact: true }).fill('E2E_VALID');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  const kept = JSON.stringify(
    ((await (await request.get(`/api/v1/protocols?filter[name]=${encodeURIComponent(created)}`, auth)).json()) as { items: { body: unknown }[] })
      .items[0].body,
  );
  expect(kept).toContain('"E2E_PICK"');
  expect(kept).not.toContain(`"${pick}"`);
  expect(kept).not.toContain('"VALID"');
});

/**
 * What a person taking the robot over during a transfer makes of it. A body field the panels never
 * draw, so an edit of anything else must not lose it either.
 */
test('protocol taken over by a person - wait is chosen where it can be, kept through other edits, and dropped where it cannot be', async ({
  page,
  request,
  cleanup,
}) => {
  const org = 'e2e-taken-over-org';
  const name = 'e2e-기다림 규약';
  cleanup.track('protocols', name);
  cleanup.track('organizations', org);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const post = async (path: string, data: unknown) => {
    const res = await request.post(`/api/v1${path}`, { ...auth, data });
    expect(res.ok(), await res.text()).toBeTruthy();
    return ((await res.json()) as { id: string }).id;
  };
  const organization_id = await post('/organizations', { name: org });
  const templates = (await (await request.get('/api/v1/protocols?filter[is_system]=true&page_size=100', auth)).json()) as {
    items: { id: string; name: string; template: string; medium: string }[];
  };
  const transfer = templates.items.find((p) => p.template === 'transfer' && p.medium === 'RF')!;
  const id = await post(`/protocols/${transfer.id}/clone`, { name, organization_id, medium: 'RF' });
  const stored = async () =>
    ((await (await request.get(`/api/v1/protocols/${id}`, auth)).json()) as { medium: string; body: { taken_over?: string; finish_midway?: boolean; follow_on?: boolean; stages: { timeout_s: number }[] } });

  await page.goto('/master/protocols');
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByTestId('protocol-name').click();
  const label = '이재 중 사람이 수동으로 돌리면';
  const cell = page.locator('[data-taken-over]');
  const choice = page.getByRole('combobox', { name: label });
  const midwayCell = page.locator('[data-finish-midway]');
  const midway = page.getByRole('combobox', { name: '이재가 중간에 멈추면' });
  const followCell = page.locator('[data-follow-on]');
  const follow = page.getByRole('combobox', { name: '다음 이재가 이어지면' });
  const save = async () => {
    await page.getByTestId('edit-toggle-save').click();
    await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  };
  await expect(cell).toHaveText('오류로 끝냄');
  await expect(midwayCell).toHaveText('사람이 정리');
  await expect(followCell).toHaveText('나왔다가 다시 들어감');

  // Each choice says what follows from it where it is chosen.
  await page.getByTestId('detail-edit').click();
  await choice.click();
  await expect(page.getByRole('option', { name: /^오류로 끝냄/ })).toContainText('리셋해야 합니다');
  await expect(page.getByRole('option', { name: /^기다림/ })).toContainText('손으로 다 옮기고');
  await page.getByRole('option', { name: /^기다림/ }).click();
  await midway.click();
  await expect(page.getByRole('option', { name: /^이어서 끝냄/ })).toContainText('받아들일 때만');
  await page.getByRole('option', { name: /^이어서 끝냄/ }).click();
  await follow.click();
  await expect(page.getByRole('option', { name: /^도킹한 채 이어 함/ })).toContainText('설비일 때만');
  await page.getByRole('option', { name: /^도킹한 채 이어 함/ }).click();
  await save();
  await expect(midwayCell).toHaveText('이어서 끝냄');
  await expect(followCell).toHaveText('도킹한 채 이어 함');
  await expect(cell).toHaveText('기다림');
  expect((await stored()).body).toMatchObject({ taken_over: 'wait', finish_midway: true, follow_on: true });

  // Another field edited afterwards leaves it as it was.
  await page.getByTestId('detail-edit').click();
  await page.locator('[data-protocol-editor="editable"] [data-protocol-stage="2"]').getByLabel('타임아웃').fill('240');
  await save();
  expect((await stored()).body).toMatchObject({ taken_over: 'wait', finish_midway: true, follow_on: true });
  expect((await stored()).body.stages[2].timeout_s).toBe(240);

  // Without a stage that moves the payload there is no transfer to wait in or to finish: not asked, and not sent.
  await page.getByTestId('detail-edit').click();
  const actions = page.locator('[data-protocol-editor="editable"]').getByRole('combobox', { name: /^동작 / });
  for (const action of await actions.all()) {
    if ((await action.textContent()) !== '없음') {
      await action.click();
      await page.getByRole('option', { name: '없음', exact: true }).click();
    }
  }
  await expect(choice).toHaveCount(0);
  await expect(midway).toHaveCount(0);
  await expect(follow).toHaveCount(0);
  await save();
  await expect(cell).toHaveCount(0);
  await expect(midwayCell).toHaveCount(0);
  await expect(followCell).toHaveCount(0);
  expect((await stored()).body.taken_over ?? 'error').toBe('error');
  expect((await stored()).body.finish_midway ?? false).toBe(false);
  expect((await stored()).body.follow_on ?? false).toBe(false);
});

/**
 * Instance port protocol -> read by the layout -> protocol pin row on solution detail.
 * See ADR-063.
 *
 * The protocol belongs to **the equipment instance's port**. The layout only reads the
 * reference and does not store it; GET fills in the protocol facts (name, medium). The
 * editor shows the port's comm ID row, whose value comes from the instance. A draft's
 * manifest shows that reference as "protocol to pin on promotion".
 *
 * The protocol field in equipment master data is covered by `equipments.spec`; here the
 * instance is created over the API and only the editor's read side is checked.
 */
test('instance port protocol -> read by the editor -> save -> protocol pin row on solution detail', async ({ page, request, cleanup }) => {
  const mapName = 'e2e-protocol-bg';
  const solutionName = 'e2e-protocol-sol';
  const unitName = 'e2e-protocol-unit';
  cleanup.track('solutions', solutionName);
  cleanup.track('equipments', unitName);
  cleanup.track('maps', mapName);
  await cleanup.reclaim();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name: mapName } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const mapId = ((await mapRes.json()) as { id: string }).id;
  // The world pack is a promotion output (ADR-067); a draft seed only needs a background.
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: solutionName, map_id: mapId, environment_profile: 'SIMULATION' },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const solutionId = ((await solRes.json()) as { id: string }).id;
  const typeRes = await request.get('/api/v1/equipment-types?filter[kind]=Conveyor&filter[is_system]=true', auth);
  const typeId = ((await typeRes.json()) as { items: { id: string }[] }).items[0].id;
  const protoRes = await request.get(
    '/api/v1/protocols?filter[is_system]=true&filter[template]=transfer&filter[medium]=RF',
    auth,
  );
  const protocolId = ((await protoRes.json()) as { items: { id: string }[] }).items[0].id;

  // Port A1 of the instance carries the protocol; it has no comm ID yet (not wired on site).
  const unitPort = (commId?: string) => ({
    name: unitName,
    type_id: typeId,
    ports: [
      {
        id: 'A1',
        ...(commId ? { comm_id: commId } : {}),
        direct_comm: { protocol_id: protocolId, timeout_overrides: { '2': 240 } },
      },
    ],
  });
  const unitRes = await request.post('/api/v1/equipments', { ...auth, data: unitPort() });
  expect(unitRes.ok(), `unit seed (${unitRes.status()})`).toBeTruthy();
  const unitId = ((await unitRes.json()) as { id: string }).id;

  // Editor: placing an instance brings its ports along, and the protocol is read with them.
  await page.goto(`/solutions/${solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;
  // Pick an instance in the placement tab (the first tab on open), then click the drawing to place it there.
  const unitRow = page.getByTestId('equipment-picker-row').filter({ hasText: unitName });
  await expect(unitRow).toBeEnabled();
  await unitRow.click();
  await expect(page.getByText('도면을 눌러 고른 설비를 놓습니다, Esc 취소')).toBeVisible();
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.6);
  // The placing click's OL `singleclick` lands 250 ms later. The tool is already back to
  // "select" by then, so picking something else in between lets the late click reselect the
  // equipment just placed (faster than a person can click). Wait it out.
  await page.waitForTimeout(300);
  await expect(page.getByTestId('equipments-layer-count')).toHaveText('1');
  await expect(page.getByTestId('ports-layer-count')).toHaveText('1');
  // The equipment card no longer has a protocol section; it is edited in equipment master data.
  await expect(page.locator('[data-equipment-protocol]')).toHaveCount(0);

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  const saved = await request.get(`/api/v1/solutions/${solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: {
      equipments: { id: string }[];
      ports: {
        id: string;
        equip_id?: string;
        equipment_port_id?: string;
        comm_id?: string;
        direct_comm?: { protocol_id: string; timeout_overrides?: Record<string, number>; protocol_name?: string; protocol_medium?: string };
      }[];
    };
  };
  expect(doc.data.equipments).toHaveLength(1);
  expect(doc.data.ports).toHaveLength(1);
  const placedPort = doc.data.ports[0];
  expect(placedPort.equipment_port_id).toBe('A1');
  expect(placedPort.direct_comm?.protocol_id).toBe(protocolId);
  expect(placedPort.direct_comm?.timeout_overrides).toEqual({ '2': 240 });
  expect(placedPort.direct_comm?.protocol_name).toBe('Probe standard transfer RF');
  expect(placedPort.direct_comm?.protocol_medium).toBe('RF');

  // Picking that port in the equipment card's port rows shows the instance port card: the
  // instance values are read-only rows, and the comm ID is still empty (not wired on site).
  await page.getByTestId('equipment-unit-ports').getByRole('button').first().click();
  await expect(page.getByTestId('port-unit-card')).toContainText('A1');
  // RF-specific display and the missing comm ID warning are not built yet; this checks the
  // contract that the value comes from the instance. Promotion blocking an RF port without
  // a comm ID is covered by the server integration tests.
  const commIdRow = page.getByTestId('port-card');
  await expect(commIdRow).toContainText('통신 ID');

  // The instance carries the comm ID: filling it in master data makes the layout read it.
  const filled = await request.put(`/api/v1/equipments/${unitId}`, { ...auth, data: unitPort('STK02-A') });
  expect(filled.ok(), `unit comm id (${filled.status()})`).toBeTruthy();
  const reread = await request.get(`/api/v1/solutions/${solutionId}/overlay`, auth);
  const after = (await reread.json()) as { data: { ports: { comm_id?: string }[] } };
  expect(after.data.ports[0].comm_id).toBe('STK02-A');
  await page.reload();
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();

  // Protocol-side references: `GET /protocols/{id}/pins` includes this draft, with no pin yet.
  const refsRes = await request.get(`/api/v1/protocols/${protocolId}/pins`, auth);
  expect(refsRes.ok()).toBeTruthy();
  const refs = (await refsRes.json()) as { solution_id: string; lifecycle: string; version: number | null; placements: number }[];
  const mine = refs.find((r) => r.solution_id === solutionId);
  expect(mine).toMatchObject({ lifecycle: 'draft', version: null, placements: 1 });

  // Solution detail (compose tab): a draft shows a dashed "planned" chip.
  await page.goto(`/solutions/${solutionId}`);
  // Pins sit among the folded declarations.
  await page.getByTestId('detail-advanced-toggle').click();
  const draftPins = page.locator('[data-protocol-pins="draft"]');
  await expect(draftPins).toContainText('프로브 표준 이재 RF');
  await expect(draftPins).toContainText('예정');

  // Protocol detail "referencing solutions": this draft appears as planned (dashed).
  await page.goto('/master/protocols');
  await page.getByPlaceholder('이름으로 검색…').fill('Probe standard transfer RF');
  await rowByName(page, '프로브 표준 이재 RF').getByTestId('protocol-name').click();
  // The list's reference cell counts the draft too (the view's `total` includes drafts) and
  // states it with a unit when non-zero. Other specs may leave drafts behind, so the count is not pinned.
  await expect(rowByName(page, '프로브 표준 이재 RF')).toContainText(/\d+곳/);

  await page.getByTestId('detail-tab-references').click();
  const refRow = page.getByTestId('protocol-references').getByRole('row').filter({ hasText: solutionName });
  await expect(refRow).toBeVisible();
  await expect(refRow).toContainText('예정');
  await expect(refRow).toContainText('1대');
});

test('versions and references that cannot be read say why, and do not read as none', async ({ page }) => {
  const refuse = (pattern: string, error: string) =>
    page.route(pattern, (route) => route.fulfill({ status: 500, json: { error } }));
  await refuse('**/api/v1/protocols/*/versions', 'the lineage is locked');
  await refuse('**/api/v1/protocols/*/pins', 'the pins are locked');
  await page.goto('/master/protocols');
  await page.getByTestId('protocol-name').first().click();
  await page.getByTestId('detail-tab-versions').click();
  await expect(page.getByText('버전을 불러오지 못했습니다: the lineage is locked')).toBeVisible();
  await page.getByTestId('detail-tab-references').click();
  await expect(page.getByText('참조 솔루션을 불러오지 못했습니다: the pins are locked')).toBeVisible();
  await expect(page.getByText('참조하는 솔루션이 없습니다')).toHaveCount(0);
});
