/**
 * A stand-in for the order simulator (:21071), shared by the order simulation spec and the screen
 * album: it intercepts `GET /state` and answers in the real contract's shape (`SimSnapshot` in
 * `servers/order-sim/src/lib.rs`), so the screen fills without another server.
 */
import type { Page } from '@playwright/test';

/** Same shape as the server `SimSnapshot`; a field change must break here first. */
export function orderSimSnapshot() {
  const now = Date.UTC(2026, 7, 1, 9, 0, 0);
  return {
    running: true,
    rate: 10,
    cancel_rate: 0,
    first_firing: 'one_period_out',
    elapsed_ms: 905_250,
    wall_time_ms: now,
    // Unbound file fallback is the default: the state that must show no editing surface.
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
      // Paused: excluded from totals and has no countdown.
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
      // Nobody judged this one; it must read as a different outcome from a rejection.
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
      // Rejected: the reason must be on the row so reconciliation can drill down to it. See ADR-034.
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
      // Cancelled: whether a robot already picked it up decides the caller's next move.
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
        external_id_conflict: 0,
        queue_overflow: 0,
        destination_unavailable: 2,
        no_route: 1,
        no_capable_robot: 0,
        position_unknown: 0,
      },
      cancel_refused: 0,
      cancel_refused_by: { payload_aboard: 0, payload_may_be_aboard: 0 },
      destination_changed: 0,
      destination_refused: 0,
      destination_refused_by: {
        unknown_order: 0,
        ended: 0,
        not_taken_in: 0,
        unavailable: 0,
        no_route: 0,
        handover_started: 0,
        not_confirmed_aboard: 0,
        not_one_drop: 0,
      },
      destination_unanswered: 0,
    },
  };
}

/** Intercepts `GET /state`. `fail` simulates a dead simulator. */
export async function stubOrderSim(
  page: Page,
  options: {
    fail?: boolean;
    running?: boolean;
    boundTo?: string;
    empty?: boolean;
    /** No solution has started the simulator yet (ADR-070): the shape of a shipped build right after boot. */
    unstarted?: boolean;
    /** Fields put over the answer, for a scene that needs its own schedules, log or tally. */
    over?: Record<string, unknown>;
  } = {},
) {
  await page.route('**/state', (route) => {
    // The Authorization header triggers a preflight; the reply must match the real
    // server's OPTIONS response for the GET to pass the browser.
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
      ...orderSimSnapshot(),
      running: options.running ?? true,
      // Without a starter there is no source either: the real shape right after boot.
      ...(options.unstarted ? { config_source: 'none', solution_id: null } : {}),
    };
    // Bound state (ADR-043), exactly as `SyncSimulation` would leave it.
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
      body: JSON.stringify({ ...(options.empty ? { ...bound, schedules: [], recent: [] } : bound), ...options.over }),
    });
  });
}
