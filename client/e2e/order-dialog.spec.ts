import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { type Page } from '@playwright/test';
import { expect, test } from './fixtures';

/**
 * SW 업데이트 주문 다이얼로그 E2E (TASK-064 ④-d, #157).
 *
 * fleet-monitor 와 같은 규율 — Fleet(:8081)은 안 띄우고 **WS 를 가로채** 로스터를
 * 흘리고, 계열/버전은 `/sw-releases` 를, 제출은 Fleet `/orders` 를 **가로채** 판정을
 * 돌려준다. 그래서 "다이얼로그 렌더 → 릴리즈·대상 선택 → 제출 → 알림/거부" 전
 * 구간을 실제 브라우저에서 두 서버를 동시에 띄우지 않고 확인한다. 실 3서버
 * 왕복(로봇이 실제로 나갔다 돌아옴)은 ④-c 와 같은 다중프로세스 게이트.
 */

const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/fleet.json', import.meta.url)), 'utf8'),
) as { order: { release: string } };

const WS_URL = 'ws://127.0.0.1:8081/ws';
const ORDERS_URL = 'http://127.0.0.1:8081/orders';

const ROBOT = (id: string, serial: string, status: string, mode: string) => ({
  robot_id: id,
  serial_number: serial,
  x: 10,
  y: 20,
  theta: 0,
  velocity: 0.4,
  mode,
  health: 'Nominal',
  battery: 0.8,
  localized: true,
  current_task: null,
  status,
  route: [] as string[],
});

function frame() {
  return JSON.stringify({
    sim_time_ms: 4200,
    robots: [
      ROBOT('11111111-1111-1111-1111-111111111111', 'E2E-AMR-001', 'Ready', 'Automatic'),
      ROBOT('22222222-2222-2222-2222-222222222222', 'E2E-AMR-002', 'Working', 'Manual'),
    ],
    events: [],
    missions: [],
    orders: [],
    zones: [],
    chargers: [],
  });
}

const RELEASES = {
  items: [
    release('r-drive-420', 'p-drive', 'robot-drive', '4.2.0'),
    release('r-drive-416', 'p-drive', 'robot-drive', '4.1.6'),
    release('r-agent-241', 'p-agent', 'probe-agent', '2.4.1'),
  ],
  page: 0,
  page_size: 200,
  total: 3,
};

function release(id: string, packageId: string, packageName: string, version: string) {
  return {
    id,
    package_id: packageId,
    package_name: packageName,
    version,
    artifact_count: 1,
    os_list: 'linux',
    target_device_type: 'robot',
    total_size_bytes: 1024,
    created_at: '2026-08-14T00:00:00Z',
  };
}

/** CORS 헤더 — 브라우저가 교차 출처 POST 를 preflight 하므로 OPTIONS 도 응답한다. */
const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-methods': 'POST, OPTIONS',
  'access-control-allow-headers': 'authorization, content-type',
};

async function stubOrders(page: Page, receipt: Record<string, unknown>) {
  await page.route(ORDERS_URL, async (route) => {
    if (route.request().method() === 'OPTIONS') {
      await route.fulfill({ status: 204, headers: CORS });
      return;
    }
    await route.fulfill({
      status: 200,
      headers: { ...CORS, 'content-type': 'application/json' },
      body: JSON.stringify(receipt),
    });
  });
}

async function openDialog(page: Page) {
  await page.routeWebSocket(WS_URL, (ws) => ws.send(frame()));
  await page.route('**/sw-releases**', (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(RELEASES) }),
  );
  await page.goto('/fleet');
  // 기본 필터는 '전체' — 주 액션(+ 주문 추가)이 다이얼로그를 연다.
  await page.locator('[data-primary-action]').click();
  await expect(page.getByRole('dialog')).toBeVisible();
}

test('주문 다이얼로그 — 릴리즈·대상을 골라 제출하면 수용 알림이 선다', async ({ page }) => {
  await stubOrders(page, { accepted: true, order_id: 'o-1', mission_count: 1 });
  await openDialog(page);

  const dialog = page.getByRole('dialog');
  // 종류 탭 4개 · SW 업데이트가 선 채로 열린다.
  await expect(dialog.locator('[data-order-kind]')).toHaveCount(4);
  await expect(dialog.getByText(ko.order.release)).toBeVisible();
  // 로스터가 다이얼로그 어휘로 뜬다(시리얼).
  await expect(dialog.getByText('E2E-AMR-001')).toBeVisible();

  // 릴리즈 = 계열 → 버전 2단.
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: 'robot-drive' }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: '4.2.0' }).click();

  // 대상 로봇 하나 체크.
  await dialog.getByRole('option', { name: /E2E-AMR-001/ }).click();

  await page.locator('[data-order-submit]').click();

  // 성공 = 다이얼로그가 닫히고 운영 현황에 한 줄.
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.locator('[data-order-notice]')).toContainText('robot-drive');
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('주문 다이얼로그 — 서버 거부(정비 지점 없음)가 폼에 돌아온다', async ({ page }) => {
  await stubOrders(page, { accepted: false, rejection: 'NoServicePoint' });
  await openDialog(page);

  const dialog = page.getByRole('dialog');
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: 'robot-drive' }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: '4.2.0' }).click();
  await dialog.getByRole('option', { name: /E2E-AMR-001/ }).click();

  await page.locator('[data-order-submit]').click();

  // 거부는 제자리에 — 다이얼로그는 열린 채, 거부 박스가 선다.
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();
  await expect(page.getByRole('dialog')).toBeVisible();
});

test('주문 다이얼로그 — 릴리즈·대상 누락은 왕복 없이 화면이 먼저 잡는다', async ({ page }) => {
  await openDialog(page);

  const dialog = page.getByRole('dialog');
  // 아무것도 안 고르고 제출 → 화면이 두 누락을 즉시 잡는다(POST 없음).
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();
});
