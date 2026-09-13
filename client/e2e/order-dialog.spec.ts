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

/** 이동·운반의 지점 목록은 라이브 솔루션 오버레이(영역·설비)에서 온다 — 영역/설비를 목으로 세운다. */
const SOLUTION = {
  id: 'sol-e2e',
  name: 'e2e-sol',
  map_id: 'map-e2e',
  state: 'Running',
  lifecycle: 'live',
};
const OVERLAY = {
  solution_id: 'sol-e2e',
  version: 1,
  data: {
    zones: [{ id: 'ZB', name: '적재 B', taxonomy: 'work', polygon: [[0, 0], [2, 0], [2, 2]] }],
    equipments: [{ id: 'C2', label: '충전기 C2', equipment_type: 'charger', pose: { x: 3, y: 3, theta: 0 } }],
  },
};
const PAYLOADS = { items: [{ id: 'pl-1', name: '톤백' }], page: 0, page_size: 200, total: 1 };

/** 작업양식 목록 — 각 행이 자리(`placeholders`)를 실어 온다(서버가 파생). 하나는
 * 자리 있는 코스, 하나는 자리 없는 순찰(그대로 제출되는 경우). */
const JOB_TEMPLATES = {
  items: [
    {
      id: 'jt-1',
      name: '집하 코스',
      description: null,
      mission_skeleton: [],
      organization_id: null,
      created_at: '2026-08-14T00:00:00Z',
      updated_at: '2026-08-14T00:00:00Z',
      version: 1,
      placeholders: ['station'],
    },
    {
      id: 'jt-2',
      name: '고정 순찰',
      description: null,
      mission_skeleton: [],
      organization_id: null,
      created_at: '2026-08-14T00:00:00Z',
      updated_at: '2026-08-14T00:00:00Z',
      version: 1,
      placeholders: [],
    },
  ],
  page: 0,
  page_size: 200,
  total: 2,
};

/** 작업양식 목록을 목으로 세운다(작업 탭의 양식·자리 원천). */
async function openDialogJobs(page: Page) {
  await page.route(/\/job-templates/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(JOB_TEMPLATES) }),
  );
  await openDialog(page);
}

/** 라이브 솔루션 + 오버레이(영역·설비) + 운반물을 목으로 세운다(이동·운반 지점 원천). */
async function openDialogLive(page: Page) {
  await page.route(/\/solutions\?/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [SOLUTION], page: 0, page_size: 100, total: 1 }),
    }),
  );
  await page.route(/\/solutions\/[^/]+\/overlay/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(OVERLAY) }),
  );
  await page.route(/\/payloads/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(PAYLOADS) }),
  );
  await openDialog(page);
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

test('주문 다이얼로그 — 이동/운반 탭의 누락도 화면이 먼저 잡는다', async ({ page }) => {
  await openDialog(page);
  const dialog = page.getByRole('dialog');

  // 이동: 목적지 없이 제출 → 화면이 잡는다(라이브 솔루션 없이 지점이 비어도).
  await dialog.locator('[data-order-kind="move"]').click();
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();

  // 운반: 출발·도착·운반물 없이 제출 → 화면이 잡는다.
  await dialog.locator('[data-order-kind="carry"]').click();
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();
});

test('주문 다이얼로그 — 이동 탭: 목적지(영역·설비)를 골라 제출하면 수용 알림이 선다', async ({ page }) => {
  await stubOrders(page, { accepted: true, order_id: 'o-2', mission_count: 1 });
  await openDialogLive(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="move"]').click();
  // 지점 드롭다운(영역·설비 혼합)에서 목적지 선택.
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();
  // 지목 없음(기본) 그대로 — 관제가 배차한다.

  await page.locator('[data-order-submit]').click();
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('주문 다이얼로그 — 작업 탭: 양식을 골라 자리를 채워 제출하면 수용 알림이 선다', async ({ page }) => {
  await stubOrders(page, { accepted: true, order_id: 'o-4', mission_count: 1 });
  await openDialogJobs(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="job"]').click();
  // 양식 선택 → 그 양식의 자리(station)만큼 입력 칸이 선다(서버가 파생한 목록).
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '집하 코스' }).click();
  await dialog.locator('[data-order-binding="station"]').fill('STK-01');

  await page.locator('[data-order-submit]').click();
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('주문 다이얼로그 — 작업 탭: 자리 없는 양식은 그대로 제출된다', async ({ page }) => {
  await stubOrders(page, { accepted: true, order_id: 'o-5', mission_count: 1 });
  await openDialogJobs(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="job"]').click();
  // 자리 없는 양식 → 채울 칸 없이 안내만 서고, 그대로 제출된다.
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '고정 순찰' }).click();
  await expect(dialog.locator('[data-order-no-bindings]')).toBeVisible();

  await page.locator('[data-order-submit]').click();
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('주문 다이얼로그 — 작업 탭: 양식·자리 누락은 화면이 먼저 잡는다', async ({ page }) => {
  await openDialogJobs(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="job"]').click();
  // 양식 없이 제출 → 화면이 잡는다(POST 없음).
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();

  // 양식은 골랐으나 자리를 비운 채 제출 → 화면이 빈 자리를 먼저 잡는다.
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '집하 코스' }).click();
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();
});

test('주문 다이얼로그 — 운반 탭: 출발=도착은 인라인으로, 다른 지점이면 제출된다', async ({ page }) => {
  await stubOrders(page, { accepted: true, order_id: 'o-3', mission_count: 1 });
  await openDialogLive(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="carry"]').click();
  // 출발·도착을 같은 영역으로 → 인라인 경고(서버까지 안 보낸다).
  await dialog.getByRole('combobox').nth(0).click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();
  await expect(dialog.locator('[data-order-same-location]')).toBeVisible();

  // 도착을 설비로 바꾸고 운반물 선택 → 제출.
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: /C2 충전기 C2/ }).click();
  await dialog.getByRole('combobox').nth(2).click();
  await page.getByRole('option', { name: '톤백' }).click();

  await page.locator('[data-order-submit]').click();
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});
