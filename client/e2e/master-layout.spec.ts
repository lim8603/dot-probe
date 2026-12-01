import { type Page } from '@playwright/test';

import { expect, test } from './fixtures';
import { genericRowByName, rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * Structure guard for the two-pane master-detail layout.
 *
 * The master views put a 452 px list on the left and the detail on the right. This layout
 * regresses silently: stacking the detail under the list still renders fine, and per-view
 * tests pass because they only check that elements are visible.
 *
 * So this pins geometry, not text: does the detail panel sit to the right of the list?
 */

/** Screen positions of the list (DataGrid) and the detail panel; fails when either is missing. */
async function panelBoxes(page: Page) {
  const grid = page.locator('.MuiDataGrid-root').first();
  await expect(grid).toBeVisible();
  const listBox = await grid.boundingBox();

  // The detail shows the selected item's name as a level 2 heading (`MasterDetailShell`). The
  // list title is an h6, so grabbing any heading would catch the list title first and wrongly
  // conclude that the detail sits inside the list.
  const heading = page.getByRole('heading', { level: 2 }).first();
  await expect(heading).toBeVisible();
  const detailBox = await heading.boundingBox();

  expect(listBox, 'list bounding box').not.toBeNull();
  expect(detailBox, 'detail bounding box').not.toBeNull();
  return { listBox: listBox!, detailBox: detailBox! };
}

const VIEWS = [
  // Robots use pattern B: the list holds models, and instances (serials) live in the right detail.
  { path: '/master/robots', label: '로봇', seeded: SEED.robotModel },
  { path: '/master/users', label: '사용자', seeded: SEED.user },
  { path: '/master/organizations', label: '조직', seeded: SEED.organization },
  // Equipment also uses pattern B (ADR-062): the list holds types, and instances live in
  // the right detail. The seeded instances sit under the generic Charger type (a system row
  // named after its kind), so pick that type's row.
  { path: '/master/equipments', label: '설비', seeded: '충전기', generic: true },
  { path: '/master/backgrounds', label: '배경', seeded: SEED.map },
  { path: '/master/job-templates', label: '작업양식', seeded: SEED.jobTemplate },
];

for (const view of VIEWS) {
  test(`${view.label}: the detail sits beside the list, not below it`, async ({ page }) => {
    await page.goto(view.path);

    // Pick the seeded row, not the first row. The first row depends on what one machine's dev
    // DB holds, so whether the guard passed depended on data rather than layout: an empty view
    // quietly skipped and missed regressions, and another machine measured a different row.
    const row = 'generic' in view ? genericRowByName(page, view.seeded) : rowByName(page, view.seeded);
    await expect(
      row,
      `${view.label}: seeded row "${view.seeded}" is missing; check that the seed project ran`,
    ).toBeVisible();
    await row.click();

    const { listBox, detailBox } = await panelBoxes(page);

    // The detail heading starts right of the list's right edge, so the two sit side by side.
    // Stacked vertically, detailBox.x falls in the list's column and this fails.
    expect(
      detailBox.x,
      `${view.label}: the detail (x=${Math.round(detailBox.x)}) must start past the list's right edge (${Math.round(
        listBox.x + listBox.width,
      )})`,
    ).toBeGreaterThan(listBox.x + listBox.width);
  });
}

test('before a selection the right side is a guide surface, not blank space', async ({ page }) => {
  await page.goto('/master/organizations');
  // A list is shown with nothing selected. A blank right side here would be
  // indistinguishable from a broken screen.
  await expect(page.locator('.MuiDataGrid-root').first()).toBeVisible();
  await expect(page.getByRole('heading', { name: /선택하세요$/ })).toBeVisible();
});

/**
 * Toolbar buttons stay on one line in a narrow panel.
 *
 * When flex squeezes a button inside the 452 px list panel, its label splits vertically one
 * character at a time. The button is still visible and clickable, so role- and name-based
 * assertions all pass; like the layout regression, it is caught by geometry, not text.
 */
test('toolbar buttons do not split vertically in the narrow list panel', async ({ page }) => {
  await page.goto('/master/backgrounds');
  // The toolbar's remaining button is Add, which also covers import.
  const button = page.getByRole('button', { name: '추가' });
  await expect(button).toBeVisible();
  const box = await button.boundingBox();
  expect(box).not.toBeNull();
  expect(
    box!.height,
    `add button is ${Math.round(box!.width)}x${Math.round(box!.height)} px; a height above the width means the label split vertically`,
  ).toBeLessThan(box!.width);
});

/**
 * The filter row stays on one line. A floating-label combo used to wrap onto two or three
 * lines in the 452 px list, and every element stays visible when it wraps, so per-view
 * tests miss it. Measures, at the narrowest width, whether the search field and the combos
 * share a vertical centre.
 */
const FILTER_VIEWS = [
  '/master/robots',
  '/master/users',
  '/master/organizations',
  '/master/equipments',
  '/master/backgrounds',
  '/master/job-templates',
  '/master/work-instructions',
  '/master/protocols',
  '/master/payloads',
  '/solutions',
];

for (const path of FILTER_VIEWS) {
  test(`${path}: the filter row stays on one line`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto(path);
    // The list toolbar is the one holding the search field; the app bar toolbar has no input.
    const toolbar = page.locator('.MuiToolbar-root').filter({ has: page.getByRole('textbox') }).first();
    const controls = toolbar.locator('input[type="text"], [role="combobox"]');
    await expect(controls.first()).toBeVisible();
    const centers: number[] = [];
    for (const control of await controls.all()) {
      const box = await control.boundingBox();
      if (box) centers.push(box.y + box.height / 2);
    }
    expect(centers.length, `${path}: no filter controls`).toBeGreaterThan(0);
    const spread = Math.max(...centers) - Math.min(...centers);
    expect(spread, `${path}: filter controls' vertical centres differ by ${Math.round(spread)} px; the row wrapped`).toBeLessThan(4);
  });
}

/** The list's last action column fits inside the 452 px pane; column widths that add up to more clip it silently. */
for (const path of FILTER_VIEWS) {
  test(`${path}: the list's action column is not clipped`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto(path);
    const grid = page.locator('.MuiDataGrid-root').first();
    await expect(grid.locator('.MuiDataGrid-columnHeader').first()).toBeVisible();
    const actions = grid.locator('.MuiDataGrid-columnHeader[data-field="_actions"]');
    if ((await actions.count()) === 0) return; // Read-only list with no action column.
    const g = await grid.boundingBox();
    const a = await actions.boundingBox();
    expect(a!.x + a!.width, `${path}: the action column's right edge is outside the list`).toBeLessThanOrEqual(g!.x + g!.width + 1);
  });
}
