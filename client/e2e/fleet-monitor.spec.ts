import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { type APIRequestContext, type Page } from '@playwright/test';
import { apiToken } from './helpers';
import { expect, forceDeletePath, test, type Cleanup } from './fixtures';
import { SEED } from './seed-data';
// UI 문구는 번들에서 읽는다 — 하드코딩하면 번역을 고칠 때마다 테스트가 깨지고,
// 그건 회귀가 아니다. 대신 **키와 구조**(data-chip/data-stat/role)를 고정한다.
// 다국어 자체는 로케일 정합성 단위 테스트가 지킨다(src/locales/locales.test.ts).
// Playwright 의 ESM 로더는 JSON 임포트에 속성을 요구하므로 런타임에 읽는다.
import { readFileSync } from 'node:fs';

const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/fleet.json', import.meta.url)), 'utf8'),
) as {
  title: string;
  robotCount: string;
  battery: string;
  seed: { title: string };
  popup: Record<string, string>;
  live: { none: string };
  ops: { title: string; collapse: string; expand: string };
  strip: Record<string, string>;
  severity: Record<string, string>;
  filter: Record<string, string>;
  status: Record<string, string>;
  stats: Record<string, string>;
  control: Record<string, string>;
  empty: Record<string, string>;
  event: Record<string, string>;
  map: { layers: string; disabledTag: string; legend: Record<string, string> };
  override: Record<string, string> & { kind: Record<string, string> };
  rewind: Record<string, string> & { badge: Record<string, string> };
  retention: Record<string, string> & {
    history: Record<string, string>;
    recording: Record<string, string>;
    boundary: Record<string, string>;
    unit: Record<string, string>;
  };
};

const common = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/common.json', import.meta.url)), 'utf8'),
) as { status: { robots: string } };

/**
 * 관제 뷰 실서버 E2E (TASK-060, #109).
 *
 * Fleet 서버(:8081)는 이 스위트가 띄우지 않는다 — 대신 **WS 를 가로채**
 * 실제 계약(`servers/fleet/openapi.json` → `FleetUpdate`)과 같은 모양의 프레임을
 * 흘려보낸다. 그래야 "서버 계약 → 런타임 가드 → store → 로스터·타임라인·맵"
 * 전 구간을 브라우저에서 확인하면서도 두 서버를 동시에 띄우지 않아도 된다.
 *
 * 프레임 모양이 서버와 어긋나면 런타임 가드(`parseFleetUpdate`)가 프레임을
 * 통째로 버리므로, 이 테스트는 **가드를 통과하는 프레임인지**까지 함께 지킨다.
 */

const WS_URL = 'ws://127.0.0.1:8081/ws';

const READY_ROBOT = {
  robot_id: '11111111-1111-1111-1111-111111111111',
  serial_number: 'E2E-AMR-001',
  x: 10,
  y: 20,
  theta: 0,
  velocity: 0.5,
  mode: 'Navigating',
  health: 'Nominal',
  battery: 0.82,
  localized: true,
  current_task: null,
  status: 'Ready',
  route: [] as string[],
};

const FAULT_ROBOT = {
  robot_id: '22222222-2222-2222-2222-222222222222',
  serial_number: 'E2E-AMR-002',
  x: -5,
  y: 4,
  theta: 1.57,
  velocity: 0,
  mode: 'Fault',
  health: 'Critical',
  battery: 0.31,
  localized: true,
  current_task: null,
  status: 'Fault',
  route: [] as string[],
};

function frame(overrides: Record<string, unknown> = {}) {
  return JSON.stringify({
    sim_time_ms: 4200,
    robots: [READY_ROBOT, FAULT_ROBOT],
    events: [
      {
        sim_time_ms: 4100,
        kind: 'MissionStarted',
        category: 'Mission',
        robot_id: null,
        mission_id: 'm-1',
        order_id: null,
        severity: null,
        detail: null,
      },
      {
        sim_time_ms: 4150,
        kind: 'AlarmRaised',
        category: 'Alarm',
        robot_id: FAULT_ROBOT.robot_id,
        mission_id: null,
        order_id: null,
        severity: 'Critical',
        detail: 'E-STOP: operator button',
      },
    ],
    missions: [{ mission_id: 'm-1', state: 'Running', total_tasks: 4, completed_tasks: 1 }],
    // B11 — 서버 계약과 같은 모양을 유지한다(영역 점유·충전기 상태 레인).
    zones: [],
    chargers: [],
    // B20 — 상시 활성 알람 집합(계약상 필수). 기본은 비어 있고, 「활성」 필터
    // 테스트가 override 로 채운다.
    alarms: [],
    ...overrides,
  });
}

/**
 * 상시 활성 알람 2건 (B20 · ADR-054) — `FleetUpdate.alarms` 와 같은 모양.
 * 등급이 갈려 정렬(높은 순)을, recovery 가 갈려 강조(Manual 알약)를 확인한다.
 */
const ACTIVE_ALARMS = [
  {
    code: 'motor_overheat',
    grade: 'Warning',
    message: 'Motor temperature high on drive unit',
    raised_at_ms: 4100,
    recovery: 'Auto',
    source: READY_ROBOT.robot_id,
  },
  {
    code: 'estop_activated',
    grade: 'Emergency',
    message: 'Emergency stop latched — operator button',
    raised_at_ms: 4000,
    recovery: 'Manual',
    source: FAULT_ROBOT.robot_id,
  },
];

/** WS 를 가로채 첫 연결에 프레임 하나를 흘린다. */
async function mockFleetSocket(page: Page, payload: string | null) {
  await page.routeWebSocket(WS_URL, (ws) => {
    if (payload !== null) ws.send(payload);
  });
}

test('관제 뷰 — WS 프레임이 로스터·타임라인·통계로 갈라져 표시된다', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  await expect(page.getByRole('heading', { name: ko.title })).toBeVisible();
  // 프레임이 가드를 통과했다면 로봇 수가 반영된다(버려졌으면 0대). #121 에서
  // 헤더의 로봇 수를 중복이라 걷어냈으므로 이제 상태바가 유일한 표시처다.
  await expect(
    page.getByText(
      common.status.robots.replace('{{online}}', '2').replace('{{charging}}', '0'),
    ),
  ).toBeVisible();

  // 기본 필터(전체) = 통합 타임라인. 문구는 클라 i18n 이 kind 로 만든다.
  // 패널로 좁히는 이유: 같은 알람을 헤더 스트립도 말한다(#122). 둘 다 옳은
  // 표시라, 전역 선택자로는 어느 쪽을 보고 통과했는지 알 수 없다.
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await expect(opsPanel.getByText(ko.event.MissionStarted)).toBeVisible();
  await expect(opsPanel.getByText(ko.event.AlarmRaised)).toBeVisible();
  await expect(opsPanel.getByText('E-STOP: operator button')).toBeVisible();

  // 알람 미읽음 배지 1건 (알람 레인만 센다 — 임무 이벤트는 배지에 안 잡힌다).
  // 앱바의 알림 벨도 배지를 쓰므로 패널 안으로 좁힌 선택자를 그대로 쓴다.
  await expect(opsPanel.locator('.MuiBadge-badge')).toHaveText('1');

  // 로봇 칩 → 로스터로 전환("로봇은 이벤트가 아니라 상태").
  await page.locator('[data-chip="robot"]').click();
  const roster = page.getByRole('listbox', { name: ko.filter.robot });
  await expect(roster.getByRole('option')).toHaveCount(2);
  await expect(roster.getByText('E2E-AMR-001')).toBeVisible();
  await expect(roster.getByText(ko.status.Fault)).toBeVisible();

  // 통계 행이 필터에 따라 재구성된다 — 로봇 필터에서만 나오는 항목으로 확인
  // (준비/오류는 로스터 칩과 문구가 겹쳐 판정이 흐려진다).
  await expect(page.getByText(ko.stats.charging, { exact: true })).toBeVisible();
});

test('관제 뷰 — 심각/경고/정보는 서버 오늘 집계에서 온다 (ADR-056 S2)', async ({ page }) => {
  // 서버 `/timeline/summary` 가 오늘 심각 7 을 준다. 라이브 프레임엔 심각 알람이
  // 1건뿐이라(타임라인 파생=1), 칩이 7 을 보이면 원천이 서버임이 드러난다.
  await page.route('**/timeline/summary**', (route) => {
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
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify({
        window_from_ms: 0,
        window_to_ms: 86_400_000,
        counts: [
          { category: 'Alarm', grade: 'Critical', count: 7 },
          { category: 'Alarm', grade: 'Warning', count: 2 },
        ],
      }),
    });
  });
  await mockFleetSocket(page, frame()); // one Critical alarm event live
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await page.locator('[data-chip="alarm"]').click();
  // Server today-count wins over the single live timeline alarm.
  await expect(opsPanel.locator('[data-stat="critical"]')).toContainText('7');
  await expect(opsPanel.locator('[data-stat="warning"]')).toContainText('2');
});

test('관제 뷰 — 「더 보기」가 오늘 이전 기록을 서버에서 당겨 얹는다 (ADR-056 S2b)', async ({ page }) => {
  const row = (detail: string, sim: number) => ({
    id: sim,
    wall_ms: sim,
    sim_ms: sim,
    kind: 'AlarmRaised',
    category: 'Alarm',
    grade: 'Warning',
    robot_id: null,
    detail,
  });
  await page.route('**/timeline/list**', (route) => {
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
    const cursor = new URL(route.request().url()).searchParams.get('cursor');
    // 첫 페이지(접속 시 자동) → 커서를 남긴다. 둘째 페이지(더 보기) → 소진.
    const body = cursor
      ? { window_from_ms: 0, window_to_ms: 1, rows: [row('OLDER page two', 1000)], next_cursor: null }
      : { window_from_ms: 0, window_to_ms: 1, rows: [row('OLDER page one', 3000)], next_cursor: 55 };
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify(body),
    });
  });
  await mockFleetSocket(page, frame({ events: [] })); // no live events — feed is server-only
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  // 접속 시 첫 페이지가 자동으로 얹힌다.
  await expect(opsPanel.getByText('OLDER page one')).toBeVisible();
  // 「더 보기」로 이전 기록을 잇는다 → 둘째 페이지가 붙고 버튼은 사라진다(소진).
  const more = opsPanel.locator('[data-ops-load-more]');
  await expect(more).toBeVisible();
  await more.click();
  await expect(opsPanel.getByText('OLDER page two')).toBeVisible();
  await expect(more).toHaveCount(0);
});

test('관제 뷰 — 알람 탭 「활성」이 상시 활성 집합을 보여 준다 (B20·ADR-054)', async ({ page }) => {
  await mockFleetSocket(page, frame({ alarms: ACTIVE_ALARMS }));
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  // 알람 탭으로 → 통계/필터가 활성·심각·경고·정보 넷으로 재구성된다.
  await page.locator('[data-chip="alarm"]').click();
  const activeStat = opsPanel.locator('[data-stat="active"]');
  await expect(activeStat).toContainText(ko.stats.active);
  await expect(activeStat).toContainText('2'); // 상시 활성 2건

  // 「활성」을 고르면 타임라인 이벤트가 아니라 상시 활성 목록이 뜬다.
  await activeStat.click();
  const list = opsPanel.getByRole('list', { name: ko.stats.active });
  const rows = list.getByRole('listitem');
  await expect(rows).toHaveCount(2);

  // 정렬 = 등급 높은 순 → 첫 줄이 비상(Emergency), 둘째가 경고(Warning).
  await expect(rows.nth(0)).toContainText(ko.alarm.grade.Emergency);
  await expect(rows.nth(0)).toContainText('E2E-AMR-002');
  await expect(rows.nth(0)).toContainText('Emergency stop latched — operator button');
  await expect(rows.nth(1)).toContainText(ko.alarm.grade.Warning);

  // recovery 는 행동을 부르는 칸이라 갈라 그린다 — Manual 알약 vs Auto 회색 글자.
  await expect(rows.nth(0)).toContainText(ko.alarm.recovery.Manual);
  await expect(rows.nth(1)).toContainText(ko.alarm.recovery.Auto);

  // 행 클릭 = 그 로봇 선택(맵·로스터가 함께 따라간다).
  await rows.nth(0).click();
  await page.locator('[data-chip="robot"]').click();
  const selected = page.getByRole('option', { selected: true });
  await expect(selected).toContainText('E2E-AMR-002');
});

test('관제 뷰 — 접속 시 녹화 히스토리로 타임라인을 시드한다 (#169 이월)', async ({ page }) => {
  // 라이브 프레임엔 알람 이벤트가 없다 — 접속 전 알람은 오직 시드에서 온다.
  await mockFleetSocket(page, frame({ events: [] }));

  // 녹화 창: 접속(sim 4200) 전에 발생한 Critical 알람 1건을 실은 프레임.
  const seededAlarm = {
    sim_time_ms: 3000,
    kind: 'AlarmRaised',
    category: 'Alarm',
    robot_id: FAULT_ROBOT.robot_id,
    mission_id: null,
    order_id: null,
    severity: 'Critical',
    detail: 'SEED: pre-connect estop',
  };
  const entries = [
    {
      sim_time_ms: 3000,
      kind: 'Frame',
      payload: frame({ sim_time_ms: 3000, events: [seededAlarm] }),
    },
  ];
  await page.route('**/rewind**', (route) => {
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
    const path = new URL(route.request().url()).pathname;
    if (path.endsWith('/rewind/manifest')) {
      return route.fulfill({
        status: 200,
        headers: { 'access-control-allow-origin': '*' },
        contentType: 'application/json',
        body: JSON.stringify({
          segments: [
            {
              file: 'rewind-0000000000000.mcap',
              wall_start_ms: 0,
              sim_from_ms: 3000,
              sim_to_ms: 4200,
              entries: 1,
              seekable: true,
              run: 0,
            },
          ],
          has_live_tail: true,
          default_span_secs: 30,
          max_span_secs: 120,
        }),
      });
    }
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify({ entries, truncated: false }),
    });
  });

  await page.goto('/fleet');

  // 전체 타임라인에 접속 전 알람이 실린다 — 합성이 아니라 녹화된 실 이벤트.
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await expect(opsPanel.getByText('SEED: pre-connect estop')).toBeVisible();

  // 알람 탭 심각 카운트가 접속 전 알람을 반영한다(카운트는 타임라인에서 파생).
  await page.locator('[data-chip="alarm"]').click();
  await expect(opsPanel.locator('[data-stat="critical"]')).toContainText('1');
});

test('관제 뷰 — 활성 알람이 없으면 「이상 없음」을 말한다 (B20)', async ({ page }) => {
  await mockFleetSocket(page, frame()); // alarms: [] 기본
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await page.locator('[data-chip="alarm"]').click();
  await expect(opsPanel.locator('[data-stat="active"]')).toContainText('0');
  await opsPanel.locator('[data-stat="active"]').click();
  // 빈 목록이 「데이터 없음」이 아니라 「이상 없음」으로 읽혀야 한다.
  await expect(opsPanel.getByText(ko.alarm.empty.title)).toBeVisible();
});

test('관제 뷰 — serial 딥링크가 런타임 로봇으로 해석된다 (B3)', async ({ page }) => {
  await mockFleetSocket(page, frame());
  // 기준정보 인스턴스 패널은 serial 로 부르고, 런타임 프레임의 키는 UUID 다.
  await page.goto(`/fleet?robot=${READY_ROBOT.serial_number}`);

  await page.locator('[data-chip="robot"]').click();
  const selected = page.getByRole('option', { selected: true });
  await expect(selected).toHaveCount(1);
  await expect(selected).toContainText(READY_ROBOT.serial_number);
});

/**
 * 라이브(승격 + 실행) 솔루션을 API 로 만든다. 관제 맵은 라이브가 있어야
 * 캔버스 경로를 타므로, 빈 상태만 검사하면 캔버스 렌더는 한 번도 실행되지
 * 않는다 — #109 에서 실제로 그 경로가 비어 있어 레이아웃 결함이 새어 나갔다.
 */
async function seedLiveSolution(request: APIRequestContext, cleanup: Cleanup) {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };

  // 이 시드의 종착지는 **승격 + 실행 중인 라이브**다 — 공개 API 로는 지울 수
  // 없어 실행마다 솔루션 1건 + 배경 1건(+배경 버전·타일)이 개발 DB 에 쌓여
  // 왔다. 이름을 만드는 즉시 등재해, 중간 단계에서 실패해도 치워지게 한다.
  const mapName = 'e2e-live-bg';
  const name = 'e2e-live';
  cleanup.track('solutions', name);
  cleanup.track('maps', mapName);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();

  const map = (await (
    await request.post('/api/v1/maps', { ...auth, data: { name: mapName } })
  ).json()) as { id: string };

  const dxf = await readFile(fileURLToPath(new URL('fixtures/site-plan.dxf', import.meta.url)));
  const staged = (await (
    await request.post('/api/v1/map-imports', {
      ...auth,
      multipart: { file: { name: 'site-plan.dxf', mimeType: 'application/dxf', buffer: dxf } },
    })
  ).json()) as { import_id: string; layers: Array<{ name: string }>; detected_unit_scale?: number };

  const job = (await (
    await request.post(`/api/v1/maps/${map.id}/versions`, {
      ...auth,
      data: {
        import_id: staged.import_id,
        source_filename: 'site-plan.dxf',
        layer_mapping: staged.layers.map((l) => ({ layer: l.name, semantic: 'drawing' })),
        crs: {
          unit_scale: staged.detected_unit_scale ?? 0.001,
          origin_x: 0,
          origin_y: 0,
          y_axis_down: false,
        },
      },
    })
  ).json()) as { id: string };

  // 발행은 202 + 작업 폴링이다 (ADR-028 §7).
  for (let i = 0; i < 60; i += 1) {
    const state = (await (
      await request.get(`/api/v1/maps/${map.id}/version-jobs/${job.id}`, auth)
    ).json()) as { status: string; map_version_id?: string };
    if (state.status === 'failed') throw new Error('배경 발행 실패');
    if (state.map_version_id) break;
    await new Promise((resolve) => setTimeout(resolve, 500));
  }

  // 월드팩은 승격이 만든다(ADR-067) — 생성은 방금 발행된 버전을 핀할 뿐이다.
  const solution = (await (
    await request.post('/api/v1/solutions', {
      ...auth,
      data: {
        name,
        map_id: map.id,
        environment_profile: 'LIVE',
      },
    })
  ).json()) as { id: string };

  // Layout Integrity 는 경로 그래프의 강한 연결성을 본다(#108) — 양방향 사각 순환.
  await request.put(`/api/v1/solutions/${solution.id}/overlay`, {
    ...auth,
    data: {
      data: {
        zones: [
          { id: 'z1', name: '작업', taxonomy: 'work', polygon: [[1, 1], [5, 1], [5, 3], [1, 3]] },
        ],
        nodes: [
          { id: 'n1', label: 'P1', position: { x: 1.5, y: 1.5, theta: 0 }, constraints: [] },
          { id: 'n2', label: 'P2', position: { x: 8.5, y: 1.5, theta: 0 }, constraints: [] },
        ],
        links: [
          { id: 'l1', from: 'n1', to: 'n2' },
          { id: 'l1~r', from: 'n2', to: 'n1' },
        ],
        ports: [],
        equipments: [],
      },
    },
  });

  // 승격 게이트는 로봇 0대를 막는다(TASK-165 S1) — 시드 데모 로봇 한 대를 배정한다.
  const units = (await (
    await request.get(
      `/api/v1/robot-instances?filter[serial_number]=${encodeURIComponent(SEED.robotSerial)}`,
      auth,
    )
  ).json()) as { items: Array<{ id: string; model_id: string }> };
  expect(units.items.length, 'seed demo robot').toBe(1);
  await request.put(`/api/v1/solutions/${solution.id}/robot-assignments`, {
    ...auth,
    data: { robot_assignments: [{ model_id: units.items[0].model_id, instances: [units.items[0].id] }] },
  });

  const promoted = (await (
    await request.post(`/api/v1/solutions/${solution.id}/promote`, {
      ...auth,
      data: { force_approved: false },
    })
  ).json()) as { promoted: boolean; gate?: { checks?: Array<{ key: string; status: string; detail?: string | null }> } };
  // 막히면 어느 항목인지 말한다 — 조용히 초안으로 남아 셀렉터가 비는 것이 종전 증상이었다.
  const failed = (promoted.gate?.checks ?? [])
    .filter((c) => c.status === 'failed')
    .map((c) => `${c.key}: ${c.detail ?? ''}`)
    .join(' / ');
  expect(promoted.promoted, `승격 게이트 실패: ${failed}`).toBe(true);
  await request.post(`/api/v1/solutions/${solution.id}/start`, auth);

  return { name, solutionId: solution.id, mapId: map.id, auth };
}

// ── 운영 오버라이드 (ADR-068 · TASK-179 S2) ──────────────────────────────
//
// 「사용」은 **라이브에서 유일하게 실시간으로 바뀌는 속성**이다. 아래 넷이 지키는 것:
// ① 꺼진 것을 화면이 말한다(글자 — 도형은 캔버스 안이라 DOM 에 없다)
// ② 매니저 이상만 끄고 켠다 · 오퍼레이터는 보이되 비활성 + 사유(규칙 18)
// ③ 지우면 설계값으로 돌아간다(별도 동사 없음)
// ④ 「지금 꺼진 것」 배지는 평소 조용하고, 꺼진 것이 있으면 수를 센다

/** 라이브를 셀렉터에서 골라 맵이 그 솔루션을 보게 한다. */
async function pickLive(page: Page, name: string) {
  const selector = page.getByRole('combobox');
  await expect(selector).not.toHaveValue('');
  await selector.click();
  await page.getByRole('option', { name }).click();
  await expect(selector).toHaveValue(name);
}

test('관제 — 「지금 꺼진 것」 배지는 평소 조용하고, 끄면 수를 센다', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await pickLive(page, live.name);

  // 아무것도 꺼져 있지 않으면 배지가 「설계값 그대로」로 조용히 선다 — 지우지 않는
  // 이유는 그 상태 자체가 알아야 하는 사실이기 때문이다.
  const badge = page.locator('[data-off-badge]');
  await expect(badge).toHaveAttribute('data-off-badge', '0');
  await expect(badge).toContainText(ko.override.offListEmpty);

  // 서버에 하나 걸면 화면이 그것을 센다.
  await request.put(`/api/v1/solutions/${live.solutionId}/overrides/link/l1`, {
    ...live.auth,
    data: { enabled: false, reason: '레일 교체' },
  });
  await page.reload();
  await pickLive(page, live.name);
  await expect(badge).toHaveAttribute('data-off-badge', '1');

  // 목록이 종류 · 이름 · 사유 · 누가 · 언제를 말한다 — 「임시임」은 이 자리가 말한다.
  await badge.click();
  const row = page.getByRole('listitem').filter({ hasText: '레일 교체' });
  await expect(row).toBeVisible();
  await expect(row).toContainText(ko.override.kind.link);
});

test('관제 — 객체를 고르면 「사용」 카드가 서고, 지우면 설계값으로 돌아간다', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  // 먼저 서버에 걸어 둔다 — 캔버스 픽셀을 맞혀 고르는 대신 목록에서 고른다(그
  // 경로가 「맵 위의 그 객체와 짝지어 읽는다」는 규칙이 실제로 서는지도 함께 본다).
  await request.put(`/api/v1/solutions/${live.solutionId}/overrides/zone/z1`, {
    ...live.auth,
    data: { enabled: false, reason: '바닥 공사' },
  });
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-off-badge]').click();
  await page.getByRole('listitem').filter({ hasText: '바닥 공사' }).getByText('작업').click();

  // 팝업이 그 영역의 것이고, 머리가 꺼짐을 말한다(색만으로 말하지 않기).
  const popup = page.locator('[data-object-popup="zone"]');
  await expect(popup).toBeVisible();
  await expect(popup.locator('[data-object-off]')).toHaveText(ko.map.disabledTag);
  await expect(popup).toContainText(ko.override.off);
  // 누가 · 언제가 선다.
  await expect(popup.locator('[data-override-who]')).toBeVisible();

  // 「설계값으로 되돌리기」 = 오버라이드 삭제. 되돌리기 동사가 따로 없는 이유다.
  await popup.locator('[data-override-revert]').click();
  await expect(popup.locator('[data-object-off]')).toHaveCount(0);
  await expect(page.locator('[data-off-badge]')).toHaveAttribute('data-off-badge', '0');
});

/**
 * 오퍼레이터 좌석 — 무엇이 꺼져 있는지는 **읽고**, 끄고 켜는 것은 못 한다
 * (규칙 18 · ADR-068 결정 5ⓑ · 서버 `require_override_write` 와 같은 경계).
 *
 * 사용자 삭제는 논리삭제라(BR-SOL-05) 공개 경로로는 행이 사라지지 않는다 — 편집기
 * RBAC 스위트와 같은 관용구로 id 를 들고 강제 삭제한다.
 */
test.describe('관제 — 오버라이드 RBAC', () => {
  // admin storageState 를 상속하면 `/login` 이 이미 로그인된 세션으로 리다이렉트돼
  // 폼이 서지 않는다(편집기 RBAC 스위트와 같은 이유·같은 처방). `request` 픽스처는
  // 이것과 무관하게 자기 토큰을 받으므로 시드는 그대로 관리자로 돈다.
  test.use({ storageState: { cookies: [], origins: [] } });

  const pendingUsers: string[] = [];

  test.afterEach(async ({ request }) => {
    if (pendingUsers.length === 0) return;
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };
    while (pendingUsers.length > 0) {
      const id = pendingUsers.pop()!;
      const res = await request.delete(forceDeletePath('users', id), auth);
      expect(res.ok(), `teardown user (${res.status()})`).toBeTruthy();
    }
  });

  test('오퍼레이터는 꺼진 것을 읽되 끄고 켜지 못한다', async ({ page, request, cleanup }) => {
    const live = await seedLiveSolution(request, cleanup);
    await request.put(`/api/v1/solutions/${live.solutionId}/overrides/zone/z1`, {
      ...live.auth,
      data: { enabled: false, reason: '바닥 공사' },
    });

    // 예약 사용자명과 충돌하지 않는 스위트별 prefix 관용구.
    const seat = { username: 'e2e-fleet-op', password: 'e2e-fleet-op-pw-1' };
    const userRes = await request.post('/api/v1/users', {
      ...live.auth,
      data: { username: seat.username, password: seat.password, role: 'Operator' },
    });
    expect(userRes.ok(), `operator seed (${userRes.status()})`).toBeTruthy();
    pendingUsers.push(((await userRes.json()) as { id: string }).id);

    await page.goto('/login');
    await page.getByLabel('아이디').fill(seat.username);
    await page.getByLabel('비밀번호', { exact: true }).fill(seat.password);
    await page.getByRole('button', { name: '로그인', exact: true }).click();
    // 로그인이 **끝날 때까지** 기다린다 — 바로 `goto` 하면 리다이렉트 전에 이동해
    // 로그인 폼에 그대로 남는다(편집기 RBAC 스위트와 같은 처방).
    await page.waitForURL('**/fleet');

    await mockFleetSocket(page, frame());
    await page.goto('/fleet');
    await pickLive(page, live.name);

    // 읽기는 가르지 않는다 — 무엇이 꺼져 있는지는 오퍼레이터도 알아야 한다.
    const badge = page.locator('[data-off-badge]');
    await expect(badge).toHaveAttribute('data-off-badge', '1');
    await badge.click();
    const row = page.getByRole('listitem').filter({ hasText: '바닥 공사' });
    await expect(row).toBeVisible();
    // 행의 「되돌리기」는 없다 — 막는 것은 행위다.
    await expect(row.getByRole('button', { name: ko.override.revert })).toHaveCount(0);

    await row.getByText('작업').click();
    const popup = page.locator('[data-object-popup="zone"]');
    await expect(popup).toBeVisible();
    // **보이되 비활성 + 사유를 글자로** — 툴팁만으로는 짚어 봐야 읽힌다.
    await expect(popup.getByRole('switch')).toBeDisabled();
    await expect(popup.locator('[data-override-blocked]')).toHaveText(ko.override.needManager);
    await expect(popup.locator('[data-override-revert]')).toHaveCount(0);

    // 서버도 같은 경계를 강제한다.
    const login = await request.post('/api/v1/auth/login', {
      data: { username: seat.username, password: seat.password },
    });
    const token = ((await login.json()) as { access_token: string }).access_token;
    const denied = await request.put(
      `/api/v1/solutions/${live.solutionId}/overrides/zone/z1`,
      { headers: { authorization: `Bearer ${token}` }, data: { enabled: true } },
    );
    expect(denied.status()).toBe(403);
  });
});

test('관제 — 꺼 둔 로봇은 목록에 남고 「비가용」 칩이 상태와 나란히 선다', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(
    page,
    // 프레임이 실효값을 싣고 온다 — 서버가 판정하고 화면은 그것을 읽는다.
    // `frame()` 은 JSON **문자열**이라 로봇을 손으로 세운다.
    frame({
      robots: [{ ...READY_ROBOT, status: 'Working', current_task: 't-1', enabled: false }],
    }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();

  // 상태를 **대신하지 않는다** — 작업 중에 꺼도 들고 있는 것은 계속 나르므로
  // `Working` 이면서 비가용이 동시에 참이다.
  await expect(page.locator('[data-robot-unavailable]')).toHaveText(ko.override.unavailable);
  await expect(page.getByText(ko.status.Working).first()).toBeVisible();
  // 그 사실을 글로도 말한다 — 껐으니 멈췄다고 읽지 않게 (B58).
  await expect(page.locator('[data-robot-off-note]')).toHaveText(ko.override.robotNote);
});

test('관제 뷰 — 라이브가 있으면 맵 캔버스가 자기 자리 안에만 그려진다', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  // 셀렉터가 라이브를 잡았다 = 승격축 + 실행축 둘 다 참인 솔루션만 온다.
  // 기본 선택은 목록 첫 항목이라 이 실행이 만든 것이 아닐 수 있다(공유 DB) —
  // 이 테스트가 만든 라이브를 직접 고른다.
  // Autocomplete(#133 B37) — 선택값은 textContent 가 아니라 input value 다.
  const selector = page.getByRole('combobox');
  await expect(selector).not.toHaveValue('');
  await selector.click();
  await page.getByRole('option', { name: live.name }).click();
  await expect(selector).toHaveValue(live.name);

  // 캔버스가 실제로 그려진다(빈 상태가 아니라 OL 경로).
  const canvas = page.locator('.ol-viewport').first();
  await expect(canvas).toBeVisible();

  // **캔버스가 자기 자리를 벗어나지 않는다.** `LayoutCanvas` 는
  // `position:absolute; inset:0` 이라 positioned 조상이 없으면 뷰포트 기준으로
  // 펼쳐져 헤더까지 덮는다 — 화면은 그냥 회색이 되고 아무 에러도 나지 않는다.
  // 앵커는 라이브 셀렉터다 — 제목은 #133 B37(시안 정합)로 낭독기 전용이 되어
  // boundingBox 가 없다. 같은 행이므로 기하 의미는 동일하다.
  const selectorBox = (await selector.boundingBox())!;
  const canvasBox = (await canvas.boundingBox())!;
  expect(canvasBox.y).toBeGreaterThan(selectorBox.y + selectorBox.height - 1);

  // 운영현황 패널도 캔버스에 먹히지 않는다.
  const panelBox = (await page.getByRole('region', { name: ko.ops.title }).boundingBox())!;
  expect(canvasBox.x + canvasBox.width).toBeLessThanOrEqual(panelBox.x + 1);

  // 정리: 라이브는 설계상 삭제가 거부되므로 중지 후 배경까지 지운다.
  await request.post(`/api/v1/solutions/${live.solutionId}/stop`, live.auth);
});

/**
 * B11 슬라이스 1 — 맵 표현 심화.
 *
 * 계획 경로는 노드 id 체인으로 오고(좌표 없음 — 오버레이 노드에서 푼다),
 * 화면은 선택 로봇에만 점선 경로를 얹는다. 캔버스는 DOM 이 아니라 OL 캔버스라
 * DEV 훅(`__probeLayoutTest.route`)으로 **실제로 얹힌 피처 수**를 센다 —
 * #117 캔버스 Modify 프로브와 같은 이유(그려졌다는 사실은 DOM 에 없다).
 */
test('관제 뷰 — 선택 로봇의 계획 경로·영역 점유가 캔버스에 실린다 (B11)', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  // 시드 오버레이의 노드 체인(n1→n2)을 남겨 둔 로봇 — 위치는 현장 안.
  const routed = {
    ...READY_ROBOT,
    x: 2,
    y: 1.5,
    route: ['n1', 'n2'],
  };
  await mockFleetSocket(
    page,
    frame({
      robots: [routed],
      zones: [{ zone_id: 'z1', occupants: [READY_ROBOT.robot_id], reserved: [] }],
      chargers: [{ charger_id: 'EQ-CH1', status: 'Charging', robot_id: READY_ROBOT.robot_id }],
    }),
  );
  await page.goto('/fleet');

  const selector = page.getByRole('combobox');
  await selector.click();
  await page.getByRole('option', { name: live.name }).click();
  await expect(page.locator('.ol-viewport').first()).toBeVisible();

  const routeFeatures = () =>
    page.evaluate(
      () =>
        (
          window as unknown as {
            __probeLayoutTest?: { route?: { getFeatures(): unknown[] } };
          }
        ).__probeLayoutTest?.route?.getFeatures().length ?? -1,
    );

  // 선택 전에는 경로 레이어가 비어 있다 — 계획 경로는 선택 로봇에만 (§2.2).
  await expect.poll(routeFeatures).toBe(0);

  await page.locator('[data-chip="robot"]').click();
  await page.getByText(READY_ROBOT.serial_number, { exact: true }).first().click();
  // 선택 후: 계획 경로 피처가 실제로 얹힌다 (궤적은 이동 누적이라 1프레임에선 없다).
  await expect.poll(routeFeatures).toBeGreaterThan(0);

  // 새 레이어는 기존 토글 체계에 편입된다 — 표시 옵션에 경로·궤적 + 범례.
  await page.getByRole('button', { name: '표시 옵션' }).click();
  const pathToggle = page.getByRole('menuitem').filter({ hasText: '경로·궤적' });
  await expect(pathToggle).toBeVisible();
  await expect(page.getByText('범례')).toBeVisible();
  await expect(page.getByText(ko.map.legend.zoneOccupied)).toBeVisible();

  // 토글을 끄면 경로가 내려간다.
  await pathToggle.click();
  await expect.poll(routeFeatures).toBe(0);
  await page.keyboard.press('Escape');

  await request.post(`/api/v1/solutions/${live.solutionId}/stop`, live.auth);
});

test('관제 뷰 — 칩을 바꾸면 통계 행과 주 액션이 함께 바뀐다', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  // 전용 훅으로 잡는다 — 위치로 고르면(`button` 첫째) 헤더에 버튼이 하나만
  // 늘어도 조용히 다른 것을 잰다(#122 접기 버튼 추가에서 실제로 그랬다).
  const primary = ops.locator('[data-primary-action]');

  // 전체를 보는 중에 "임무 추가"가 떠 있으면 목록과 액션이 어긋난다.
  const expected: Array<[string, string, string[]]> = [
    ['all', ko.control.addItem, [ko.stats.orders, ko.stats.missions, ko.stats.robots, ko.stats.alarms]],
    ['order', ko.control.addOrder, [ko.stats.assigned, ko.stats.unassigned]],
    ['mission', ko.control.addMission, [ko.stats.inProgress, ko.stats.waiting]],
    ['robot', ko.control.registerRobot, [ko.stats.ready, ko.stats.working, ko.stats.charging, ko.stats.fault, ko.stats.offline]],
    ['alarm', ko.control.markAllRead, [ko.stats.active, ko.stats.critical, ko.stats.warning, ko.stats.info]],
  ];
  for (const [chip, action, stats] of expected) {
    await page.locator(`[data-chip="${chip}"]`).click();
    await expect(primary).toHaveText(action);
    await expect(ops.locator('[data-stat]')).toHaveCount(stats.length);
    for (const label of stats) {
      await expect(ops.locator('[data-stat]').filter({ hasText: label })).toHaveCount(1);
    }
  }

  // 꺼진 주 액션은 **이유를 말한다**(규칙 18). 임무와 로봇은 「곧 되는 것」이
  // 아니라 길이 여기에 없는 것이다 — 임무는 주문이 만들고, 로봇 등록은
  // 기준정보가 소유한다. 툴팁은 꺼진 버튼을 감싼 span 이 든다.
  for (const [chip, why] of [
    ['mission', ko.control.addMissionWhy],
    ['robot', ko.control.registerRobotWhy],
  ] as const) {
    await page.locator(`[data-chip="${chip}"]`).click();
    await expect(primary).toBeDisabled();
    await primary.hover({ force: true });
    await expect(page.getByRole('tooltip')).toHaveText(why);
    await page.keyboard.press('Escape');
  }

  // 통계 칸은 숫자이자 필터다 — 오류를 고르면 오류 로봇만 남고, 다시 누르면
  // 전체로 돌아온다(프레임에는 Ready 1 + Fault 1).
  await page.locator('[data-chip="robot"]').click();
  const roster = page.getByRole('listbox', { name: ko.filter.robot });
  await expect(roster.getByRole('option')).toHaveCount(2);
  await ops.locator('[data-stat="Fault"]').click();
  await expect(ops.locator('[data-stat="Fault"]')).toHaveAttribute('aria-pressed', 'true');
  await expect(roster.getByRole('option')).toHaveCount(1);
  await expect(roster.getByText(FAULT_ROBOT.serial_number)).toBeVisible();
  await ops.locator('[data-stat="Fault"]').click();
  await expect(roster.getByRole('option')).toHaveCount(2);

  // 칩을 바꾸면 2차 필터도 풀린다 — 어휘가 달라지므로 남아 있으면 안 된다.
  await ops.locator('[data-stat="Ready"]').click();
  await page.locator('[data-chip="alarm"]').click();
  await page.locator('[data-chip="robot"]').click();
  await expect(roster.getByRole('option')).toHaveCount(2);
});

test('관제 뷰 — 데이터가 없으면 빈 여백 대신 안내 표면이 선다', async ({ page }) => {
  // 프레임을 아예 보내지 않는다 = 설치 직후(로봇 0, 이벤트 0, 라이브 0).
  await mockFleetSocket(page, null);
  await page.goto('/fleet');

  // 초기 위치 패널에도 로봇 목록이 있어 관제 패널 region 안으로 좁힌다.
  const ops = page.getByRole('region', { name: ko.ops.title });
  await expect(ops.getByText(ko.empty.timelineTitle)).toBeVisible();
  await page.locator('[data-chip="robot"]').click();
  await expect(ops.getByText(ko.empty.rosterTitle, { exact: true })).toBeVisible();
});

/**
 * 초기 위치 지정 제스처 (#113 A4-b).
 *
 * 좌표 입력 폼이 사라지고 지도 위 제스처로 옮겨졌다. 폼이 없어졌다는 것과
 * 액션이 **로봇을 고른 상태에서만** 나온다는 것을 함께 지킨다 — 액션이 팝업에
 * 있는 이유가 "어느 로봇인지 이미 정해진 자리"이기 때문이고, 그 전제가 깨지면
 * 다시 로봇 ID 를 어딘가에서 받아야 한다.
 *
 * 저장까지는 보지 않는다: 이 spec 은 WS 를 가로채므로 프레임의 serial 에
 * 대응하는 기준정보 로봇 개체가 없고, 그건 실서버 확인의 몫이다(#113 실측).
 */
test('관제 뷰 — 초기 위치 지정은 폼이 아니라 로봇 팝업 → 지도 제스처다', async ({ page }) => {
  // 이 테스트만 로봇을 현장 안쪽으로 옮긴다. 공용 픽스처의 (10, 20) 은 시드
  // 배경(10 × 6 m) 밖이라 팝업이 뷰포트 밖에 붙어 클릭할 수 없다 — 팝업은
  // 마커에 앵커되므로 마커가 화면 밖이면 팝업도 화면 밖이다.
  const inView = { ...READY_ROBOT, x: 2, y: 2 };
  await mockFleetSocket(page, frame({ robots: [inView] }));
  await page.goto('/fleet');

  // 구 좌표 입력 폼(로봇 ID·x·y·theta)은 남아 있으면 안 된다.
  await expect(page.getByLabel('로봇 ID')).toHaveCount(0);
  // 고르기 전에는 액션도 없다 — 대상 없는 "초기 위치 지정"은 의미가 없다.
  await expect(page.getByRole('button', { name: '초기 위치 지정' })).toHaveCount(0);

  await page.locator('[data-chip="robot"]').click();
  await page.getByText(READY_ROBOT.serial_number, { exact: true }).first().click();

  const assign = page.getByRole('button', { name: '초기 위치 지정' });
  await expect(assign).toBeVisible();
  await assign.click();

  // 모드에 들어갔다는 것을 화면이 말해야 한다. 말하지 않으면 로봇이 안 골라지는
  // 것을 사용자가 고장으로 읽는다.
  const banner = page.locator('[data-seed-banner]');
  await expect(banner).toBeVisible();
  await expect(banner).toContainText(READY_ROBOT.serial_number);
  await expect(banner).toContainText('위치를 클릭');

  await banner.getByRole('button', { name: '취소' }).click();
  await expect(banner).toHaveCount(0);
});

test('관제 뷰 — 측위 전 로봇은 원점에 서지 않고 "위치 미상"으로 시드를 받는다 (A4-a)', async ({
  page,
}) => {
  // 측위 전 AGV 는 프레임에 좌표를 담아 온다 — 담지 않을 방법이 프로토콜에
  // 없다. 그래서 원점을 보고한다. `localized: false` 를 흘리면 그 좌표가 곧
  // 위치가 되어, 운영자가 찍어 준 시드가 아무도 재지 않은 (0,0) 에 진다.
  const unlocalized = { ...READY_ROBOT, x: 0, y: 0, theta: 0, localized: false };
  await mockFleetSocket(page, frame({ robots: [unlocalized] }));
  await page.goto('/fleet');

  // 로스터에는 그대로 있다 — 위치를 모른다고 로봇이 사라지는 것은 아니다.
  await page.locator('[data-chip="robot"]').click();
  const rosterEntry = page.getByText(READY_ROBOT.serial_number, { exact: true }).first();
  await expect(rosterEntry).toBeVisible();
  await rosterEntry.click();

  // 팝업은 뜬다. **떠야 한다** — 시드가 가장 필요한 로봇이 바로 이 로봇인데,
  // 팝업이 마커에만 붙어 있으면 초기 위치 지정이 이 로봇에게만 닿지 않는다.
  const unknown = page.locator('[data-pose-unknown]');
  await expect(unknown).toBeVisible();
  await expect(unknown).toHaveText(ko.popup.poseUnknown);
  // 그리고 그 자리에서 바로 지정으로 넘어갈 수 있다.
  await expect(page.getByRole('button', { name: '초기 위치 지정' })).toBeVisible();
});

test('관제 뷰 — 측위된 로봇은 "위치 미상" 대신 구역을 읽는다 (A4-a 대조)', async ({ page }) => {
  const localized = { ...READY_ROBOT, x: 2, y: 2, localized: true };
  await mockFleetSocket(page, frame({ robots: [localized] }));
  await page.goto('/fleet');

  await page.locator('[data-chip="robot"]').click();
  await page.getByText(READY_ROBOT.serial_number, { exact: true }).first().click();

  await expect(page.getByRole('button', { name: '초기 위치 지정' })).toBeVisible();
  await expect(page.locator('[data-pose-unknown]')).toHaveCount(0);
});

test('관제 뷰 — Live Rewind: 진입·과거 신호·이벤트 마커 토글·라이브 복귀 (B11 슬라이스 2)', async ({
  page,
}) => {
  await mockFleetSocket(page, frame());
  // 되감기 창 — 프레임 3장(10s·15s·20s), 마지막 프레임에 이벤트 1건.
  // 진입 위치는 우단 −6초(=14s)라 그 이벤트는 "아직 일어나지 않은" 미래다.
  const entries = [10_000, 15_000, 20_000].map((t) => ({
    sim_time_ms: t,
    kind: 'Frame',
    payload: frame({
      sim_time_ms: t,
      events:
        t === 20_000
          ? [
              {
                sim_time_ms: t,
                kind: 'MissionCompleted',
                category: 'Mission',
                robot_id: null,
                mission_id: 'm-1',
                order_id: null,
                severity: null,
                detail: null,
              },
            ]
          : [],
    }),
  }));
  await page.route('**/rewind**', (route) => {
    // Authorization 헤더가 preflight 를 유발한다 — 실서버의 OPTIONS 응답과
    // 같은 모양으로 응답해야 GET 이 브라우저를 통과한다.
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
    // 재생기 계약 (ADR-042 ③): 진입 = manifest(녹화의 모양), 프레임 = window.
    const path = new URL(route.request().url()).pathname;
    if (path.endsWith('/rewind/manifest')) {
      return route.fulfill({
        status: 200,
        headers: { 'access-control-allow-origin': '*' },
        contentType: 'application/json',
        body: JSON.stringify({
          segments: [
            {
              file: 'rewind-0000000000000.mcap',
              wall_start_ms: 0,
              sim_from_ms: 10_000,
              sim_to_ms: 20_000,
              entries: entries.length,
              seekable: true,
              run: 0,
            },
          ],
          has_live_tail: false,
          default_span_secs: 30,
          max_span_secs: 120,
        }),
      });
    }
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify({ entries, truncated: false }),
    });
  });
  await page.goto('/fleet');

  // 바는 라이브에서도 상시 보인다(시안) — 라이브 배지 상태.
  const bar = page.locator('[data-rewind-bar]');
  await expect(bar).toBeVisible();
  await expect(bar.getByText(ko.rewind.badge.live)).toBeVisible();

  // 일시정지 → 되감기 진입. 과거 신호 3종이 함께 선다: 맵 상단 필,
  // 운영현황 헤더 인디케이터, hidden-ahead 배너(미래 이벤트 1건).
  await page.getByRole('button', { name: ko.rewind.enterPause }).click();
  await expect(page.locator('[data-rewind-pill]')).toBeVisible();
  await expect(page.locator('[data-ops-rewind]')).toBeVisible();
  await expect(page.locator('[data-hidden-ahead]')).toContainText('1');

  // 이벤트 마커는 표시 옵션에서 끌 수 있다 (#119 Master 지시 — 로봇 100대면
  // 타임라인이 마커로 꽉 찬다).
  await expect(page.locator('[data-rewind-tick]')).toHaveCount(1);
  await page.getByRole('button', { name: ko.map.layers }).click();
  await page.getByRole('menuitem', { name: ko.rewind.eventMarks }).click();
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-rewind-tick]')).toHaveCount(0);

  // 라이브 복귀 — 과거 신호가 전부 내려가고 배지가 라이브로 돌아온다.
  await page.getByRole('button', { name: ko.rewind.returnLive }).click();
  await expect(page.locator('[data-rewind-pill]')).toHaveCount(0);
  await expect(bar.getByText(ko.rewind.badge.live)).toBeVisible();
});

/** 작업 중인데 서 있는 로봇 — 스톨 후보 KPI 의 재료. */
const WORKING_ROBOT = {
  ...READY_ROBOT,
  robot_id: '33333333-3333-3333-3333-333333333333',
  serial_number: 'E2E-AMR-003',
  status: 'Working',
  velocity: 0,
  battery: 0.55,
};

/** 알람이 없는 프레임 — 스트립이 KPI 를 띄우는 조건. */
function calmFrame() {
  return frame({
    robots: [READY_ROBOT, FAULT_ROBOT, WORKING_ROBOT],
    events: [
      {
        sim_time_ms: 4100,
        kind: 'MissionStarted',
        category: 'Mission',
        robot_id: null,
        mission_id: 'm-1',
        order_id: null,
        severity: null,
        detail: null,
      },
    ],
  });
}

test('관제 헤더 — 스트립이 다른 표면이 말하지 않는 지표만 낸다 (B19)', async ({ page }) => {
  // 처리량(오늘 완료)은 서버 집계 시간축 KPI — `/timeline/throughput` 이 원천이다.
  await page.route('**/timeline/throughput**', (route) => {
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
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify({
        window_from_ms: 0,
        window_to_ms: 86_400_000,
        completed_orders: 12,
        completed_missions: 15,
        completed_tasks: 40,
      }),
    });
  });
  await mockFleetSocket(page, calmFrame());
  await page.goto('/fleet');

  const strip = page.locator('[data-kpi-strip]');
  await expect(strip).toHaveAttribute('data-strip-mode', 'kpi');

  // 가동률은 **비율**이다 — 운영현황 패널은 절대수만 준다. 분모는 서버가 아는
  // 로봇 3대이고 Working 은 1대.
  await expect(strip.locator('[data-kpi="utilization"]')).toContainText('33');
  // 최저 배터리 = 플릿 최저값 + 그 로봇. 로봇 팝업은 개별로만 보여 준다.
  const battery = strip.locator('[data-kpi="battery"]');
  await expect(battery).toContainText('31');
  await expect(battery).toContainText(FAULT_ROBOT.serial_number);
  // 스톨 후보 — 작업 중인데 속도 0 (velocity 의 첫 소비처).
  await expect(strip.locator('[data-kpi="stalled"]')).toContainText(ko.strip.stalledSub);
  // 임무 진척은 **태스크 단위**다 — 패널은 임무 개수만 센다.
  await expect(strip.locator('[data-kpi="mission"]')).toContainText('25');
  // 처리량(오늘 완료) = 서버 집계 시간축 KPI — 순간값과 다른 축이다.
  const throughput = strip.locator('[data-kpi="throughput"]');
  await expect(throughput).toContainText('12');
  await expect(throughput).toContainText(ko.strip.throughput);
});

test('관제 헤더 — 알람이 나면 스트립을 차지하고 계약 부재를 말한다 (B19·B20)', async ({
  page,
}) => {
  // 기본 프레임의 알람은 `AlarmRaised` — 타입은 있지만 **런타임 발행자가 없다**(B20).
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  const strip = page.locator('[data-kpi-strip]');
  await expect(strip).toHaveAttribute('data-strip-mode', 'alarm');
  await expect(strip).toContainText(ko.strip.recentAlarm);
  await expect(strip).toContainText(ko.severity.critical);
  await expect(strip).toContainText(FAULT_ROBOT.serial_number);
  // 발행자가 있는 종류는 `TaskFailed` 뿐이라, 나머지는 계약 부재를 함께 적는다.
  await expect(strip).toContainText(ko.strip.pendingEmitter);

  // 알람이 자리를 차지하는 동안 KPI 는 물러난다 — 한 자리를 둘이 나눠 쓴다.
  await expect(strip.locator('[data-kpi="utilization"]')).toHaveCount(0);
});

test('관제 — 운영 현황 패널을 접으면 맵이 자리를 가져가고 신호는 레일에 남는다', async ({
  page,
}) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  const panel = page.getByRole('region', { name: ko.ops.title });
  await expect(panel.locator('[data-chip="all"]')).toBeVisible();

  const openWidth = (await panel.boundingBox())!.width;
  await panel.getByRole('button', { name: ko.ops.collapse }).click();

  // 접히면 피드·칩은 사라지고 세로 레일만 남는다.
  await expect(panel.locator('[data-chip="all"]')).toHaveCount(0);
  await expect(panel.getByText(ko.ops.title)).toBeVisible();
  // 접어 두었다는 이유로 놓치는 신호가 없어야 한다 — 미읽음 배지는 레일에 남는다.
  await expect(panel.locator('[data-ops-unread]')).toHaveText('1');

  // 내준 자리는 맵이 가져간다(형제가 flex:1) — 패널이 실제로 줄어야 성립한다.
  await expect(async () => {
    expect((await panel.boundingBox())!.width).toBeLessThan(openWidth / 2);
  }).toPass();

  await panel.getByRole('button', { name: ko.ops.expand }).click();
  await expect(panel.locator('[data-chip="all"]')).toBeVisible();
});

test('관제 — 더 보기 메뉴에는 실행 경로가 있는 항목만 선다 (#122)', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  const panel = page.getByRole('region', { name: ko.ops.title });
  await panel.getByRole('button', { name: ko.control.more }).click();

  const menu = page.getByRole('menu', { name: ko.control.more });
  await expect(menu.locator('[data-menu-item="exportVisible"]')).toBeVisible();
  await expect(menu.locator('[data-menu-item="clearFeed"]')).toBeVisible();

  // 관제에서 fleet 으로 가는 길은 읽기 둘뿐이라(#122 실사), 명령이 필요한 항목은
  // 애초에 담지 않는다 — 눌러도 아무 일 없는 메뉴를 만들지 않기 위해서다.
  await expect(menu.getByRole('menuitem')).toHaveCount(3);

  // 피드 비우기는 실제로 동작한다(클라 타임라인).
  await menu.locator('[data-menu-item="clearFeed"]').click();
  await expect(page.getByText(ko.event.MissionStarted)).toHaveCount(0);
});

/** 주문 1건 — 서버 `OrderLive` 와 같은 모양. */
function order(externalId: string, state: string) {
  return {
    order_id: `00000000-0000-4000-8000-${externalId.padStart(12, '0')}`,
    external_id: externalId,
    source: 'OrderSimulator',
    state,
    origin: 'N-WH-N',
    destination: 'N-SHIP',
    payload_type: 'pallet',
    priority: 0,
    mission_ids: state === 'Processing' ? ['m-1'] : [],
  };
}

test('관제 주문 탭 — 배정됨/미배정이 실계약을 세고 `*` 는 걷혔다 (TASK-066 ①)', async ({ page }) => {
  await mockFleetSocket(
    page,
    frame({
      orders: [
        order('1', 'Processing'),
        order('2', 'Processing'),
        order('3', 'Received'),
        // 종결분은 화면에 잠시 남지만 열린 주문 집계에는 들어가지 않는다.
        order('4', 'Completed'),
      ],
    }),
  );
  await page.goto('/fleet');

  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();

  await expect(ops.locator('[data-stat="assigned"]')).toContainText('2');
  await expect(ops.locator('[data-stat="unassigned"]')).toContainText('1');

  // #121·#122 가 세워 둔 계약 부재 표기가 이 자리에서 사라졌다는 것이 이 슬라이스의
  // 관측 가능한 결과다 — 별표가 다시 나타나면 주문 축이 뒤로 돌아간 것이다.
  await expect(ops.getByText('계약 준비 중')).toHaveCount(0);
  await expect(ops.locator('[data-stat] span[aria-hidden]')).toHaveCount(0);

  // 전체 탭의 주문 칸도 이벤트 수가 아니라 열린 주문 수를 센다.
  await ops.locator('[data-chip="all"]').click();
  await expect(ops.locator('[data-stat="order"]')).toContainText('3');
});

test('관제 뷰 — 되감기 바 톱니 → 보존 설정 저장 왕복 (ADR-056 S4)', async ({ page }) => {
  await mockFleetSocket(page, frame());

  // fleet `/config/retention` 을 가로챈다 — GET 은 현재 두 축, PUT 은 갱신을 되돌려 준다.
  // Authorization+Content-Type 이 preflight 를 유발하므로 OPTIONS 에 PUT 을 허용한다.
  let putBody: Record<string, number> | null = null;
  await page.route('**/config/retention', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') {
      return route.fulfill({
        status: 204,
        headers: {
          'access-control-allow-origin': '*',
          'access-control-allow-headers': 'authorization, content-type',
          'access-control-allow-methods': 'GET, PUT, OPTIONS',
        },
      });
    }
    if (req.method() === 'PUT') {
      putBody = req.postDataJSON() as Record<string, number>;
      return route.fulfill({
        status: 200,
        headers: { 'access-control-allow-origin': '*' },
        contentType: 'application/json',
        body: JSON.stringify({
          ops_history_retention_days: putBody.ops_history_retention_days,
          rewind_retention_hours: putBody.rewind_retention_hours,
          boundary_kind: 'calendar-day',
          boundary_utc_offset_minutes: 540,
        }),
      });
    }
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify({
        ops_history_retention_days: 30,
        rewind_retention_hours: 24,
        boundary_kind: 'calendar-day',
        boundary_utc_offset_minutes: 540,
      }),
    });
  });

  await page.goto('/fleet');
  await expect(page.locator('[data-rewind-bar]')).toBeVisible();

  // 되감기 바 오른쪽 끝 톱니가 다이얼로그를 연다.
  await page.locator('[data-retention-settings]').click();
  await expect(page.getByText(ko.retention.title, { exact: true })).toBeVisible();

  // 서버가 준 현재 값이 두 필드에 실린다 (30일 · 24시간).
  const hist = page.locator('[data-retention-field="hist"]');
  const rec = page.locator('[data-retention-field="rec"]');
  await expect(hist).toHaveValue('30');
  await expect(rec).toHaveValue('24');

  // 이력 보존을 7 로 고치고 저장 → PUT 이 두 값을 싣고, 적용됨 칩이 선다.
  await hist.fill('7');
  await page.getByRole('button', { name: ko.retention.save }).click();
  await expect(page.locator('[data-retention-applied]')).toBeVisible();
  expect(putBody).toEqual({ ops_history_retention_days: 7, rewind_retention_hours: 24 });

  // 저장 후엔 적용값과 같아져 저장 버튼이 다시 잠긴다(변경 없음).
  await expect(page.getByRole('button', { name: ko.retention.save })).toBeDisabled();
});

test('관제 맵 — 툴바 검색이 이름으로 찾아 그 자리로 데려간다 (B74)', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await expect(page.getByRole('heading', { name: ko.title })).toBeVisible();

  // 돋보기 → 표시 옵션과 같은 자리의 팝오버. 비어 있으면 전체가 선다(무엇을 찾을 수 있는지가 먼저).
  await page.getByTestId('map-search-button').click();
  const popover = page.getByTestId('map-search-popover');
  await expect(popover).toBeVisible();
  await expect(popover.getByTestId('map-search-hit').first()).toBeVisible();
  await expect(popover.getByText(ko.map.searchKind.robot).first()).toBeVisible();

  // 이름으로 좁힌다 — 데모 월드의 충전 도크 노드 하나.
  await popover.getByRole('textbox').fill('충전 도크 1');
  const hits = popover.getByTestId('map-search-hit');
  await expect(hits).toHaveCount(1);
  await expect(hits.first()).toContainText('N-CH1');
  await expect(hits.first()).toContainText(ko.map.searchKind.node);

  // 고르면 ① 팝오버가 닫히고 ② 맵에서 직접 누른 것과 같은 상태 — 그 노드의 객체 팝업이 선다.
  await hits.first().click();
  await expect(popover).toBeHidden();
  const objectPopup = page.locator('[data-object-popup="node"]');
  await expect(objectPopup).toBeVisible();
  await expect(objectPopup).toContainText('충전 도크 1');

  // 없는 이름은 글자로 말한다.
  await page.getByTestId('map-search-button').click();
  await popover.getByRole('textbox').fill('그런 이름 없음');
  await expect(popover.getByText(ko.map.searchEmpty)).toBeVisible();
  await expect(popover.getByTestId('map-search-hit')).toHaveCount(0);
});
