import { expect, test, type Page } from '@playwright/test';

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
  { path: '/master/robots', label: '로봇' },
  { path: '/master/users', label: '사용자' },
  { path: '/master/organizations', label: '조직' },
  { path: '/master/equipments', label: '장비' },
  { path: '/master/backgrounds', label: '배경' },
  { path: '/master/job-templates', label: '작업 템플릿' },
];

for (const view of VIEWS) {
  test(`${view.label} — 상세가 목록 아래가 아니라 옆에 선다`, async ({ page }) => {
    await page.goto(view.path);

    const firstRow = page.locator('.MuiDataGrid-row').first();
    // 데이터가 없는 뷰는 이 가드의 대상이 아니다 — 빈 상태는 별도 관심사다.
    if ((await firstRow.count()) === 0) test.skip(true, `${view.label}: 행 없음`);
    await firstRow.click();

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
  const button = page.getByRole('button', { name: '임포트' });
  await expect(button).toBeVisible();
  const box = await button.boundingBox();
  expect(box).not.toBeNull();
  expect(
    box!.height,
    `임포트 버튼이 ${Math.round(box!.width)}x${Math.round(box!.height)} px — 높이가 폭을 넘으면 라벨이 세로로 쪼개진 것이다`,
  ).toBeLessThan(box!.width);
});
