import { expect, test } from './fixtures';
import { apiToken } from './helpers';

/**
 * 실 Solution → order-sim `SyncSimulation` push E2E (TASK-067, ADR-043).
 *
 * `order-simulation.spec.ts` 가 명시적으로 남겨 둔 "화면 반영(/state)은 실환경
 * 검증의 몫"을 닫는다. 그 스위트는 order-sim 을 브라우저에서 **목킹**하고 편집
 * 스토어(Solution DB)까지만 확인한다 — 실제 gRPC push 는 스위트 밖이라고 적었다.
 * 여기서는 **실 order-sim 프로세스**를 띄우고 목킹을 제거해, 예약을 만들면 Solution
 * 이 실제로 `SyncSimulation` 을 쏘고 order-sim 이 그 시나리오로 결속되는지 —
 * `/state` 가 `config_source=sync` 로 뒤집히는지 — 를 관통 검증한다.
 *
 * ## 이 스펙이 전제하는 실 백엔드 (다른 백엔드 스펙과 같은 관례: 수동 기동)
 *
 * `E2E_ORDER_SIM_LIVE=1` 일 때만 돈다 (무대가 없으면 스킵 — 일반 스위트는 그대로
 * 그린). 무대 = `deploy/run-local-stack.ps1 -Sync` 또는 수동:
 *   - `solution-serve-test` 를 `ORDER_SIM_GRPC_URL=http://127.0.0.1:21081` 로 기동
 *   - `order-sim-serve` 를 **같은 `JWT_SECRET`** 으로 기동 (수신 = ORDER_SIM_GRPC_ADDR
 *     21081, 읽기 = ORDER_SIM_HTTP_ADDR 21071). order-sim 은 결속 전(fresh)이라야
 *     한다 — 한 인스턴스는 한 솔루션에 결속되고 재결속은 재시작이다(ADR-043).
 *   - `E2E_ORDER_SIM_URL` (기본 `http://127.0.0.1:21071`) = order-sim `/state`.
 */

const ORDER_SIM_URL = process.env.E2E_ORDER_SIM_URL ?? 'http://127.0.0.1:21071';

test.describe('실 SyncSimulation push (order-sim 목킹 없음)', () => {
  test.skip(!process.env.E2E_ORDER_SIM_LIVE, '실 order-sim 무대 필요 (E2E_ORDER_SIM_LIVE=1)');

  const pendingJobs: string[] = [];

  test.afterAll(async ({ request }) => {
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };
    while (pendingJobs.length > 0) {
      const id = pendingJobs.pop()!;
      await request.delete(`/api/v1/simulation-jobs/${id}`, auth);
    }
  });

  test('예약을 만들면 Solution 이 실 order-sim 에 시나리오를 push 한다 (/state=sync)', async ({
    page,
    request,
  }) => {
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };

    // push 는 Running(Simulation) 솔루션에만 간다 (B33 라이브 배제 · resync SQL 필터).
    // 시드가 세운 솔루션은 start 로 Running(Simulation) 이 된다.
    const solutions = (await (
      await request.get('/api/v1/solutions?page_size=100', auth)
    ).json()) as { items: { id: string; state: string }[] };
    const sim = solutions.items.find((s) => s.state === 'Running(Simulation)');
    expect(sim, 'seed 가 Running(Simulation) 솔루션을 세워야 한다').toBeTruthy();
    const solutionId = sim!.id;

    // 시뮬 도메인 쓰기(잡 생성 → 활성 → 예약)가 활성 잡을 실 order-sim 에 push 한다.
    const job = (await (
      await request.post('/api/v1/simulation-jobs', {
        ...auth,
        data: { solution_id: solutionId, name: 'e2e-sync' },
      })
    ).json()) as { id: string };
    pendingJobs.push(job.id);
    await request.post(`/api/v1/simulation-jobs/${job.id}/activate`, auth);
    const resv = await request.post(`/api/v1/simulation-jobs/${job.id}/reservations`, {
      ...auth,
      data: {
        name: 'e2e-북측',
        origin: 'N-WH-N',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        period_secs: 600,
      },
    });
    expect(resv.ok(), `예약 생성: ${await resv.text()}`).toBeTruthy();

    // 실 order-sim /state 가 결속되고 그 시나리오를 받았는가. push 는 쓰기 직후지만
    // fire-and-forget(에러는 로그만)이라 잠깐 폴한다.
    await expect(async () => {
      const state = (await (
        await request.get(`${ORDER_SIM_URL}/state`, auth)
      ).json()) as {
        config_source: string;
        solution_id?: string;
        schedules: { name: string; origin: string; destination: string }[];
      };
      expect(state.config_source, 'sync 스냅샷을 받으면 file/none 이 아니라 sync').toBe('sync');
      expect(state.solution_id, '결속 솔루션이 push 원본과 같아야 한다').toBe(solutionId);
      expect(
        state.schedules.some((s) => s.origin === 'N-WH-N' && s.destination === 'N-SHIP'),
        '시드 예약이 실 시뮬레이터 시나리오에 서야 한다',
      ).toBeTruthy();
    }).toPass({ timeout: 10_000 });

    // 그리고 화면이 그 **실** 상태를 읽는다 (목킹 없이) — 예약 행이 뜬다.
    await page.goto('/simulation/orders');
    await expect(page.getByText('e2e-북측')).toBeVisible();
  });
});
