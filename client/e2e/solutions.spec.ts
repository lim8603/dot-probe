import type { APIRequestContext } from '@playwright/test';
import { apiToken, rowByName, standInFleetInstall } from './helpers';
import { SEED } from './seed-data';
import { createRelease, createSeries, serverUsesFixtureKey } from './software';
import { publishBackgroundVersion } from './background';
import { expect, test } from './fixtures';

/**
 * Solution lifecycle E2E against the real server.
 * Prerequisites and helpers: ./helpers.ts; cleanup: ./fixtures.ts.
 * Backgrounds, their versions and other master data are seeded over the API.
 *
 * Flow: create (background pin) -> detail tabs -> promotion gate -> Live -> clone ->
 * promoting the clone = live switch (original Retired, single live per ADR-022) ->
 * history tab promotion record -> gate failure of an inconsistent solution + forced approval.
 *
 * Cleanup note: a promoted live solution **cannot be deleted through the public API**
 * (single-live protection), so each run would leave a live solution and its pinned
 * background in the dev DB. The `cleanup` fixture's forced delete path exists for that:
 * the product rule stays, and only the tests use the back door.
 */

/** Smallest promotable layout: one zone and one node. The gate needs a node for every assigned robot. */
const PROMOTABLE_OVERLAY = {
  zones: [{ id: 'z1', name: 'work-area', taxonomy: 'work', polygon: [[0, 0], [1, 0], [1, 1]] }],
  nodes: [{ id: 'N1', position: { x: 0, y: 0, theta: 0 } }],
};

/** Assigns the one seeded demo robot; the gate blocks a solution with no robots (`robots_assigned`). */
async function assignSeedRobot(
  request: APIRequestContext,
  auth: { headers: Record<string, string> },
  solutionId: string,
) {
  const units = (await (
    await request.get(
      `/api/v1/robot-instances?filter[serial_number]=${encodeURIComponent(SEED.robotSerial)}`,
      auth,
    )
  ).json()) as { items: Array<{ id: string; model_id: string }> };
  expect(units.items.length, 'seed demo robot').toBe(1);
  const res = await request.put(`/api/v1/solutions/${solutionId}/robot-assignments`, {
    ...auth,
    data: { robot_assignments: [{ model_id: units.items[0].model_id, instances: [units.items[0].id] }] },
  });
  expect(res.ok(), `roster (${res.status()})`).toBeTruthy();
}

test('solution create -> promote -> clone -> live switch + history', async ({ page, request, cleanup }) => {
  const mapName = 'e2e-sol-bg';
  const solName = 'e2e-sol';
  const cloneName = `${solName} (복제)`;
  // The clone that goes live is what this spec leaves behind. A background is deleted only
  // after its solutions, so the fixture sets the order (solutions -> maps).
  const orgName = 'e2e-sol-org';
  const wiName = 'e2e-sol-wi';
  const swName = 'e2e-sol-sw';
  cleanup.track('work-instructions', wiName);
  cleanup.track('solutions', solName);
  cleanup.track('solutions', cloneName);
  // Registered after the solutions: the fixture reclaims **in registration order**, and
  // deleting the package first would leave a solution pinned to its release.
  cleanup.track('sw-packages', swName);
  cleanup.track('maps', mapName);
  cleanup.track('organizations', orgName);
  // Fixed names, so rows left by an earlier crashed run are reclaimed first.
  await cleanup.reclaim();

  // ── API seed: organization + software + work instruction + background ──
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const orgRes = await request.post('/api/v1/organizations', { ...auth, data: { name: orgName } });
  expect(orgRes.ok(), `org seed (${orgRes.status()})`).toBeTruthy();
  const org = (await orgRes.json()) as { id: string };
  // Declaration candidate: using the seeded work instruction would make this spec's promotion
  // pin it and split other specs' edits onto v2. This spec creates its own and cleans it up.
  // Software pin: one package with two releases. Registering needs the Developer seat, so the
  // seed swaps tokens (the UI stays in the admin session). If the server is not running with
  // the fixture OTA key, upload returns 422, so only those assertions are skipped, not the spec.
  const swReady = await serverUsesFixtureKey(request);
  if (swReady) {
    const seriesId = await createSeries(request, swName, org.id);
    // Two releases: promotion picks the **latest by registration time**. Registered `1.9.0`
    // then `1.10.0`, so string order (which ranks `1.9.0` above `1.10.0`) would pick the other.
    await createRelease(request, seriesId, '1.9.0');
    await createRelease(request, seriesId, '1.10.0');
  }

  const wiRes = await request.post('/api/v1/work-instructions', {
    ...auth,
    data: {
      name: wiName,
      organization_id: org.id,
      steps: [{ step_type: 'Move', parameters: { to: 'dock-1' } }],
    },
  });
  expect(wiRes.ok(), `work instruction seed (${wiRes.status()})`).toBeTruthy();
  const mapRes = await request.post('/api/v1/maps', {
    ...auth,
    data: { name: mapName },
  });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };
  // Promotion gate check (a) assembles the world IR on the pinned background version (ADR-067), so publish one version.
  await publishBackgroundVersion(request, auth, map.id);
  // A live solution needs a main fleet install (ADR-082); the dialog picks this one.
  await standInFleetInstall(request, auth, 'e2e-stand-in-solutions');

  await page.goto('/solutions');
  await expect(page.getByRole('heading', { name: '솔루션 관리', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── Create: pick a background -> its version is filled in ──────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('솔루션 추가')).toBeVisible();
  await dialog.getByLabel('이름').fill(solName);
  // Organization is required by the screen rule.
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  // The chosen organization narrows the candidates below. This background stays because it
  // was seeded without an organization label; the seeded background belongs to another
  // organization and drops out.
  await expect(dialog.getByText('다른 조직')).toBeVisible();
  // Found by combobox role and exact name: the version field's name also starts with "배경".
  await dialog.getByRole('combobox', { name: '배경', exact: true }).click();
  await expect(page.getByRole('option', { name: SEED.map })).toHaveCount(0);
  await page.getByRole('option', { name: mapName }).click();
  // A background with a published version fills the version field with the latest (v1); a
  // draft pins from the start (ADR-020). There is no world pack field: it is a promotion
  // output, not a choice (ADR-067).
  await expect(dialog.getByRole('combobox', { name: '배경 버전', exact: true })).toBeEnabled();
  await expect(dialog.getByRole('combobox', { name: '배경 버전', exact: true })).toHaveValue(/^v1 /);
  await expect(dialog.getByRole('combobox', { name: '배경 버전(월드팩)' })).toHaveCount(0);
  // The fleet combos share their field name pattern, so the first is found by place.
  await dialog.getByTestId('solution-fleet').getByRole('combobox').first().click();
  await page.getByRole('option', { name: /e2e-stand-in-solutions/ }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // ── Row appears: one line carries organization, background @ version and robot count ──
  await page.getByPlaceholder('이름으로 검색').fill(solName);
  const row = rowByName(page, solName);
  await expect(row).toBeVisible();
  await expect(row).toContainText(`${orgName} · 배경 ${mapName} @ v1 · 로봇 0대`);
  await expect(row.getByTestId('solution-update-available')).toHaveCount(0);

  // When the background publishes a new version the row says "update available"; the pin does not move.
  await publishBackgroundVersion(request, auth, map.id, 1);
  await page.reload();
  await page.getByPlaceholder('이름으로 검색').fill(solName);
  await expect(row.getByTestId('solution-update-available')).toBeVisible();
  await expect(row).toContainText(`${mapName} @ v1`);

  // ── Selecting a row opens detail **on the right of the same page** (the URL carries the selection) ──
  await page.getByRole('gridcell', { name: solName, exact: true }).click();
  const detail = page.getByTestId('solution-detail');
  await expect(detail.getByRole('heading', { name: solName })).toBeVisible();
  await expect(page.getByRole('heading', { name: '솔루션 관리', exact: true })).toBeVisible();
  await expect(page).toHaveURL(/\/solutions\/[0-9a-f-]{36}$/);
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('시뮬레이션');
  // The background pin is a single slot in the first row of the compose tab.
  await expect(page.getByTestId('solution-background-pin')).toContainText(mapName);

  // The definition is edited in the card with the "Edit" toggle and saved at once by the save bar.
  await detail.getByTestId('detail-edit').click();
  await expect(detail.getByTestId('detail-editing')).toBeVisible();

  // Software declares a **package**; choosing the release is promotion's job (ADR-020).
  if (swReady) {
    const swPicker = page.getByTestId('solution-detail').getByPlaceholder('소프트웨어 선택');
    await swPicker.click();
    await page.getByRole('option', { name: swName }).click();
    await page.keyboard.press('Escape');
    // The draft names the package; how promotion fixes its version lives in the page guide.
    await expect(page.getByTestId('solution-detail')).toContainText(swName);
  }

  // ── Declarations: the draft declares, promotion freezes them to the head version ──
  const wiPicker = page.getByTestId('solution-work-instructions-editor');
  await wiPicker.getByRole('combobox').click();
  // Candidates are narrowed to this solution's organization; the seeded job template belongs to another one.
  await expect(page.getByRole('option', { name: SEED.jobTemplate })).toHaveCount(0);
  await page.getByRole('option', { name: wiName }).click();
  await page.keyboard.press('Escape');
  await expect(wiPicker).toContainText(wiName);

  // ── Payload declaration: payloads have no versions; live reads the declaration as is ──
  const payloadPicker = page.getByTestId('solution-payloads-editor');
  await payloadPicker.getByRole('combobox').click();
  await page.getByRole('option', { name: SEED.payload }).click();
  await page.keyboard.press('Escape');
  await expect(payloadPicker).toContainText(SEED.payload);
  await detail.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('솔루션을 저장했습니다')).toBeVisible();
  await expect(detail.getByTestId('edit-toggle-bar')).toHaveCount(0);

  // ── Seed the overlay before promotion ───────────────────────────────────
  // Layout Integrity re-validates the **structure of the stored overlay** as well as the
  // pinned pack, so a solution with an empty layout cannot go live.
  const solList = (await (
    await request.get(`/api/v1/solutions?filter[name]=${encodeURIComponent(solName)}`, auth)
  ).json()) as { items: Array<{ id: string }> };
  expect(solList.items.length).toBe(1);
  const overlayRes = await request.put(`/api/v1/solutions/${solList.items[0].id}/overlay`, {
    ...auth,
    // The envelope is `{ data: {...} }`.
    data: { data: PROMOTABLE_OVERLAY },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();
  await assignSeedRobot(request, auth, solList.items[0].id);

  // ── Promotion gate = a detail tab: checklist -> run promotion -> Live ───
  //    The header has no promote button: one action gets one entry point.
  await expect(page.getByRole('button', { name: '승격', exact: true })).toHaveCount(0);
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  const gatePanel = page.getByTestId('solution-gate-panel');
  await expect(gatePanel.getByText('검증 체크리스트')).toBeVisible();
  await expect(gatePanel.getByText('이 배경의 첫 라이브입니다')).toBeVisible();
  // Before any verdict the checklist is empty and says so in text (not by colour alone).
  await expect(page.getByTestId('gate-verdict-age')).toContainText('아직 판정한 적이 없습니다');
  await gatePanel.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('라이브');
  // The verdict is kept: the tab now holds the result just run.
  await expect(page.getByTestId('gate-verdict-age')).toContainText('방금 판정한 결과입니다');

  // Declarations became pins: live shows frozen `name@v{n}` instead of pickers.
  await page.getByRole('tab', { name: '구성' }).click();
  await page.getByTestId('detail-advanced-toggle').click();
  await expect(page.getByTestId('solution-work-instructions-pinned')).toContainText(`${wiName}@v1`);
  await expect(page.getByTestId('solution-payloads-pinned')).toContainText(SEED.payload);
  // Software too: the package name gets the **latest release by registration time**.
  if (swReady) {
    await expect(page.getByTestId('solution-sw-pinned')).toContainText(`${swName}@1.10.0`);
  }

  // ── Clone: the add dialog opens on "copy" with this solution chosen; the copy keeps the
  // background pin and chooses its own fleet and simulators ──────
  // The row has the same action; the detail header keeps it under More.
  await detail.getByRole('button', { name: '더 보기', exact: true }).click();
  await page.getByRole('menuitem', { name: '복제' }).click();
  const cloneDialog = page.getByRole('dialog');
  await expect(cloneDialog.getByRole('radio', { name: '기존 솔루션 복제' })).toBeChecked();
  await expect(cloneDialog.getByTestId('solution-clone-carries')).toContainText('관제 · 시뮬레이터');
  await expect(cloneDialog.getByRole('textbox', { name: '이름' })).toHaveValue(cloneName);
  // While the copy is on its way the dialog cannot be closed: a late answer would otherwise
  // close the next form and jump to this copy.
  let release!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route('**/api/v1/solutions/*/clone', async (route) => {
    await held;
    await route.continue();
  });
  try {
    await cloneDialog.getByRole('button', { name: '추가', exact: true }).click();
    await expect(cloneDialog.getByRole('button', { name: '취소', exact: true })).toBeDisabled();
    await expect(cloneDialog.getByRole('button', { name: '닫기', exact: true })).toBeDisabled();
    // The submit says it is working, as on any save.
    await expect(cloneDialog.getByRole('button', { name: '저장 중…', exact: true })).toBeDisabled();
  } finally {
    // Released, the handler lets every later copy through as it is.
    release();
  }
  await expect(cloneDialog).toBeHidden();
  await expect(detail.getByRole('heading', { name: cloneName })).toBeVisible();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('시뮬레이션');
  await expect(page.getByTestId('solution-background-pin')).toContainText(mapName);

  // ── Promoting the clone = live switch: replacement notice -> original Retired ──
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  const clonePanel = page.getByTestId('solution-gate-panel');
  await expect(clonePanel.getByText(`현재 라이브: ${solName} → 전환됨`)).toBeVisible();
  await clonePanel.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('라이브');

  // ── A robot leaves a live solution only once a person says it is off the floor ──
  await page.getByRole('tab', { name: '로봇 배정' }).click();
  await detail.getByTestId('detail-edit').click();
  const chip = detail.locator('.MuiChip-deletable', { hasText: SEED.robotSerial });
  await chip.press('Delete');
  await expect(chip).toHaveCount(0);
  await detail.getByTestId('edit-toggle-save').click();
  const removal = page.getByRole('dialog');
  await expect(removal.getByTestId('remove-robots-names')).toHaveText(SEED.robotSerial);
  await expect(removal.getByRole('button', { name: '빼고 저장' })).toBeDisabled();
  // Closed without an answer, nothing is saved and the edit goes on.
  await removal.getByRole('button', { name: '취소', exact: true }).click();
  await expect(removal).toBeHidden();
  await expect(detail.getByTestId('detail-editing')).toBeVisible();
  await detail.getByTestId('edit-toggle-save').click();
  await removal.getByRole('checkbox', { name: '위 로봇을 현장에서 치웠습니다' }).check();
  await removal.getByRole('button', { name: '빼고 저장' }).click();
  await expect(removal).toBeHidden();
  await expect(detail.getByText('배정된 로봇이 없습니다')).toBeVisible();
  // Adding one asks nothing.
  await detail.getByTestId('detail-edit').click();
  await detail.getByTestId('robot-assign-picker').getByRole('combobox').click();
  await page.getByRole('option', { name: SEED.robotSerial, exact: true }).click();
  await page.keyboard.press('Escape');
  await detail.getByRole('button', { name: '추가', exact: true }).click();
  await detail.getByTestId('edit-toggle-save').click();
  await expect(detail.getByTestId('edit-toggle-bar')).toHaveCount(0);
  await expect(removal).toHaveCount(0);

  // The robot itself is not deleted while the live solution names it: the way out opens from there.
  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(SEED.robotModel);
  await rowByName(page, SEED.robotModel).click();
  await rowByName(page, SEED.robotSerial).getByRole('button', { name: '삭제' }).click();
  await expect(removal).toContainText('라이브 솔루션의 로봇 배정에서 먼저 빼십시오');
  await expect(removal.getByRole('button', { name: '삭제' })).toHaveCount(0);
  await removal.getByRole('button', { name: '닫기' }).click();
  await expect(removal).toBeHidden();
  // A running simulation is not told by the row: the refused delete names it, and the dialog that
  // asked gives way to the one that says what to do.
  const robotRow = /\/api\/v1\/robot-instances\/[0-9a-f-]{36}$/;
  await page.route(robotRow, async (route) => {
    if (route.request().method() === 'DELETE') {
      const refusal = { error: 'refused', reason_code: 'robot_instance.assigned', reason_params: { count: '1', names: cloneName } };
      return route.fulfill({ status: 409, json: refusal });
    }
    const answer = await route.fetch();
    const row = (await answer.json()) as { placements: Array<{ lifecycle: string }> };
    for (const placement of row.placements) if (placement.lifecycle === 'live') placement.lifecycle = 'draft';
    return route.fulfill({ response: answer, json: row });
  });
  await rowByName(page, SEED.robotSerial).getByRole('button', { name: '삭제' }).click();
  await removal.getByRole('button', { name: '삭제' }).click();
  await expect(removal).toContainText('솔루션을 정지하거나, 로봇 배정에서 먼저 빼십시오');
  await expect(removal.getByRole('button', { name: '삭제' })).toHaveCount(0);
  await page.unroute(robotRow);
  await removal.getByRole('link', { name: cloneName }).click();
  await expect(detail.getByRole('heading', { name: cloneName })).toBeVisible();

  // History tab: the promotion record (audit timeline).
  await page.getByRole('tab', { name: '실행 이력' }).click();
  await expect(page.getByText('승격 (라이브 전환)')).toBeVisible();

  // In the list the original is Retired (single-live switch, ADR-022).
  await page.goto('/solutions');
  await page.getByPlaceholder('이름으로 검색').fill(solName);
  await expect(rowByName(page, solName).getByText('보관')).toBeVisible();

  // ── Cleanup: the Retired original can be deleted (the live clone cannot, by design) ──
  const listRes = await request.get(
    `/api/v1/solutions?filter[name]=${encodeURIComponent(solName)}`,
    auth,
  );
  const list = (await listRes.json()) as { items: Array<{ id: string; lifecycle: string }> };
  const retired = list.items.find((s) => s.lifecycle === 'retired');
  expect(retired).toBeTruthy();
  const delRes = await request.delete(`/api/v1/solutions/${retired!.id}`, auth);
  expect(delRes.status()).toBe(204);
});

test('gate failure -> forced approval path (Layout Integrity)', async ({ page, request, cleanup }) => {
  const solName = 'e2e-force';
  // This test ends Live, and there is no public delete path; the fixture reclaims it.
  cleanup.track('solutions', solName);
  cleanup.track('maps', 'e2e-force-a');
  cleanup.track('maps', 'e2e-force-b');
  // Fixed names, so rows left by an earlier crashed run are reclaimed first.
  await cleanup.reclaim();

  // Seed an inconsistent solution over the API: a solution on a **background with no
  // published version**. With no version to pin, gate check (a) has nothing to assemble the
  // world IR on (ADR-067), and a live solution always has a world pack: forcing cannot take
  // it past that. The second background is published, so its solution assembles and only a
  // composition check (no robot) fails: that one a forced approval takes live.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const mkMap = async (name: string) => {
    const res = await request.post('/api/v1/maps', { ...auth, data: { name } });
    expect(res.ok()).toBeTruthy();
    return (await res.json()) as { id: string };
  };
  const mapA = await mkMap('e2e-force-a');
  const mapB = await mkMap('e2e-force-b');
  await publishBackgroundVersion(request, auth, mapB.id);
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: {
      name: solName,
      map_id: mapA.id,
      fleet_sw_instance_id: await standInFleetInstall(request, auth, 'e2e-stand-in-force-a'),
    },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const sol = (await solRes.json()) as { id: string };
  // The overlay is valid, so the failure narrows to check (a) alone.
  const overlayRes = await request.put(`/api/v1/solutions/${sol.id}/overlay`, {
    ...auth,
    data: {
      data: {
        zones: [{ id: 'z1', name: 'work-area', taxonomy: 'work', polygon: [[0, 0], [1, 0], [1, 1]] }],
      },
    },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();

  await page.goto(`/solutions/${sol.id}`);
  await expect(page.getByRole('heading', { name: solName })).toBeVisible();

  // Try promotion -> Layout Integrity failure row (server reason = no pinned background version) + forced approval section.
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  const gate = page.getByTestId('solution-gate-panel');
  await gate.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(gate.getByText(/고정된 배경 버전이 없습니다/)).toBeVisible();
  await expect(gate.getByText('일부 검증 항목이 실패했습니다')).toBeVisible();

  // Disabled until a reason is typed and the confirmation is checked; then forced promotion is possible.
  const forceBtn = gate.getByRole('button', { name: '강제 승격 실행' });
  await expect(forceBtn).toBeDisabled();
  await gate.getByLabel('사유').fill('E2E 강제 승인 검증');
  await gate.getByRole('checkbox').check();
  await expect(forceBtn).toBeEnabled();
  await forceBtn.click();
  // Nothing assembled: the refusal says why in the operator's words, and it stays a draft.
  await expect(gate.getByText(/라이브에는 월드팩이 있어야 합니다/)).toBeVisible();
  await expect(page.getByTestId('solution-lifecycle-chip')).not.toHaveText('라이브');

  // On a published background the pack assembles; only the roster fails, and forcing takes it live.
  const forcedRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: {
      name: solName,
      map_id: mapB.id,
      fleet_sw_instance_id: await standInFleetInstall(request, auth, 'e2e-stand-in-force-b'),
    },
  });
  expect(forcedRes.ok(), `solution seed (${forcedRes.status()})`).toBeTruthy();
  const forced = (await forcedRes.json()) as { id: string };
  const forcedOverlay = await request.put(`/api/v1/solutions/${forced.id}/overlay`, {
    ...auth,
    data: { data: PROMOTABLE_OVERLAY },
  });
  expect(forcedOverlay.ok(), `overlay seed (${forcedOverlay.status()})`).toBeTruthy();
  await page.goto(`/solutions/${forced.id}`);
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  await gate.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(gate.getByText(/배정된 로봇이 없습니다/)).toBeVisible();
  await gate.getByLabel('사유').fill('E2E 강제 승인 검증');
  await gate.getByRole('checkbox').check();
  await gate.getByRole('button', { name: '강제 승격 실행' }).click();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('라이브');

  // The verdict record stays: leaving the tab and coming back shows the last verdict with its time.
  await page.getByRole('tab', { name: '구성' }).click();
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  // Once live, "re-validated when promotion runs" has nowhere to apply; only the time remains.
  await expect(page.getByTestId('gate-verdict-age')).toContainText('판정 시각:');
});

/**
 * Per-check gate waiver. See ADR-075.
 *
 * A single narrow link does not force-approve the whole gate: a reason attached to one
 * failed row waives it, so on the next verdict that row shows "waived" (not passed; both
 * the failure reason and the waiver reason stay) and the solution promotes unless something
 * else blocks. The three simulation checks are grey "not run".
 */
test('gate failure -> per-check waiver -> promotion (a waiver is not a pass)', async ({ page, request, cleanup }) => {
  const solName = 'e2e-waive';
  cleanup.track('solutions', solName);
  cleanup.track('maps', 'e2e-waive-a');
  await cleanup.reclaim();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name: 'e2e-waive-a' } });
  expect(mapRes.ok()).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };
  // Published, so the pack assembles; with no robot assigned the roster check is the one to waive.
  await publishBackgroundVersion(request, auth, map.id);
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: {
      name: solName,
      map_id: map.id,
      fleet_sw_instance_id: await standInFleetInstall(request, auth, 'e2e-stand-in-waive'),
    },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const sol = (await solRes.json()) as { id: string };
  const overlayRes = await request.put(`/api/v1/solutions/${sol.id}/overlay`, {
    ...auth,
    data: { data: PROMOTABLE_OVERLAY },
  });
  expect(overlayRes.ok()).toBeTruthy();

  await page.goto(`/solutions/${sol.id}`);
  await page.getByRole('tab', { name: '승격 게이트' }).click();
  const gate = page.getByTestId('solution-gate-panel');
  // The catalogue fills the checklist even before a verdict: group headers and checks appear.
  await expect(gate.getByTestId('gate-group-simulation')).toBeVisible();
  await expect(gate.getByTestId('gate-check-robots_assigned')).toBeVisible();

  await gate.getByRole('button', { name: '승격 실행', exact: true }).click();
  const failedRow = gate.getByTestId('gate-check-robots_assigned');
  await expect(failedRow).toContainText('실패 — 배정된 로봇이 없습니다');
  // Not run is not green: the simulation checks show "not run".
  await expect(gate.getByTestId('gate-check-replay')).toContainText('미실행');

  // Waive only the one failed row; it cannot be recorded without a reason.
  await failedRow.getByRole('button', { name: '예외 허용' }).click();
  const form = gate.getByTestId('gate-waive-form');
  await expect(form.getByRole('button', { name: '예외 기록' })).toBeDisabled();
  await form.getByLabel('예외 사유').fill('E2E — 로봇 반입 전 임시 라이브');
  await form.getByRole('button', { name: '예외 기록' }).click();
  await expect(failedRow).toContainText('예외 등록됨 — 다음 판정부터 적용');
  await expect(failedRow.getByRole('button', { name: '예외 해제' })).toBeVisible();

  // Run again without forced approval: the waived row shows "waived" and the solution promotes.
  await gate.getByRole('button', { name: '승격 실행', exact: true }).click();
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('라이브');
  await expect(failedRow).toContainText('예외 사유: E2E — 로봇 반입 전 임시 라이브');
  await expect(failedRow).toContainText('배정된 로봇이 없습니다');
  // Waivers do not change once live: the button disappears.
  await expect(failedRow.getByRole('button', { name: '예외 해제' })).toHaveCount(0);
});

/**
 * Run mode: the solution **owns** its simulators. See ADR-070.
 *
 * **The mode is not a choice.** A new solution is a draft and a draft is simulation; only
 * **the promotion gate** takes it live (`promote` sets lifecycle and profile together).
 * Flipping just a draft's profile to live would leave it unable to start or promote.
 *
 * One pass checks four things: (1) the add dialog does **not ask** for the mode and takes
 * only the two simulators, (2) it **can be created** with no simulators (starting is what
 * is blocked), (3) a rejected start names the missing ones, (4) the compose tab shows the
 * mode read-only and points to how to change it, and the assignment tab mirrors it.
 */
test('run mode - not asked at creation, read-only on the compose tab, live is set by promotion', async ({
  page,
  request,
  cleanup,
}) => {
  const mapName = 'e2e-runmode-bg';
  const solName = 'e2e-runmode';
  const orgName = 'e2e-runmode-org';
  cleanup.track('solutions', solName);
  cleanup.track('maps', mapName);
  cleanup.track('organizations', orgName);
  await cleanup.reclaim();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  expect((await request.post('/api/v1/organizations', { ...auth, data: { name: orgName } })).ok()).toBeTruthy();
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name: mapName } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };
  await publishBackgroundVersion(request, auth, map.id);

  const dialog = page.getByRole('dialog');
  await page.goto('/solutions');
  await page.getByRole('button', { name: '추가' }).click();

  // (1) There is **no** mode field: a new solution is a draft and a draft is simulation.
  //    Only the two simulator fields appear; the way to live is the promotion gate.
  await expect(dialog.getByTestId('solution-run-mode')).toHaveCount(0);
  await expect(dialog.getByRole('combobox', { name: /주문 시뮬레이터/ })).toBeVisible();
  await expect(dialog.getByRole('combobox', { name: /로봇 시뮬레이터/ })).toBeVisible();

  // (2) It is created without simulators: some sites have no installation yet.
  await dialog.getByLabel('이름').fill(solName);
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  await dialog.getByRole('combobox', { name: '배경', exact: true }).click();
  await page.getByRole('option', { name: mapName }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  const list = (await (
    await request.get(`/api/v1/solutions?filter[name]=${encodeURIComponent(solName)}`, auth)
  ).json()) as {
    items: Array<{
      id: string;
      environment_profile: string;
      sim_order_sw_instance_id?: string | null;
      sim_robot_sw_instance_id?: string | null;
    }>;
  };
  const created = list.items[0];
  expect(created.environment_profile).toBe('SIMULATION');
  expect(created.sim_order_sw_instance_id ?? null).toBeNull();
  expect(created.sim_robot_sw_instance_id ?? null).toBeNull();

  // (3) The lifecycle pill states the mode, and start is rejected **naming the missing ones**.
  await page.goto(`/solutions/${created.id}`);
  await expect(page.getByTestId('solution-lifecycle-chip')).toHaveText('시뮬레이션');
  const runModeRow = page.getByTestId('solution-run-mode-row');
  await expect(runModeRow).toBeVisible();
  await page.getByRole('button', { name: '시작', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('주문 시뮬레이터와 로봇 시뮬레이터');

  // (4) The compose tab's mode is **read-only**: both options show but are disabled, and the tooltip says how it changes.
  const segment = runModeRow.getByTestId('solution-run-mode');
  await expect(segment.getByRole('button', { name: '라이브' })).toBeDisabled();
  await expect(segment.getByRole('button', { name: '시뮬레이션' })).toBeDisabled();
  await segment.hover();
  await expect(page.getByRole('tooltip')).toHaveText('라이브로 올리는 것은 승격 게이트입니다');
  // Simulators are edited on a draft through "Edit" (the list is just empty when this dev DB has no installation).
  await page.getByTestId('detail-edit').click();
  await expect(runModeRow.getByRole('combobox', { name: /주문 시뮬레이터/ })).toBeVisible();
  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();

  // The assignment tab mirrors the same fact **read-only**.
  await page.getByRole('tab', { name: '로봇 배정' }).click();
  await expect(page.getByTestId('solution-run-mode-mirror')).toContainText('시뮬레이션');
});

/**
 * The fleet card's origin line belongs to the solution on screen: picking another live solution
 * whose history cannot be read leaves no origin line behind from the one shown before.
 */
test('fleet origin - a failed history read shows no origin from the solution shown before', async ({
  page,
  request,
  cleanup,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const keys = ['a', 'b'] as const;
  for (const key of keys) {
    cleanup.track('solutions', `e2e-origin-${key}`);
    cleanup.track('maps', `e2e-origin-bg-${key}`);
  }
  await cleanup.reclaim();
  const ids: Record<(typeof keys)[number], string> = { a: '', b: '' };
  for (const key of keys) {
    const map = (await (
      await request.post('/api/v1/maps', { ...auth, data: { name: `e2e-origin-bg-${key}` } })
    ).json()) as { id: string };
    await publishBackgroundVersion(request, auth, map.id);
    const created = await request.post('/api/v1/solutions', {
      ...auth,
      data: {
        name: `e2e-origin-${key}`,
        map_id: map.id,
        fleet_sw_instance_id: await standInFleetInstall(request, auth, `e2e-stand-in-origin-${key}`),
      },
    });
    expect(created.status(), await created.text()).toBe(201);
    ids[key] = ((await created.json()) as { id: string }).id;
    const overlay = await request.put(`/api/v1/solutions/${ids[key]}/overlay`, {
      ...auth,
      data: { data: PROMOTABLE_OVERLAY },
    });
    expect(overlay.ok(), `overlay (${overlay.status()})`).toBeTruthy();
    const promoted = (await (
      await request.post(`/api/v1/solutions/${ids[key]}/promote`, {
        ...auth,
        data: { force_approved: true, force_reason: 'E2E origin line' },
      })
    ).json()) as { promoted: boolean };
    expect(promoted.promoted).toBe(true);
  }

  const show = async (name: string) => {
    await page.getByPlaceholder('이름으로 검색').fill(name);
    await rowByName(page, name).click();
    await expect(page.getByRole('heading', { name })).toBeVisible();
    await page.getByRole('tab', { name: '구성' }).click();
  };
  await page.goto('/solutions');
  await show('e2e-origin-a');
  await expect(page.getByTestId('solution-fleet-origin')).toBeVisible();
  await page.route(`**/api/v1/solutions/${ids.b}/history`, (route) =>
    route.fulfill({ status: 503, contentType: 'application/json', body: '{}' }),
  );
  await show('e2e-origin-b');
  await expect(page.getByTestId('solution-fleet-origin')).toHaveCount(0);
});
