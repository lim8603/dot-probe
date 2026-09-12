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
  reasons: Record<string, string>;
  cancelKind: Record<string, string>;
  runBar: Record<string, string>;
  dialog: Record<string, string>;
};

const common = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/common.json', import.meta.url)), 'utf8'),
) as { nav: Record<string, string> & { section: Record<string, string> }; pendingContract: { value: string } };

/**
 * 주문 시뮬레이션 뷰 E2E (TASK-066 ②-a).
 *
 * order-sim 프로세스(:21071)는 이 스위트가 띄우지 않는다 — 관제가 Fleet `/ws`
 * 를 가로채는 것과 같은 방식으로 **`GET /state` 를 가로채** 실제 계약
 * (`servers/order-sim/src/lib.rs` `SimSnapshot`)과 같은 모양을 흘려보낸다.
 * 그래야 계약 → 파생 → 화면 전 구간을 브라우저에서 확인하면서 서버를 하나 더
 * 띄우지 않아도 된다.
 */

/** 서버 `SimSnapshot` 과 같은 모양. 필드를 바꾸면 여기가 먼저 깨져야 한다. */
function snapshot() {
  const now = Date.UTC(2026, 7, 1, 9, 0, 0);
  return {
    running: true,
    rate: 10,
    cancel_rate: 0,
    elapsed_ms: 905_250,
    wall_time_ms: now,
    // 미결속 파일 폴백이 기본 — 편집 표면이 **없어야 하는** 상태다(TASK-158 ③).
    config_source: 'file',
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
      // 거부 — 사유가 행에 붙어야 대조에서 이 줄로 내려올 수 있다 (ADR-034).
      {
        external_id: 'OSIM-000022',
        schedule: '남측 창고',
        origin: 'N-WH-S',
        destination: 'PLATFORM-9',
        payload_type: 'pallet',
        sim_time_ms: 840_000,
        wall_time_ms: now - 60_000,
        outcome: {
          kind: 'accepted',
          order_id: 'o22',
          state: 'rejected',
          reason: 'destination_unavailable',
        },
      },
      // 취소 — **로봇이 이미 가져갔는지**가 상위의 다음 수를 가른다.
      {
        external_id: 'OSIM-000021',
        schedule: '북측 창고',
        origin: 'N-WH-N',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        sim_time_ms: 820_000,
        wall_time_ms: now - 80_000,
        outcome: {
          kind: 'accepted',
          order_id: 'o21',
          state: 'cancelled',
          cancel_kind: 'in_flight',
        },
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
      deadline_exceeded: 2,
      rejected: 3,
      cancelled: 2,
      orphaned: 1,
      by_reason: {
        fleet_not_ready: 0,
        duplicate_order: 0,
        queue_overflow: 0,
        destination_unavailable: 2,
        no_route: 1,
        no_capable_robot: 0,
        position_unknown: 0,
      },
    },
  };
}

/** `GET /state` 를 가로챈다. `fail` 이면 시뮬레이터가 죽은 상황을 흉내낸다. */
async function stubOrderSim(
  page: Page,
  options: {
    fail?: boolean;
    running?: boolean;
    boundTo?: string;
    empty?: boolean;
    /** 아무 솔루션도 켜지 않은 상태 (ADR-070) — 출하 빌드의 기동 직후 모양. */
    unstarted?: boolean;
  } = {},
) {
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
    const base = {
      ...snapshot(),
      running: options.running ?? true,
      // 켜 준 쪽이 없으면 출처도 없다 — 기동 직후의 실제 모양이다.
      ...(options.unstarted ? { config_source: 'none', solution_id: null } : {}),
    };
    // 결속 상태(ADR-043) — SyncSimulation 이 정했을 모양 그대로.
    const bound = options.boundTo
      ? {
          ...base,
          solution_id: options.boundTo,
          snapshot_hash: 'e2e-hash-0001',
          config_source: 'sync',
        }
      : base;
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify(options.empty ? { ...bound, schedules: [], recent: [] } : bound),
    });
  });
}

test('주문 시뮬 — 예약 목록이 합계·카운트다운·휴면 줄을 함께 말한다', async ({ page }) => {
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

test('주문 시뮬 — 대조 일곱 칸이 전부 실수치이고, 거부는 사유별로 갈린다', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const reconcile = page.getByText(sim.reconcile.title, { exact: true }).locator('..').locator('..');
  await expect(reconcile).toContainText('25');
  await expect(reconcile).toContainText('24');

  // ②-b1(ADR-034)이 거부·취소를 계약에 넣었다 — `*`(계약 준비 중) 자리가 하나도
  // 남지 않아야 한다. 남아 있으면 화면이 없는 계약을 광고하는 것이다.
  await expect(reconcile.getByText(common.pendingContract.value)).toHaveCount(0);

  // 실패는 **진짜 0** 이다(`OrderFailed` 는 슬라이스 ①부터 실발행).
  const failedCell = reconcile
    .locator('div')
    .filter({ hasText: new RegExp(`^${sim.reconcile.failed}0$`) })
    .first();
  await expect(failedCell).toBeVisible();

  // 기한 초과는 실패와 **별개 칸**이다(③-a) — 미션이 실패한 게 아니라 운반물이
  // 노출 창을 넘겼다. 두 칸이 갈려야 대조가 그 차이를 짚는다.
  const deadlineCell = reconcile
    .locator('div')
    .filter({ hasText: new RegExp(`^${sim.reconcile.deadline_exceeded}2$`) })
    .first();
  await expect(deadlineCell).toBeVisible();

  // 사유별 분포 — 일어난 것만, 많은 순으로. 0 인 다섯 줄이 함께 서면 실제
  // 일어난 두 줄이 그 벽에 덮인다.
  await expect(reconcile.getByText(sim.reasons.title, { exact: true })).toBeVisible();
  await expect(reconcile.getByText(sim.reasons.destination_unavailable)).toBeVisible();
  await expect(reconcile.getByText(sim.reasons.no_route)).toBeVisible();
  await expect(reconcile.getByText(sim.reasons.position_unknown)).toHaveCount(0);

  // 도달 실패는 거부와 다르다 — 아무도 판정하지 않았다.
  await expect(reconcile.getByText(/도달 실패 1건/)).toBeVisible();

  // 고아는 상설 칸이 아니라 재시작 증상이다 — 0 이 아닐 때만 뜨는 줄로(④).
  await expect(reconcile.getByText(/고아 1건/)).toBeVisible();
});

test('주문 시뮬 — 최근 발행은 결과를 글로 말한다 (색만으로 말하지 않는다)', async ({ page }) => {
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

  // 거부는 **사유까지** 글로 — 대조표의 "거부 3" 에서 이 줄로 내려왔을 때 왜인지가
  // 보이지 않으면 대조가 가리키기만 하고 짚어 주지 못한다.
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000022' })).toContainText(
    sim.reasons.destination_unavailable,
  );
  // 취소는 **짐이 어디 있는지**를 말한다 — 이송에서 운반물의 위치가 다음 수를
  // 가른다.
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000021' })).toContainText(
    sim.cancelKind.in_flight,
  );
});

test('주문 시뮬 — 시뮬레이터가 죽어도 숫자는 남기되, 남았다는 사실을 말한다', async ({ page }) => {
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

test('주문 시뮬 — 한 번도 못 읽으면 빈 상태로 이유를 말한다', async ({ page }) => {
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

test.describe('예약 편집 표면 (TASK-158 ③)', () => {
  const pendingJobs: string[] = [];

  test.afterAll(async ({ request }) => {
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };
    while (pendingJobs.length > 0) {
      const id = pendingJobs.pop()!;
      // 잡 삭제가 예약을 CASCADE 로 데려간다 — 제품 API 그대로면 충분하다.
      const res = await request.delete(`/api/v1/simulation-jobs/${id}`, auth);
      expect(res.ok(), `teardown simulation job (${res.status()})`).toBeTruthy();
    }
  });

  test('미결속이면 편집 표면이 서지 않는다 — 버튼은 이유를 말한다', async ({ page }) => {
    // 기본 스텁 = 파일 폴백(미결속). 라이브 솔루션은 애초에 결속을 만들 수
    // 없으므로(서버가 Running(Simulation)에만 push — B33) 이 상태가 곧
    // "편집이 없어야 하는 모든 경우"의 화면 형상이다.
    await stubOrderSim(page);
    await page.goto('/simulation/orders');

    await expect(page.getByRole('table').first().getByText('북측 창고')).toBeVisible();
    await expect(page.getByTestId('reservation-add')).toBeDisabled();
    // 행 액션(편집·삭제)도 없다 — 비활성 아이콘을 남기면 눌리는 것처럼 읽힌다.
    await expect(page.getByRole('button', { name: /편집$/ })).toHaveCount(0);
    await expect(page.getByRole('button', { name: /삭제$/ })).toHaveCount(0);
  });

  test('결속되면 행 추가가 실서버 예약을 만든다 — 저장이 Solution API 로 닫힌다', async ({
    page,
    request,
  }) => {
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };

    // 아무 실솔루션이나 결속 대상이 된다 — 편집 스토어는 Solution DB 이고,
    // push 는 이 스위트 밖(실환경 검증)의 일이다.
    const solutions = (await (
      await request.get('/api/v1/solutions?page_size=1', auth)
    ).json()) as { items: { id: string }[] };
    expect(solutions.items.length, 'seed 솔루션이 있어야 한다').toBeGreaterThan(0);
    const solutionId = solutions.items[0].id;

    await stubOrderSim(page, { boundTo: solutionId, empty: true });
    await page.goto('/simulation/orders');

    // 결속 + 빈 시나리오: 행 추가가 열린다.
    const add = page.getByTestId('reservation-add');
    await expect(add).toBeEnabled();
    await add.click();

    await page.getByLabel(sim.dialog.name).fill('e2e-편집표면');
    await page.getByLabel(sim.dialog.origin).fill('N-WH-N');
    await page.getByLabel(sim.dialog.destination).fill('N-SHIP');
    await page.getByLabel(sim.dialog.payload).fill('pallet');
    await page.getByLabel(sim.dialog.period).fill('600');
    await page.getByRole('button', { name: sim.dialog.add, exact: true }).click();

    // 저장 성공 = 다이얼로그가 닫힌다 (실패는 글로 남아 다이얼로그가 붙잡는다).
    await expect(page.getByRole('dialog')).toHaveCount(0);

    // 화면 반영(/state)은 실환경 검증의 몫 — 여기서는 편집 스토어(Solution DB)에
    // 실제로 섰는지를 계약으로 확인한다: 잡이 생겼고, 활성이며, 행이 있다.
    const jobs = (await (
      await request.get(`/api/v1/simulation-jobs?filter[solution_id]=${solutionId}`, auth)
    ).json()) as { items: { id: string; active: boolean }[] };
    const active = jobs.items.find((j) => j.active);
    expect(active, '첫 행 추가가 잡을 만들고 활성화한다').toBeTruthy();
    pendingJobs.push(...jobs.items.map((j) => j.id));

    const rows = (await (
      await request.get(`/api/v1/simulation-jobs/${active!.id}/reservations`, auth)
    ).json()) as { name: string; period_secs: number }[];
    expect(rows.map((r) => r.name)).toContain('e2e-편집표면');
    expect(rows.find((r) => r.name === 'e2e-편집표면')?.period_secs).toBe(600);
  });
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
    await page.getByLabel('아이디').fill('e2e-sim-op');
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

/**
 * 실행 바 제어 (②-b2 슬라이스 2).
 *
 * **실 시뮬레이터를 건드리지 않는다** — 여기서 정지를 눌러 두면 뒤따르는 spec 이
 * 멈춘 시뮬레이터를 보게 되고, 실패한 실행은 그 상태를 그대로 남긴다. 상태는
 * 스텁이 정하고, 이 spec 이 고정하는 것은 **그 상태가 화면에서 무엇이 되는가**다.
 */
test('주문 시뮬 실행 바 — 연결과 실행은 다른 칩이고, 지금 가능한 것만 버튼으로 선다', async ({
  page,
}) => {
  await stubOrderSim(page, { running: true });
  await page.goto('/simulation/orders');

  // 연결과 실행은 **다른 사실**이다 — 둘 다 보여야 "죽은 건가 멈춘 건가"를 가른다.
  await expect(page.getByText(sim.conn.live, { exact: true })).toBeVisible();
  await expect(page.getByText(sim.runBar.running, { exact: true })).toBeVisible();
  // 실행 중이면 정지만 있고 시작은 없다 — 가능한 것이 곧 지금 상태다.
  await expect(page.getByRole('button', { name: sim.runBar.stop, exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: sim.runBar.start, exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: sim.runBar.reset, exact: true })).toBeVisible();
});

test('주문 시뮬 실행 바 — 정지된 시뮬레이터는 정지됐다고 말하고 시작을 내민다', async ({
  page,
}) => {
  await stubOrderSim(page, { running: false });
  await page.goto('/simulation/orders');

  // 정지는 **연결 끊김이 아니다** — 연결 칩은 그대로 살아 있어야 한다.
  await expect(page.getByText(sim.conn.live, { exact: true })).toBeVisible();
  await expect(page.getByText(sim.runBar.stopped, { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: sim.runBar.start, exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: sim.runBar.stop, exact: true })).toHaveCount(0);
});

/**
 * ADR-070 결정 4 — **실행 바는 켜는 자리가 아니다.**
 *
 * 기동 직후의 시뮬레이터는 「정지됨」과 같은 모양으로 보이지만 다른 상태다: 저쪽은
 * 이을 시나리오가 있고 이쪽은 없다. 버튼을 **숨기지 않고 비활성 + 사유**로 두는 것이
 * 규칙(D8)인 이유도 여기 있다 — 없는 버튼은 「이 화면엔 그 기능이 없다」로 읽히는데,
 * 사실은 「아직 켠 사람이 없다」이고 그 둘은 다음 수가 다르다.
 */
test('주문 시뮬 실행 바 — 아무도 켜지 않은 시뮬레이터는 시작이 잠기고 사유를 말한다', async ({
  page,
}) => {
  await stubOrderSim(page, { running: false, unstarted: true });
  await page.goto('/simulation/orders');

  // 연결은 살아 있다 — 프로세스는 떠 있고, 다만 아무도 켜지 않았다.
  await expect(page.getByText(sim.conn.live, { exact: true })).toBeVisible();
  await expect(page.getByText(sim.runBar.stopped, { exact: true })).toBeVisible();

  const start = page.getByRole('button', { name: sim.runBar.start, exact: true });
  await expect(start).toBeVisible();
  await expect(start).toBeDisabled();

  // 사유는 툴팁에 있다 — 잠긴 이유를 말하지 않는 비활성은 고장과 구분되지 않는다.
  await start.hover({ force: true });
  await expect(page.getByText(sim.runBar.notStartedBySolution)).toBeVisible();

  // 리셋은 그대로 쓸 수 있다 — 잠기는 것은 **켜는 동작 하나**다.
  await expect(page.getByRole('button', { name: sim.runBar.reset, exact: true })).toBeEnabled();
});
