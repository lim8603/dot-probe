import { expect, test, type Page } from '@playwright/test';
import { rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * 기준정보 2단 마스터-디테일 구조 가드 (#111 — 시안 ↔ 실화면 동기화).
 *
 * #110·#111 이 아홉 뷰를 좌 452 px 목록 + 우 상세로 맞췄다. 이 배치는 **조용히
 * 되돌아간다**: 상세를 목록 아래에 쌓아도 화면은 멀쩡히 그려지고, 뷰별 테스트는
 * 요소가 보이는지만 보므로 전부 통과한다. 실제로 #110 이전에는 그 상태로 여러
 * 세션이 지나갔다.
 *
 * 그래서 문구가 아니라 **기하**를 고정한다 — 상세 패널이 목록의 오른쪽에 있는가.
 */

/** 목록(DataGrid)과 상세 패널의 화면 위치. 둘 다 없으면 실패한다. */
async function panelBoxes(page: Page) {
  const grid = page.locator('.MuiDataGrid-root').first();
  await expect(grid).toBeVisible();
  const listBox = await grid.boundingBox();

  // 상세는 선택된 대상의 이름을 **level 2** 제목으로 낸다(`MasterDetailShell`).
  // 목록 제목은 h6 이므로, 아무 heading 이나 잡으면 목록 제목이 먼저 걸려
  // "상세가 목록 안에 있다"는 엉뚱한 결론이 나온다.
  const heading = page.getByRole('heading', { level: 2 }).first();
  await expect(heading).toBeVisible();
  const detailBox = await heading.boundingBox();

  expect(listBox, 'list bounding box').not.toBeNull();
  expect(detailBox, 'detail bounding box').not.toBeNull();
  return { listBox: listBox!, detailBox: detailBox! };
}

const VIEWS = [
  // 로봇은 Pattern B — 목록은 **모델**이고 개체(serial)는 우측 상세에 산다.
  { path: '/master/robots', label: '로봇', seeded: SEED.robotModel },
  { path: '/master/users', label: '사용자', seeded: SEED.user },
  { path: '/master/organizations', label: '조직', seeded: SEED.organization },
  // 설비도 Pattern B(ADR-062) — 목록은 **타입**이고 개체는 우측 상세에 산다. 시드 개체는
  // 범용 충전기 타입(0039 시스템 행, 이름 = kind) 아래 있으므로 그 타입 행을 고른다.
  { path: '/master/equipments', label: '설비', seeded: 'Charger' },
  { path: '/master/backgrounds', label: '배경', seeded: SEED.map },
  { path: '/master/job-templates', label: '작업양식', seeded: SEED.jobTemplate },
];

for (const view of VIEWS) {
  test(`${view.label} — 상세가 목록 아래가 아니라 옆에 선다`, async ({ page }) => {
    await page.goto(view.path);

    // 첫 행이 아니라 **시드된 행**을 고른다 (#115, 이월 A9). 첫 행은 그 머신의
    // 개발 DB 에 무엇이 들어 있느냐에 달려 있어서, 이 가드가 통과하는지가
    // 배치가 아니라 데이터에 좌우됐다 — 뷰가 비면 조용히 skip 되어 회귀를
    // 놓치고, 다른 머신에서는 아예 다른 행을 잰다.
    const row = rowByName(page, view.seeded);
    await expect(
      row,
      `${view.label}: 시드 행 "${view.seeded}" 이 없다 — seed 프로젝트가 돌았는지 확인`,
    ).toBeVisible();
    await row.click();

    const { listBox, detailBox } = await panelBoxes(page);

    // 상세 제목이 목록의 오른쪽 끝보다 오른쪽에서 시작한다 = 나란히 놓였다.
    // 세로로 쌓이면 detailBox.x 가 목록과 같은 열에 들어와 이 조건이 깨진다.
    expect(
      detailBox.x,
      `${view.label}: 상세(x=${Math.round(detailBox.x)})가 목록 오른쪽 끝(${Math.round(
        listBox.x + listBox.width,
      )}) 밖에 있어야 한다`,
    ).toBeGreaterThan(listBox.x + listBox.width);
  });
}

test('선택 전에는 오른쪽이 빈 여백이 아니라 안내 표면이다', async ({ page }) => {
  await page.goto('/master/organizations');
  // 목록은 떠 있는데 고른 것이 없는 상태 — 여기서 오른쪽이 비면 "고장"과
  // 구분되지 않는다(#109 EmptyState 도입 이유와 같은 규율).
  await expect(page.locator('.MuiDataGrid-root').first()).toBeVisible();
  await expect(page.getByRole('heading', { name: /선택하세요$/ })).toBeVisible();
});

/**
 * 툴바 버튼은 좁은 패널에서도 한 줄로 남는다 (#113 육안 적발).
 *
 * 452 px 목록 패널 안에서 flex 가 버튼을 짜내면 라벨이 **글자 단위로 세로로**
 * 쪼개진다("임/포/트"). 그래도 버튼은 보이고 눌리므로 역할·이름 기반 단언은
 * 전부 통과한다 — 배치 회귀와 같은 클래스라 문구가 아니라 **기하**로 잡는다.
 *
 * 원인은 `BackgroundsView` 만 toolbarSlot 을 `<Stack>` 으로 한 겹 감싸 공용
 * `fillHeight` 규칙(`> .MuiTextField-root:first-of-type`)이 검색 필드에 닿지
 * 못한 것이었다. 다른 여덟 뷰처럼 감싸지 않는 형태로 되돌렸다.
 */
test('좁은 목록 패널에서도 툴바 버튼이 세로로 쪼개지지 않는다', async ({ page }) => {
  await page.goto('/master/backgrounds');
  // #191: 「임포트」는 「+ 추가」에 흡수됐다 — 툴바의 남은 버튼이 추가다.
  const button = page.getByRole('button', { name: '추가' });
  await expect(button).toBeVisible();
  const box = await button.boundingBox();
  expect(box).not.toBeNull();
  expect(
    box!.height,
    `임포트 버튼이 ${Math.round(box!.width)}x${Math.round(box!.height)} px — 높이가 폭을 넘으면 라벨이 세로로 쪼개진 것이다`,
  ).toBeLessThan(box!.width);
});

/**
 * 필터 행은 **한 줄**이다(TASK-189 A1). 떠 있는 라벨 콤보가 452 px 목록에서 2~3줄로 꺾이던 자리 —
 * 꺾여도 요소는 전부 보이므로 뷰별 테스트로는 안 잡힌다. 가장 좁은 폭에서 검색 칸과 콤보의
 * 세로 중심이 같은지를 잰다.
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
  test(`${path} — 필터 행이 한 줄로 선다`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto(path);
    // 목록 툴바 = 검색 칸을 든 툴바(앱바 툴바에는 입력이 없다).
    const toolbar = page.locator('.MuiToolbar-root').filter({ has: page.getByRole('textbox') }).first();
    const controls = toolbar.locator('input[type="text"], [role="combobox"]');
    await expect(controls.first()).toBeVisible();
    const centers: number[] = [];
    for (const control of await controls.all()) {
      const box = await control.boundingBox();
      if (box) centers.push(box.y + box.height / 2);
    }
    expect(centers.length, `${path}: 필터 컨트롤이 없다`).toBeGreaterThan(0);
    const spread = Math.max(...centers) - Math.min(...centers);
    expect(spread, `${path}: 필터 컨트롤 세로 중심 차 ${Math.round(spread)} px — 줄이 꺾였다`).toBeLessThan(4);
  });
}

/** 목록의 마지막 「액션」 열이 452 px 칸 안에 온전히 든다 — 열 폭 합이 넘치면 조용히 잘린다(#212 설비 목록). */
for (const path of FILTER_VIEWS) {
  test(`${path} — 목록의 액션 열이 잘리지 않는다`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto(path);
    const grid = page.locator('.MuiDataGrid-root').first();
    await expect(grid.locator('.MuiDataGrid-columnHeader').first()).toBeVisible();
    const actions = grid.locator('.MuiDataGrid-columnHeader[data-field="_actions"]');
    if ((await actions.count()) === 0) return; // 읽기 전용 목록 — 액션 열이 없다
    const g = await grid.boundingBox();
    const a = await actions.boundingBox();
    expect(a!.x + a!.width, `${path}: 액션 열 오른쪽 끝이 목록 밖`).toBeLessThanOrEqual(g!.x + g!.width + 1);
  });
}
