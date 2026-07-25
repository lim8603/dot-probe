import { expect, test, type Page } from '@playwright/test';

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
  current_task: null,
  status: 'Ready',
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
  current_task: null,
  status: 'Fault',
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
    ...overrides,
  });
}

/** WS 를 가로채 첫 연결에 프레임 하나를 흘린다. */
async function mockFleetSocket(page: Page, payload: string | null) {
  await page.routeWebSocket(WS_URL, (ws) => {
    if (payload !== null) ws.send(payload);
  });
}

test('관제 뷰 — WS 프레임이 로스터·타임라인·통계로 갈라져 표시된다', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  await expect(page.getByRole('heading', { name: '관제 뷰' })).toBeVisible();
  // 프레임이 가드를 통과했다면 로봇 수가 반영된다(버려졌으면 0대).
  await expect(page.getByText('로봇 2대')).toBeVisible();

  // 기본 필터(전체) = 통합 타임라인. 문구는 클라 i18n 이 kind 로 만든다.
  await expect(page.getByText('미션 시작')).toBeVisible();
  await expect(page.getByText('알람 발생')).toBeVisible();
  await expect(page.getByText('E-STOP: operator button')).toBeVisible();

  // 알람 미읽음 배지 1건 (알람 레인만 센다 — 미션 이벤트는 배지에 안 잡힌다).
  await expect(page.locator('.MuiBadge-badge')).toHaveText('1');

  // 로봇 칩 → 로스터로 전환("로봇은 이벤트가 아니라 상태").
  await page.getByRole('button', { name: '로봇', exact: true }).click();
  const roster = page.getByRole('listbox', { name: '로봇' });
  await expect(roster.getByRole('option')).toHaveCount(2);
  await expect(roster.getByText('E2E-AMR-001')).toBeVisible();
  await expect(roster.getByText('오류')).toBeVisible();

  // 통계 행이 필터에 따라 재구성된다 — 로봇 필터에서만 나오는 항목으로 확인
  // (준비/오류는 로스터 칩과 문구가 겹쳐 판정이 흐려진다).
  await expect(page.getByText('충전중', { exact: true })).toBeVisible();
});

test('관제 뷰 — serial 딥링크가 런타임 로봇으로 해석된다 (B3)', async ({ page }) => {
  await mockFleetSocket(page, frame());
  // 기준정보 인스턴스 패널은 serial 로 부르고, 런타임 프레임의 키는 UUID 다.
  await page.goto(`/fleet?robot=${READY_ROBOT.serial_number}`);

  await page.getByRole('button', { name: '로봇', exact: true }).click();
  const selected = page.getByRole('option', { selected: true });
  await expect(selected).toHaveCount(1);
  await expect(selected).toContainText(READY_ROBOT.serial_number);
});

test('관제 뷰 — 데이터가 없으면 빈 여백 대신 안내 표면이 선다', async ({ page }) => {
  // 프레임을 아예 보내지 않는다 = 설치 직후(로봇 0, 이벤트 0, 라이브 0).
  await mockFleetSocket(page, null);
  await page.goto('/fleet');

  // 초기 위치 패널에도 로봇 목록이 있어 관제 패널 region 안으로 좁힌다.
  const ops = page.getByRole('region', { name: '운영 현황' });
  await expect(ops.getByText('아직 표시할 이벤트가 없습니다')).toBeVisible();
  await page.getByRole('button', { name: '로봇', exact: true }).click();
  await expect(ops.getByText('수신된 로봇이 없습니다', { exact: true })).toBeVisible();
});
