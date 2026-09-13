import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';

// 문구는 번들에서 읽는다 — 하드코딩하면 번역을 고칠 때마다 테스트가 깨지고,
// 그건 회귀가 아니다. 고정하는 것은 **구조**(role/aria/경로)다.
const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/common.json', import.meta.url)), 'utf8'),
) as {
  app: { brand: string; brandSub: string };
  nav: Record<string, string> & { section: Record<string, string> };
};

/**
 * 앱 셸 E2E (#110 — 시안 ↔ 실화면 동기화).
 *
 * 여기 있는 것들은 전부 **시안에는 있는데 구현이 없던** 항목이다. 화면 전체에
 * 걸리는 프레임이라 뷰별 테스트 어디에도 자연스럽게 끼지 않았고, 그래서 여러
 * 세션 동안 아무도 그 부재를 알아차리지 못했다.
 */

test('앱바는 제품 이름을 말한다 — 화면 이름이 아니라', async ({ page }) => {
  await page.goto('/fleet');
  const banner = page.getByRole('banner');
  await expect(banner.getByText(ko.app.brand, { exact: true })).toBeVisible();
  await expect(banner.getByText(ko.app.brandSub, { exact: true })).toBeVisible();

  // 기준정보로 옮겨도 앱바 문구는 그대로다. 예전엔 여기서도 "관제"라고 적혀
  // SideNav 의 관제 항목과 충돌했다.
  await page.getByRole('link', { name: ko.nav.users, exact: true }).click();
  await page.waitForURL('**/master/users');
  await expect(banner.getByText(ko.app.brand, { exact: true })).toBeVisible();
});

test('브레드크럼은 섹션 / 화면을 따라간다', async ({ page }) => {
  await page.goto('/fleet');
  const crumb = page.getByLabel(ko.nav.breadcrumb);
  await expect(crumb).toContainText(ko.nav.section.operations);
  await expect(crumb).toContainText(ko.nav.fleet);

  await page.getByRole('link', { name: ko.nav.users, exact: true }).click();
  await page.waitForURL('**/master/users');
  await expect(crumb).toContainText(ko.nav.section.master);
  await expect(crumb).toContainText(ko.nav.users);

  // 솔루션 섹션(#196): 메뉴 = 「관리」, 브레드크럼 = 「솔루션 / 솔루션 관리」 두 칸, 제목 = 마지막 칸(#195 D7).
  await page.getByRole('link', { name: ko.nav.solutions, exact: true }).click();
  await page.waitForURL('**/solutions');
  await expect(crumb).toContainText(ko.nav.section.solutions);
  await expect(crumb).toContainText(ko.nav.page.solutions);
  await expect(page.getByRole('heading', { name: ko.nav.page.solutions, exact: true })).toBeVisible();

  // 남은 자리표시자도 같은 규칙 — 메뉴 「비교」, 제목 「솔루션 비교」.
  await page.getByRole('link', { name: ko.nav.compare, exact: true }).click();
  await page.waitForURL('**/solutions/compare');
  await expect(crumb).toContainText(ko.nav.page.compare);
  await expect(page.getByRole('heading', { name: ko.nav.page.compare, exact: true })).toBeVisible();

  // 승격 항목은 없다 (B59 · Master #198) — 옛 주소는 목록으로 넘어간다.
  await expect(page.getByRole('link', { name: '승격', exact: true })).toHaveCount(0);
  await page.goto('/solutions/promote');
  await page.waitForURL('**/solutions');
  await expect(page.getByRole('heading', { name: ko.nav.page.solutions, exact: true })).toBeVisible();
});

test('SideNav 접기 — 라벨이 사라져도 이동은 툴팁으로 남는다', async ({ page }) => {
  await page.goto('/fleet');
  await expect(page.getByRole('link', { name: ko.nav.users, exact: true })).toBeVisible();

  // 데스크톱 Drawer 로 좁힌다: 모바일 임시 Drawer 는 `keepMounted` 라 화면에
  // 없어도 DOM 에 남아 있고, 문서 전역으로 세면 그쪽 라벨이 잡힌다.
  const desktopNav = page.locator('[data-nav="desktop"]');
  // 양성 대조 — 접기 전에 라벨이 **있다**는 것을 먼저 단언한다. 이게 없으면
  // 아래 `toHaveCount(0)` 은 스코프가 빈 경우에도 통과한다(#124 실측: 선택자가
  // 실재하지 않는 클래스를 가리키는 동안 이 단언이 계속 초록이었다).
  await expect(desktopNav.getByText(ko.nav.section.master, { exact: true })).toBeVisible();

  await page.getByRole('button', { name: ko.nav.collapse }).click();
  // 접히면 섹션 라벨이 사라진다 — 링크 자체는 접근성 이름(툴팁)으로 남는다.
  await expect(page.getByRole('button', { name: ko.nav.expand })).toBeVisible();
  await expect(desktopNav.getByText(ko.nav.section.master, { exact: true })).toHaveCount(0);

  await page.getByRole('button', { name: ko.nav.expand }).click();
  await expect(page.getByRole('link', { name: ko.nav.users, exact: true })).toBeVisible();
});

test('시뮬레이션은 네 번째 섹션이다 — 항목 3종과 라우트', async ({ page }) => {
  await page.goto('/fleet');
  const desktopNav = page.locator('[data-nav="desktop"]');
  await expect(desktopNav.getByText(ko.nav.section.simulation, { exact: true })).toBeVisible();

  // 섹션 순서 = 운영 / 솔루션 / 시뮬레이션 / 기준정보. 순서는 배치가 아니라
  // 사용 빈도 내림차순이라는 IA 원칙의 결과라, 뒤바뀌면 원칙이 깨진 것이다.
  const labels = await desktopNav
    .locator('.MuiListSubheader-root')
    .allInnerTexts();
  expect(labels).toEqual([
    ko.nav.section.operations,
    ko.nav.section.solutions,
    ko.nav.section.simulation,
    ko.nav.section.master,
    // 시스템(설정) — 솔루션 서버 전역 값의 자리(시안 `AppShell` #191). 맨 아래다.
    ko.nav.section.system,
  ]);

  // 「로봇」은 기준정보 절에도 있다 — 시뮬레이션 절(헤더 다음 목록) 안에서만 고른다.
  const simulationList = desktopNav
    .locator('.MuiList-root')
    .filter({ has: page.getByText(ko.nav.section.simulation, { exact: true }) });
  for (const [label, path] of [
    [ko.nav.orderSim, '/simulation/orders'],
    [ko.nav.robotSim, '/simulation/robots'],
    [ko.nav.environment, '/simulation/environment'],
  ] as const) {
    await simulationList.getByRole('link', { name: label, exact: true }).click();
    await page.waitForURL(`**${path}`);
    await expect(page.getByLabel(ko.nav.breadcrumb)).toContainText(ko.nav.section.simulation);
  }
});

test('뒤로/앞으로 — 갈 곳이 없으면 비활성이다', async ({ page }) => {
  await page.goto('/fleet');
  const back = page.getByRole('button', { name: ko.nav.back });
  const forward = page.getByRole('button', { name: ko.nav.forward });
  // 첫 화면에서는 양쪽 다 갈 곳이 없다. 여기서 화살표가 켜져 있으면 눌러도
  // 아무 일이 일어나지 않는 버튼이 되고, 그건 고장으로 읽힌다.
  await expect(back).toBeDisabled();
  await expect(forward).toBeDisabled();

  await page.getByRole('link', { name: ko.nav.users, exact: true }).click();
  await page.waitForURL('**/master/users');
  await expect(back).toBeEnabled();
  await expect(forward).toBeDisabled();

  await back.click();
  await page.waitForURL('**/fleet');
  await expect(forward).toBeEnabled();

  await forward.click();
  await page.waitForURL('**/master/users');
});
