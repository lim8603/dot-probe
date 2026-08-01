import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { apiToken } from './helpers';
import { expect, forceDeletePath, test } from './fixtures';

// 문구는 번들에서 읽는다 — 번역을 고칠 때마다 테스트가 깨지는 것은 회귀가 아니다.
const sim = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/simulation.json', import.meta.url)), 'utf8'),
) as {
  conn: Record<string, string>;
  reconcile: Record<string, string>;
  schedules: { title: string; summary: string; col: Record<string, string> };
  recent: { title: string };
  result: Record<string, string>;
};

const common = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/common.json', import.meta.url)), 'utf8'),
) as { nav: Record<string, string> & { section: Record<string, string> }; pendingContract: { value: string } };

/**
 * 오더 시뮬레이션 뷰 E2E (TASK-066 ②-a).
 *
 * order-sim 프로세스(:51071)는 이 스위트가 띄우지 않는다 — 관제가 Fleet `/ws`
 * 를 가로채는 것과 같은 방식으로 **`GET /state` 를 가로채** 실제 계약
 * (`servers/order-sim/src/lib.rs` `SimSnapshot`)과 같은 모양을 흘려보낸다.
 * 그래야 계약 → 파생 → 화면 전 구간을 브라우저에서 확인하면서 서버를 하나 더
 * 띄우지 않아도 된다.
 */

/** 서버 `SimSnapshot` 과 같은 모양. 필드를 바꾸면 여기가 먼저 깨져야 한다. */
function snapshot() {
  const now = Date.UTC(2026, 7, 1, 9, 0, 0);
  return {
    rate: 10,
    elapsed_ms: 905_250,
    wall_time_ms: now,
    schedules: [
      {
        name: '북측 창고',
        origin: 'N-WH-N',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        period_secs: 150,
        jitter_secs: 20,
        priority: 0,
        limit: null,
        paused: false,
        published: 12,
        next_due_in_ms: 90_000,
      },
      {
        name: '남측 창고',
        origin: 'N-WH-S',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        period_secs: 180,
        jitter_secs: 0,
        priority: 0,
        limit: null,
        paused: false,
        published: 9,
        next_due_in_ms: 120_000,
      },
      // 일시정지 — 셈에서 빠지고 카운트다운도 없어야 한다.
      {
        name: '회수 라인',
        origin: 'N-SHIP',
        destination: 'N-WH-N',
        payload_type: 'tote',
        period_secs: 300,
        jitter_secs: 0,
        priority: 0,
        limit: null,
        paused: true,
        published: 4,
        next_due_in_ms: null,
      },
    ],
    recent: [
      {
        external_id: 'OSIM-000025',
        schedule: '북측 창고',
        origin: 'N-WH-N',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        sim_time_ms: 900_000,
        wall_time_ms: now - 1_000,
        outcome: { kind: 'accepted', order_id: 'o25', state: 'processing' },
      },
      {
        external_id: 'OSIM-000024',
        schedule: '남측 창고',
        origin: 'N-WH-S',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        sim_time_ms: 880_000,
        wall_time_ms: now - 20_000,
        outcome: { kind: 'accepted', order_id: 'o24', state: 'completed' },
      },
      // 아무도 판정하지 않은 것 — 거부와 **다른 결과**로 읽혀야 한다.
      {
        external_id: 'OSIM-000023',
        schedule: '북측 창고',
        origin: 'N-WH-N',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        sim_time_ms: 860_000,
        wall_time_ms: now - 40_000,
        outcome: { kind: 'unreachable', message: 'connection refused' },
      },
    ],
    tally: {
      published: 25,
      accepted: 24,
      refused: 0,
      unreachable: 1,
      completed: 7,
      partially_completed: 0,
      failed: 0,
    },
  };
}

/** `GET /state` 를 가로챈다. `fail` 이면 시뮬레이터가 죽은 상황을 흉내낸다. */
async function stubOrderSim(page: Page, options: { fail?: boolean } = {}) {
  await page.route('**/state', (route) => {
    // Authorization 헤더가 preflight 를 유발한다 — 실서버의 OPTIONS 응답과
    // 같은 모양이라야 GET 이 브라우저를 통과한다.
    if (route.request().method() === 'OPTIONS') {
      return route.fulfill({
        status: 204,
        headers: {
          'access-control-allow-origin': '*',
          'access-control-allow-headers': 'authorization',
          'access-control-allow-methods': 'GET, OPTIONS',
        },
      });
    }
    if (options.fail) return route.abort('connectionrefused');
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify(snapshot()),
    });
  });
}

test('오더 시뮬 — 예약 목록이 합계·카운트다운·휴면 줄을 함께 말한다', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const schedules = page.getByRole('table').first();
  await expect(schedules.getByText('북측 창고', { exact: true })).toBeVisible();

  // 합계 = 예약 3건 · **활성 2**(일시정지 제외) · 시간당 44건(24+20).
  // 일시정지가 셈에 남으면 "시작하면 이만큼 나간다"가 거짓이 된다.
  await expect(page.getByText(/예약 3건/)).toBeVisible();
  await expect(page.getByText(/활성 2/)).toBeVisible();
  await expect(page.getByText(/시간당 예상 44건/)).toBeVisible();

  // 목적지별 유입 — 합류 지점의 부하는 예약 줄마다 흩어져 있어 합쳐야 보인다.
  await expect(page.getByText(/N-SHIP 44\/h/)).toBeVisible();

  // 카운트다운은 sim ms ÷ 배속(10×): 90,000 → 9 s.
  const north = schedules.getByRole('row').filter({ hasText: '북측 창고' });
  await expect(north).toContainText('00:09');
  // 다시 발행되지 않는 줄은 카운트다운이 없다 — 0 을 향해 줄어들면 곧 나갈 것처럼 읽힌다.
  const paused = schedules.getByRole('row').filter({ hasText: '회수 라인' });
  await expect(paused).toContainText('—');
});

test('오더 시뮬 — 대조는 계약이 없는 칸만 계약 부재로 말한다', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const reconcile = page.getByText(sim.reconcile.title, { exact: true }).locator('..').locator('..');
  await expect(reconcile).toContainText('25');
  await expect(reconcile).toContainText('24');

  // 거부·취소는 `OrderState` 에 없다 → 숫자가 아니라 계약 부재.
  // 0 으로 그리면 "한 건도 없었다"로 읽히는데 사실은 셀 수 없다는 뜻이다.
  await expect(reconcile.getByText(common.pendingContract.value)).toHaveCount(2);

  // 실패는 반대다 — `OrderFailed` 는 슬라이스 ①부터 실발행이므로 **진짜 0**.
  // 이 대조가 깨지면 계약 표시가 장식이 된다.
  const failedCell = reconcile
    .locator('div')
    .filter({ hasText: new RegExp(`^${sim.reconcile.failed}0$`) })
    .first();
  await expect(failedCell).toBeVisible();

  // 도달 실패는 거부와 다르다 — 아무도 판정하지 않았다.
  await expect(reconcile.getByText(/도달 실패 1건/)).toBeVisible();
});

test('오더 시뮬 — 최근 발행은 결과를 글로 말한다 (색만으로 말하지 않는다)', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const recent = page.getByRole('table').last();
  await expect(recent.getByText('OSIM-000025')).toBeVisible();
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000025' })).toContainText(
    sim.result.processing,
  );
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000024' })).toContainText(
    sim.result.completed,
  );
  // 판정받지 못한 것과 거부당한 것이 같은 글자로 뜨면 대조가 거짓말을 한다.
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000023' })).toContainText(
    sim.result.unreachable,
  );
});

test('오더 시뮬 — 시뮬레이터가 죽어도 숫자는 남기되, 남았다는 사실을 말한다', async ({ page }) => {
  // 한 번 받은 뒤 끊는다. 화면을 비우면 "시뮬레이터가 아무것도 안 했다"로
  // 읽히고, 마지막 숫자를 그대로 띄운 채 "연결됨"이라 말하는 것은 이 화면에서
  // 가장 위험한 거짓말이다(시안 §2.5). 둘 다 아니어야 한다.
  let alive = true;
  await page.route('**/state', (route) => {
    if (route.request().method() === 'OPTIONS') {
      return route.fulfill({
        status: 204,
        headers: {
          'access-control-allow-origin': '*',
          'access-control-allow-headers': 'authorization',
          'access-control-allow-methods': 'GET, OPTIONS',
        },
      });
    }
    if (!alive) return route.abort('connectionrefused');
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify(snapshot()),
    });
  });
  await page.goto('/simulation/orders');
  await expect(page.getByText(sim.conn.live, { exact: true })).toBeVisible();

  alive = false;
  await expect(page.getByText(sim.conn.stale, { exact: true })).toBeVisible();
  await expect(page.getByText(sim.conn.live, { exact: true })).toHaveCount(0);
  // 숫자는 남아 있다 — 지운 화면은 "0 건"과 구별되지 않는다.
  await expect(page.getByRole('table').first()).toContainText('북측 창고');
  await expect(page.getByText(/예약 3건/)).toBeVisible();
});

test('오더 시뮬 — 한 번도 못 읽으면 빈 상태로 이유를 말한다', async ({ page }) => {
  await stubOrderSim(page, { fail: true });
  await page.goto('/simulation/orders');

  const empty = JSON.parse(
    readFileSync(
      fileURLToPath(new URL('../src/locales/ko/simulation.json', import.meta.url)),
      'utf8',
    ),
  ) as { empty: { noSimulator: { title: string } } };
  await expect(page.getByText(empty.empty.noSimulator.title)).toBeVisible();
});

test.describe('시뮬레이션 섹션 — RBAC', () => {
  // admin storageState 를 상속하면 권한 경로가 실행되지 않는다.
  test.use({ storageState: { cookies: [], origins: [] } });

  const pendingUsers: string[] = [];

  test.afterAll(async ({ request }) => {
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };
    while (pendingUsers.length > 0) {
      const id = pendingUsers.pop()!;
      const res = await request.delete(forceDeletePath('users', id), auth);
      expect(res.ok(), `teardown user (${res.status()})`).toBeTruthy();
    }
  });

  test('Operator 에게는 섹션 자체가 없다 — 비활성 자리표시자도 남기지 않는다', async ({
    page,
    request,
  }) => {
    const adminToken = await apiToken(request);
    const userRes = await request.post('/api/v1/users', {
      headers: { authorization: `Bearer ${adminToken}` },
      data: { username: 'e2e-sim-op', password: 'e2e-sim-op-pw-1', role: 'Operator' },
    });
    expect(userRes.ok(), `Operator seed (${userRes.status()})`).toBeTruthy();
    pendingUsers.push(((await userRes.json()) as { id: string }).id);

    await page.goto('/login');
    await page.getByLabel('이메일 또는 사번').fill('e2e-sim-op');
    await page.getByLabel('비밀번호', { exact: true }).fill('e2e-sim-op-pw-1');
    await page.getByRole('button', { name: '로그인', exact: true }).click();
    await page.waitForURL('**/fleet');

    const nav = page.locator('[data-nav="desktop"]');
    // 양성 대조 — 다른 섹션은 보인다. 이게 없으면 셀렉터가 빗나가도 통과한다.
    await expect(nav.getByText(common.nav.section.operations, { exact: true })).toBeVisible();
    await expect(nav.getByText(common.nav.section.simulation, { exact: true })).toHaveCount(0);
    await expect(page.getByRole('link', { name: common.nav.orderSim, exact: true })).toHaveCount(0);

    // URL 로 직접 들어가도 열리지 않는다 — 메뉴에서 감춘 것은 잠근 것이 아니다.
    await stubOrderSim(page);
    await page.goto('/simulation/orders');
    await expect(page.getByText(sim.schedules.title, { exact: true })).toHaveCount(0);
  });
});
