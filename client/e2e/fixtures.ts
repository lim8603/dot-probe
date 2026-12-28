import { test as base, expect, type APIRequestContext, type Page } from '@playwright/test';
import { apiToken, E2E_BASE_URL } from './helpers';
import { SEED } from './seed-data';

/**
 * Fixture that cleans up after each test.
 *
 * The dev DB fills up not because specs are careless but because of three product delete
 * rules: soft delete (users, BR-SOL-05), single-live protection (promoted solutions,
 * ADR-020/022) and label `RESTRICT` (organizations and backgrounds, ADR-030). All three are
 * right in production and the public API cannot bypass them, so the build-up is structural.
 *
 * The server has a force-delete path compiled only with the `test-support` cargo feature
 * (`servers/solution/src/test_support.rs`). This fixture tracks what a test creates and
 * removes it through that path after every test. It runs as fixture teardown, so cleanup
 * runs even when the test fails.
 *
 * ```ts
 * import { test, expect } from './fixtures';
 *
 * test('...', async ({ page, cleanup }) => {
 *   const name = 'e2e-user';          // fixed name, unique per spec
 *   cleanup.track('users', name);     // track before creating so a failure still cleans up
 *   await cleanup.reclaim();          // remove a same-named row a crashed run left behind
 *   ...
 * });
 * ```
 *
 * Names carry no `Date.now()`. If names changed per run, a second look at a screen would be
 * a different screen, and mockup and screenshot comparison would depend on a person telling
 * them apart. The reason timestamps existed (a crashed run's leftovers block the next run
 * with 409) is removed by `Cleanup.reclaim`.
 *
 * If the server runs without the feature, force delete fails quietly with 404 and the dev DB
 * fills up again. So `auth.setup.ts` checks the endpoint before anything runs and stops the
 * whole suite when it is missing.
 */

/**
 * Console warnings that mean the page drew something wrong, though every element a spec looks at
 * is there: React keys that collide (a row drawn twice or dropped), elements nested or placed as a
 * direct child where HTML forbids them, and a MUI select holding a value none of its options has (the field reads
 * blank). They print and nothing else notices, so every test fails on them.
 */
const DRAWN_WRONG = [
  /Encountered two children with the same key/,
  // A wrong direct child (a row or text straight under a table) prints only the first phrase.
  /cannot be a child of|cannot be a descendant of|cannot contain a nested|validateDOMNesting/,
  /out-of-range value/,
];

function watchConsoleWarnings(page: Page): string[] {
  const seen: string[] = [];
  page.on('console', (message) => {
    if (message.type() !== 'error' && message.type() !== 'warning') return;
    const text = message.text();
    if (DRAWN_WRONG.some((pattern) => pattern.test(text))) seen.push(text.slice(0, 300));
  });
  return seen;
}

/** Entities that support force delete; the path segment matches the public API. */
export type TrackableEntity =
  | 'organizations'
  | 'users'
  | 'maps'
  | 'solutions'
  | 'robot-models'
  | 'robot-instances'
  | 'payloads'
  | 'payload-tags'
  | 'payload-instances'
  | 'equipments'
  | 'equipment-types'
  | 'protocols'
  | 'job-templates'
  | 'sw-packages'
  | 'work-instructions';

interface EntityShape {
  /** Column filterable with `filter[...]`; holds the name the spec knows. */
  readonly nameField: string;
  /**
   * Cleanup order, lower first. Follows ownership upward: solutions before backgrounds,
   * instances before models, organizations last since removing them only detaches labels.
   */
  readonly order: number;
}

const ENTITIES: Record<TrackableEntity, EntityShape> = {
  solutions: { nameField: 'name', order: 10 },
  'work-instructions': { nameField: 'name', order: 20 },
  'job-templates': { nameField: 'name', order: 20 },
  'robot-instances': { nameField: 'serial_number', order: 20 },
  'payload-instances': { nameField: 'serial_number', order: 20 },
  equipments: { nameField: 'name', order: 20 },
  // Instances reference their type (RESTRICT, ADR-062), so types go with the models.
  'equipment-types': { nameField: 'name', order: 40 },
  'sw-packages': { nameField: 'name', order: 20 },
  maps: { nameField: 'name', order: 30 },
  'robot-models': { nameField: 'name', order: 40 },
  payloads: { nameField: 'name', order: 40 },
  // Carrying a tag refuses its delete, so tags go after the payloads.
  'payload-tags': { nameField: 'name', order: 50 },
  // Organizations own protocols (RESTRICT, ADR-063), so protocols go before organizations.
  protocols: { nameField: 'name', order: 60 },
  users: { nameField: 'username', order: 80 },
  organizations: { nameField: 'name', order: 90 },
};

/** Force-delete path; exists only when the server has the `test-support` feature. */
export function forceDeletePath(entity: TrackableEntity, id: string) {
  return `/api/v1/test-support/${entity}/${id}`;
}

interface TrackedItem {
  entity: TrackableEntity;
  name: string;
}

export interface Cleanup {
  /**
   * Tracks something this test creates. Call it before or right after creating: a failure
   * between creating and tracking leaves a leftover.
   */
  track(entity: TrackableEntity, name: string): void;
  /**
   * Removes, now, the tracked names that a previous run left behind.
   *
   * Specs with fixed names call it once before creating. Teardown runs even when a test fails,
   * but not when the process dies or the server goes down; the row left then blocks the next
   * run's create with 409. That is why names used to carry timestamps, and this removes the
   * reason.
   *
   * Deletes in ownership order, not tracking order (the same path as `run`), so solutions go
   * before backgrounds.
   */
  reclaim(): Promise<void>;
  /** Removes the tracked items now. Runs automatically when the test ends, so specs rarely call it. */
  run(): Promise<void>;
}

/**
 * Finds ids by name. The list filter is `ILIKE '%v%'`, so an exact-match re-filter is
 * required: querying `e2e-1` also returns `e2e-17`.
 */
async function resolveIds(
  request: APIRequestContext,
  token: string,
  entity: TrackableEntity,
  names: string[],
): Promise<string[]> {
  const { nameField } = ENTITIES[entity];
  const ids: string[] = [];
  for (const name of names) {
    const params = new URLSearchParams({
      page: '0',
      page_size: '100',
      [`filter[${nameField}]`]: name,
    });
    const res = await request.get(`/api/v1/${entity}?${params.toString()}`, {
      headers: { Authorization: `Bearer ${token}` },
    });
    if (!res.ok()) continue;
    const body = (await res.json()) as { items?: Array<Record<string, unknown>> };
    for (const item of body.items ?? []) {
      if (item[nameField] === name && typeof item.id === 'string') ids.push(item.id);
    }
  }
  return ids;
}

function createCleanup(request: APIRequestContext): Cleanup {
  const tracked: TrackedItem[] = [];
  let done = false;

  /** Force-deletes the tracked names in ownership order; does nothing when nothing is tracked. */
  async function purge() {
    if (tracked.length === 0) return;

    const token = await apiToken(request);
    const byEntity = new Map<TrackableEntity, Set<string>>();
    for (const { entity, name } of tracked) {
      const names = byEntity.get(entity) ?? new Set<string>();
      names.add(name);
      byEntity.set(entity, names);
    }

    const ordered = [...byEntity.keys()].sort(
      (a, b) => ENTITIES[a].order - ENTITIES[b].order,
    );
    const failures: string[] = [];
    for (const entity of ordered) {
      const names = [...(byEntity.get(entity) ?? [])];
      const ids = await resolveIds(request, token, entity, names);
      for (const id of ids) {
        const res = await request.delete(forceDeletePath(entity, id), {
          headers: { Authorization: `Bearer ${token}` },
        });
        // 404 means the server lacks the feature. auth.setup catches that first, but a server
        // swapped mid-run must not pass silently either.
        if (!res.ok()) failures.push(`${entity}/${id} → ${res.status()}`);
      }
    }
    // Swallowing cleanup failures brings back what this fixture exists to prevent: leftovers piling up unnoticed.
    expect(failures, `force delete failed; leftovers remain in the dev DB`).toEqual([]);
  }

  return {
    track(entity, name) {
      tracked.push({ entity, name });
    },
    async reclaim() {
      await purge();
    },
    async run() {
      if (done) return;
      done = true;
      await purge();
    },
  };
}

/** The floor the console remembers (`PICKED_LIVE_KEY` in `useLiveSolutions`); the app module needs a browser. */
const PICKED_LIVE_KEY = 'probe.fleet.pickedLive';

export const test = base.extend<{ cleanup: Cleanup }, { demoFloorId: string }>({
  // The second argument is positional, so its name is free. Naming it `use` as Playwright
  // does makes eslint's react-hooks rule read it as React's `use` hook and report an error.

  /**
   * The demo solution's id, looked up once per worker.
   *
   * Without a remembered floor the console opens the first running live solution by name, and
   * the e2e database may hold other running solutions (a reference site seeded for the album) that
   * sort ahead of the demo. Specs written against the demo floor would then open another floor.
   */
  demoFloorId: [
    async ({ playwright }, provide) => {
      const api = await playwright.request.newContext({ baseURL: E2E_BASE_URL });
      try {
        const token = await apiToken(api);
        const params = new URLSearchParams({ page: '0', page_size: '100', 'filter[name]': SEED.solution });
        const res = await api.get(`/api/v1/solutions?${params.toString()}`, {
          headers: { Authorization: `Bearer ${token}` },
        });
        expect(res.ok(), `solution lookup (${res.status()})`).toBeTruthy();
        // The name filter is `ILIKE '%v%'`, so the match is made exact here.
        const items = ((await res.json()) as { items?: { id: string; name: string }[] }).items ?? [];
        const id = items.find((s) => s.name === SEED.solution)?.id;
        expect(id, `the demo solution ${SEED.solution} is seeded`).toBeTruthy();
        await provide(id!);
      } finally {
        await api.dispose();
      }
    },
    { scope: 'worker' },
  ],

  /**
   * Every page starts with the demo floor remembered unless the page has already picked one, so a
   * spec that picks another floor from the selector keeps it across a reload.
   */
  page: async ({ page, demoFloorId }, provide) => {
    const warnings = watchConsoleWarnings(page);
    await page.addInitScript(
      ([key, id]) => {
        if (localStorage.getItem(key) === null) localStorage.setItem(key, id);
      },
      [PICKED_LIVE_KEY, demoFloorId] as const,
    );
    await provide(page);
    expect(warnings, 'React or MUI warned that the page drew something wrong').toEqual([]);
  },

  cleanup: async ({ request }, provide) => {
    const cleanup = createCleanup(request);
    await provide(cleanup);
    // Fixture teardown runs even when the test fails; what a failed test leaves behind is the
    // surest leftover.
    await cleanup.run();
  },
});

export { expect };
