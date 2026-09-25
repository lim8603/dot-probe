import { expect, test } from './fixtures';
import { apiToken } from './helpers';

/**
 * End-to-end check of the real Solution -> order-sim `SyncSimulation` push. See ADR-043.
 *
 * `order-simulation.spec.ts` mocks order-sim in the browser and stops at the edit
 * store (Solution DB). This spec runs a real order-sim process with no mocking and
 * verifies that creating a reservation makes the Solution send `SyncSimulation`, and
 * that order-sim binds to that scenario (`/state` flips to `config_source=sync`).
 *
 * ## Required live backend (started by hand, like the other backend specs)
 *
 * Runs only when `E2E_ORDER_SIM_LIVE=1`; otherwise it skips and the normal suite stays
 * green. Stage = `deploy/run-local-stack.ps1 -Sync`, or by hand:
 *   - `solution-serve-test` started with `ORDER_SIM_GRPC_URL=http://127.0.0.1:21081`
 *   - `order-sim-serve` started with the **same `JWT_SECRET`** (gRPC = ORDER_SIM_GRPC_ADDR
 *     21081, HTTP = ORDER_SIM_HTTP_ADDR 21071). order-sim must be fresh (unbound): one
 *     instance binds to one solution and rebinding means a restart.
 *   - `E2E_ORDER_SIM_URL` (default `http://127.0.0.1:21071`) = order-sim `/state`.
 */

const ORDER_SIM_URL = process.env.E2E_ORDER_SIM_URL ?? 'http://127.0.0.1:21071';

test.describe('live SyncSimulation push (order-sim not mocked)', () => {
  test.skip(!process.env.E2E_ORDER_SIM_LIVE, 'needs a live order-sim stage (E2E_ORDER_SIM_LIVE=1)');

  const pendingJobs: string[] = [];

  test.afterAll(async ({ request }) => {
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };
    while (pendingJobs.length > 0) {
      const id = pendingJobs.pop()!;
      await request.delete(`/api/v1/simulation-jobs/${id}`, auth);
    }
  });

  test('creating a reservation makes the Solution push the scenario to the live order-sim (/state=sync)', async ({
    page,
    request,
  }) => {
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };

    // The push goes only to a Running(Simulation) solution (live solutions are excluded
    // by the resync SQL filter). The seeded solution becomes Running(Simulation) on start.
    const solutions = (await (
      await request.get('/api/v1/solutions?page_size=100', auth)
    ).json()) as { items: { id: string; state: string }[] };
    const sim = solutions.items.find((s) => s.state === 'Running(Simulation)');
    expect(sim, 'the seed must provide a Running(Simulation) solution').toBeTruthy();
    const solutionId = sim!.id;

    // A simulation-domain write (create job -> activate -> reserve) pushes the active job to the live order-sim.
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
    expect(resv.ok(), `create reservation: ${await resv.text()}`).toBeTruthy();

    // The live order-sim `/state` must be bound and carry the scenario. The push follows the
    // write immediately but is fire-and-forget (errors are only logged), so poll briefly.
    await expect(async () => {
      const state = (await (
        await request.get(`${ORDER_SIM_URL}/state`, auth)
      ).json()) as {
        config_source: string;
        solution_id?: string;
        schedules: { name: string; origin: string; destination: string }[];
      };
      expect(state.config_source, 'a received sync snapshot reports sync, not file/none').toBe('sync');
      expect(state.solution_id, 'the bound solution must be the one that pushed').toBe(solutionId);
      expect(
        state.schedules.some((s) => s.origin === 'N-WH-N' && s.destination === 'N-SHIP'),
        'the seeded reservation must appear in the live simulator scenario',
      ).toBeTruthy();
    }).toPass({ timeout: 10_000 });

    // The page reads that live state (no mocking), so the reservation row appears.
    await page.goto('/simulation/orders');
    await expect(page.getByText('e2e-북측')).toBeVisible();
  });
});
