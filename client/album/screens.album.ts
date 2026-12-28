import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import AxeBuilder from '@axe-core/playwright';
import { type APIRequestContext, test, type Page } from '@playwright/test';
import { apiToken, FLEET_WS_URL, genericRowByName, rowByName } from '../e2e/helpers';
import { stubOrderSim } from '../e2e/orderSimStub';
import { SEED } from '../e2e/seed-data';
import { type MockRobot, mockDriveLimits, mockEndingsHeldFor, mockFleet, mockStandbyFleet, ROBOTS, SITE_SOLUTION, siteRobots } from './fleetMock';

/**
 * One photograph per screen and theme, plus that screen's axe violations.
 *
 * Shots are taken at the viewport (what an operator sees without scrolling), not the full page.
 * A step that cannot find its row or button still takes the shot and records the miss, so one
 * changed screen does not hide the rest of the album.
 */

const OUT = process.env.ALBUM_OUT!;
mkdirSync(OUT, { recursive: true });

type Theme = 'light' | 'dark';
const THEMES: Theme[] = ['light', 'dark'];

interface Shot {
  id: string;
  /** Screen type the album groups by: the three kinds the review fixes by type. */
  group: 'fleet' | 'master' | 'solution' | 'simulation' | 'other';
  path: string | ((page: Page) => Promise<string>);
  /** Seeded row to select so the detail pane shows; `generic` rows are system types. */
  select?: { name: string; generic?: boolean };
  /** Button to press once the screen is up (an add dialog, the order dialog). */
  press?: string;
  /**
   * Several to press in turn, for a state a single press does not reach (a robot's popup). A
   * `{ longPress }` step rests a finger on that robot's marker, as a touch screen opens its menu.
   * A `{ zoomBeside }` step zooms in beside that robot until markers draw at full size.
   */
  steps?: Array<string | { longPress: string } | { zoomBeside: string }>;
  fleet?: boolean;
  anonymous?: boolean;
  /** Shot as on a robot's own screen: 1280 × 800 and touch, where a person stands beside the robot. */
  robotScreen?: boolean;
  /** The order simulator answers from a stand-in, as the fleet does for `fleet` shots. */
  orderSim?: boolean;
  /** Six of the floor's robots stand in as one of each kind but AMR, so the map shows every mark. */
  kinds?: boolean;
  /** The fleet's order record reaches back only this many days, as under a short retention. */
  heldDays?: number;
  /** Robots report drive limits, one axis held down by an alarm grade. */
  driveLimits?: boolean;
  /** The floor's fleet is a standby in this phase: it answers its status read and opens no socket. */
  standby?: 'standby' | 'standby_incompatible' | 'standby_manual';
}

/**
 * A protocol the e2e database always holds (the standard library), for the protocol detail. A
 * system row, so it is found by the name the Korean console shows for it.
 */
const SHOT_PROTOCOL = '프로브 표준 이재 IR';

/** The robot's own screen, the size navigation mode is laid out for. */
const ROBOT_SCREEN = { width: 1280, height: 800 };

/** Rests a finger on a robot's marker long enough for its menu, through the map's dev hook. */
async function longPressRobot(page: Page, robotId: string): Promise<void> {
  const at = await page.evaluate((id) => {
    const hook = (
      window as unknown as {
        __probeLayoutTest: {
          map: { getPixelFromCoordinate(c: number[]): number[] };
          robots: { getFeatures(): Array<{ get(key: string): unknown; getGeometry(): { getCoordinates(): number[] } }> };
        };
      }
    ).__probeLayoutTest;
    const marker = hook.robots.getFeatures().find((f) => f.get('featureId') === id);
    if (!marker) return null;
    const [px, py] = hook.map.getPixelFromCoordinate(marker.getGeometry().getCoordinates());
    const box = document.querySelector('.ol-viewport')!.getBoundingClientRect();
    return { x: box.left + px, y: box.top + py };
  }, robotId);
  if (!at) throw new Error(`no marker for ${robotId}`);
  await page
    .locator('.ol-viewport')
    .first()
    .dispatchEvent('pointerdown', { pointerType: 'touch', isPrimary: true, pointerId: 7, clientX: at.x, clientY: at.y, bubbles: true });
  await page.waitForTimeout(700);
}

/** Looks a seeded solution up by name, for routes that carry its id. */
async function solutionId(page: Page, name: string = SEED.solution, lifecycle?: string): Promise<string> {
  const token = await apiToken(page.request);
  const res = await page.request.get('/api/v1/solutions?page_size=200', {
    headers: { Authorization: `Bearer ${token}` },
  });
  const items = ((await res.json()) as { items: { id: string; name: string; lifecycle?: string }[] }).items;
  return items.find((s) => s.name === name && (!lifecycle || s.lifecycle === lifecycle))?.id ?? '';
}

/**
 * The reference site's robots when its seed is in the e2e database, else null and the fleet
 * screens keep the demo floor. The fleet screens then open on that site, as the console remembers
 * a floor picked before.
 */
const SITE = siteRobots();
/** The floor the console remembers (`PICKED_LIVE_KEY` in `useLiveSolutions`); the app module needs a browser. */
const PICKED_LIVE_KEY = 'probe.fleet.pickedLive';
const FOCUS: MockRobot[] = SITE ?? [];
/** The working robot the popups follow, and the faulted one. */
const WORKING = SITE ? FOCUS[0].serial : 'E2E-AMR-001';
const FAULTED = SITE ? FOCUS[1].serial : 'E2E-AMR-002';
const FAULTED_ID = SITE ? FOCUS[1].id : '22222222-2222-2222-2222-222222222222';
/** A robot the fleet slows with its flow cap; the demo floor has none and opens the working robot. */
const CAPPED_ROBOT = FOCUS.find((r) => (r.speedCapMps ?? 0) > 0);
const CAPPED = CAPPED_ROBOT?.serial ?? WORKING;
const CAPPED_ID = CAPPED_ROBOT?.id ?? '11111111-1111-1111-1111-111111111111';
/** A robot a cap of zero stands on its way. */
const STOOD_ROBOT = FOCUS.find((r) => r.speedCapMps === 0);
const STOOD = STOOD_ROBOT?.serial ?? WORKING;
const STOOD_ID = STOOD_ROBOT?.id ?? '11111111-1111-1111-1111-111111111111';
/** A robot the fleet keeps from new work by a finding rather than by its own state. */
const HELD_ROBOT = FOCUS.find((r) => r.intake) ?? { serial: 'E2E-AMR-004', id: '44444444-4444-4444-4444-444444444444' };
/** An idle robot the fleet judges on every item and finds all met. */
const IDLE = FOCUS.find((r) => r.status === 'Ready' && !r.intake && !r.oldFleet)?.serial ?? 'E2E-AMR-003';
/** An idle robot held by a reason this console does not know; the demo floor has none. */
const UNKNOWN_REASON = FOCUS.find((r) => r.intake?.refused.includes('battery_low'))?.serial ?? HELD_ROBOT.serial;
/** An idle robot whose fleet does not list what it left unjudged; the demo floor has none. */
const OLD_FLEET = FOCUS.find((r) => r.oldFleet)?.serial ?? IDLE;

/**
 * Puts the site's fleet install back as it was before the shot; set while a shot has it moved.
 *
 * Runs after each test rather than at the end of its body, so a shot that fails still puts the
 * row back: the e2e database outlives the album, and other checks open the same site.
 */
let restoreSite: ((request: APIRequestContext) => Promise<void>) | null = null;

test.afterEach(async ({ request }) => {
  const restore = restoreSite;
  restoreSite = null;
  await restore?.(request);
});

/**
 * Points the site's fleet install at the mocked fleet, as the seed points the demo's stand-in,
 * and returns the site's solution id. Only the console address moves, and only for the shot:
 * the row goes back as it was through {@link restoreSite}.
 */
async function siteOnMockFleet(page: Page): Promise<string> {
  const token = await apiToken(page.request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const id = await solutionId(page, SITE_SOLUTION, 'live');
  const solution = (await (await page.request.get(`/api/v1/solutions/${id}`, auth)).json()) as {
    fleet_sw_instance_id?: string | null;
  };
  const install = solution.fleet_sw_instance_id;
  if (install) {
    const url = `/api/v1/sw-instances/${install}`;
    const row = (await (await page.request.get(url, auth)).json()) as Record<string, unknown>;
    if (row.console_url !== FLEET_WS_URL) {
      restoreSite = async (request) => {
        const back = await request.put(url, {
          headers: { Authorization: `Bearer ${await apiToken(request)}` },
          data: row,
        });
        if (!back.ok()) throw new Error(`the site's fleet install was not put back: ${back.status()}`);
      };
      await page.request.put(url, { ...auth, data: { ...row, console_url: FLEET_WS_URL } });
    }
  }
  return id;
}

/** The kinds the kinds shot stands in, in the order they replace the floor's robots from the third. */
const KIND_STAND_INS = ['agv', 'forklift', 'humanoid', 'quadruped', 'cobot', 'manipulator'] as const;
const kindSerial = (kind: string) => `ALBUM-${kind.toUpperCase()}`;

/**
 * The master data the kinds shot names its robots by: a model of each kind and an instance under
 * it. Made once and kept, as the seed is; the map reads a robot's kind through its instance's model.
 */
async function ensureKindRobots(page: Page): Promise<void> {
  const auth = { headers: { Authorization: `Bearer ${await apiToken(page.request)}` } };
  const first = async (path: string) =>
    ((await (await page.request.get(path, auth)).json()) as { items: { id: string }[] }).items[0]?.id;
  for (const kind of KIND_STAND_INS) {
    const name = `album-${kind}`;
    let model = await first(`/api/v1/robot-models?filter[name]=${encodeURIComponent(name)}`);
    if (!model) {
      const res = await page.request.post('/api/v1/robot-models', { ...auth, data: { name, robot_kind: kind } });
      model = ((await res.json()) as { id: string }).id;
    }
    const serial = kindSerial(kind);
    if (!(await first(`/api/v1/robot-instances?filter[serial_number]=${encodeURIComponent(serial)}`))) {
      await page.request.post('/api/v1/robot-instances', { ...auth, data: { model_id: model, serial_number: serial } });
    }
  }
}

/** Metres between the robots the kinds shot lines up, wide enough for their labels. */
const KIND_SPACING_M = 2.2;

/**
 * The floor's robots with six of them renamed to the kind stand-ins and lined up east of the third
 * robot's spot, the working robot (an AMR) at the head of the line, so one zoomed view holds every
 * mark. Headings differ so the notches show they turn.
 */
function withKinds(robots: MockRobot[]): MockRobot[] {
  const base = robots[2] ?? robots[0];
  return robots.map((robot, i) => {
    if (i === 0) return { ...robot, x: base.x - KIND_SPACING_M, y: base.y, theta: 0 };
    const kind = KIND_STAND_INS[i - 2];
    if (!kind) return robot;
    return { ...robot, serial: kindSerial(kind), x: base.x + (i - 2) * KIND_SPACING_M, y: base.y, theta: (i - 2) * 0.9 };
  });
}

const KIND_ROBOTS = withKinds(SITE ?? ROBOTS);

/**
 * Centres the map a little east of a robot, zoomed until markers draw at full size, so the robot
 * and the line beside it sit left of the popup that opens on the map's right.
 */
async function zoomBeside(page: Page, robotId: string): Promise<void> {
  await page.evaluate((id) => {
    const hook = (
      window as unknown as {
        __probeLayoutTest: {
          map: { getView(): { setCenter(c: number[]): void; setResolution(r: number): void } };
          robots: { getFeatures(): Array<{ get(key: string): unknown; getGeometry(): { getCoordinates(): number[] } }> };
        };
      }
    ).__probeLayoutTest;
    const marker = hook.robots.getFeatures().find((f) => f.get('featureId') === id);
    if (!marker) throw new Error(`no marker for ${id}`);
    const [x, y] = marker.getGeometry().getCoordinates();
    const view = hook.map.getView();
    // 0.035 m/px keeps a 1 m robot disc at its full 21 px.
    view.setResolution(0.035);
    view.setCenter([x + 13, y]);
  }, robotId);
}

/** The floor the editor shots open: the reference site when its seed is in, else the demo. */
const EDIT_SOLUTION = SITE ? SITE_SOLUTION : SEED.solution;
const EDIT_MAP = SITE ? SITE_SOLUTION : SEED.map;

/**
 * A draft copy of the floor's live solution, for the layout editor in its editing state (a live
 * solution opens read-only). Made once under a name of its own, so the seed loader, which finds its
 * draft by the live solution's name, never takes this one for it.
 */
async function draftId(page: Page): Promise<string> {
  const name = `${EDIT_SOLUTION} 초안`;
  const found = await solutionId(page, name);
  if (found) return found;
  const live = await solutionId(page, EDIT_SOLUTION, 'live');
  const token = await apiToken(page.request);
  const res = await page.request.post(`/api/v1/solutions/${live}/clone`, {
    headers: { Authorization: `Bearer ${token}` },
    data: { name },
  });
  return ((await res.json()) as { id: string }).id;
}

/** The floor's background, for the background editor. */
async function mapId(page: Page): Promise<string> {
  const token = await apiToken(page.request);
  const res = await page.request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(EDIT_MAP)}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  return ((await res.json()) as { items: { id: string }[] }).items[0]?.id ?? '';
}

const SHOTS: Shot[] = [
  { id: 'fleet', group: 'fleet', path: '/fleet', fleet: true },
  { id: 'fleet-standby', group: 'fleet', path: '/fleet', standby: 'standby_incompatible' },
  { id: 'fleet-order-dialog', group: 'fleet', path: '/fleet', fleet: true, press: '[data-primary-action]' },
  {
    id: 'fleet-order-move',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-primary-action]', 'role=radio[name="이동"]'],
  },
  {
    id: 'fleet-order-job',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-primary-action]', '[data-order-kind="job"]'],
  },
  {
    id: 'fleet-order-sw',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-primary-action]', '[data-order-kind="sw"]'],
  },
  {
    id: 'fleet-robot-popup',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-chip="robot"]', `[role="option"]:has-text("${FAULTED}")`],
  },
  {
    id: 'fleet-initial-pose',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-chip="robot"]', `[role="option"]:has-text("${WORKING}")`, 'role=button[name="초기 위치 지정"]'],
  },
  // A robot under the fleet's flow cap: its corner badge on the map and the popup's words.
  {
    id: 'fleet-speed-cap',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-chip="robot"]', `[role="option"]:has-text("${CAPPED}")`, { zoomBeside: CAPPED_ID }],
  },
  {
    id: 'fleet-speed-cap-stood',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-chip="robot"]', `[role="option"]:has-text("${STOOD}")`, { zoomBeside: STOOD_ID }],
  },
  // Intake: a robot held back lists every item with the reasons in view; a working robot, whose
  // payload is not judged, and an idle one all met fold it away.
  {
    id: 'fleet-intake-held',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-chip="robot"]', `[role="option"]:has-text("${HELD_ROBOT.serial}")`, { zoomBeside: HELD_ROBOT.id }],
  },
  {
    id: 'fleet-intake-unjudged',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: [
      '[data-chip="robot"]',
      `[role="option"]:has-text("${WORKING}")`,
      '[data-popup-details]',
      '[data-popup-intake] [aria-expanded]',
    ],
  },
  {
    id: 'fleet-intake-met',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: [
      '[data-chip="robot"]',
      `[role="option"]:has-text("${IDLE}")`,
      '[data-popup-details]',
      '[data-popup-intake] [aria-expanded]',
    ],
  },
  // Items the frame cannot vouch for are unconfirmed, not met: beside a reason this console does
  // not know, and on a fleet that does not list what it left unjudged.
  {
    id: 'fleet-intake-unknown',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-chip="robot"]', `[role="option"]:has-text("${UNKNOWN_REASON}")`],
  },
  {
    id: 'fleet-intake-unconfirmed',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: [
      '[data-chip="robot"]',
      `[role="option"]:has-text("${OLD_FLEET}")`,
      '[data-popup-details]',
      '[data-popup-intake] [aria-expanded]',
    ],
  },
  // The working robot's drive limits unfolded, its speed held down by an alarm grade.
  {
    id: 'fleet-drive-limits',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    driveLimits: true,
    steps: [
      '[data-chip="robot"]',
      `[role="option"]:has-text("${WORKING}")`,
      '[data-popup-details]',
      '[data-popup-drive-limits] [aria-expanded]',
    ],
  },
  {
    id: 'fleet-navigation',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-chip="robot"]', `[role="option"]:has-text("${WORKING}")`, '[data-popup-follow]'],
  },
  // One robot of each kind on the floor, the forklift picked so its popup names the kind.
  {
    id: 'fleet-robot-kinds',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    kinds: true,
    steps: [
      '[data-chip="robot"]',
      `[role="option"]:has-text("${kindSerial('forklift')}")`,
      { zoomBeside: KIND_ROBOTS[0].id },
    ],
  },
  { id: 'fleet-map-options', group: 'fleet', path: '/fleet', fleet: true, press: '[aria-label="표시 옵션"]' },
  { id: 'fleet-settings', group: 'fleet', path: '/fleet', fleet: true, press: '[data-fleet-settings]' },
  // The same fleet view on the screen held beside a robot.
  { id: 'robot-screen-fleet', group: 'fleet', path: '/fleet', fleet: true, robotScreen: true },
  {
    id: 'robot-screen-popup',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    robotScreen: true,
    steps: ['[data-chip="robot"]', `[role="option"]:has-text("${WORKING}")`],
  },
  {
    id: 'robot-screen-navigation',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    robotScreen: true,
    steps: ['[data-chip="robot"]', `[role="option"]:has-text("${WORKING}")`, '[data-popup-follow]'],
  },
  {
    id: 'robot-screen-menu',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    robotScreen: true,
    steps: [{ longPress: FAULTED_ID }],
  },
  { id: 'analysis', group: 'other', path: '/analysis', fleet: true },
  { id: 'analysis-held', group: 'other', path: '/analysis', fleet: true, heldDays: 10 },
  { id: 'solutions', group: 'solution', path: '/solutions', select: { name: SEED.solution } },
  // Read-only: the live floor as an operator opens it.
  { id: 'layout-editor', group: 'solution', path: async (page) => `/solutions/${await solutionId(page, EDIT_SOLUTION, 'live')}/layout` },
  // Editing: a draft of the same floor, on the properties tab with nothing picked (the layout card).
  {
    id: 'layout-editor-edit',
    group: 'solution',
    path: async (page) => `/solutions/${await draftId(page)}/layout`,
    steps: ['[data-testid="editor-panel-tabs"] button:has-text("속성")'],
  },
  // The same draft's site options as a form being edited.
  {
    id: 'solution-policies',
    group: 'solution',
    path: async (page) => `/solutions/${await draftId(page)}`,
    steps: ['role=tab[name="정책"]', '[data-testid="detail-edit"]'],
  },
  { id: 'sim-orders', group: 'simulation', path: '/simulation/orders', orderSim: true },
  { id: 'organizations', group: 'master', path: '/master/organizations', select: { name: SEED.organization } },
  { id: 'organizations-add', group: 'master', path: '/master/organizations', press: 'role=button[name="추가"]' },
  { id: 'users', group: 'master', path: '/master/users', select: { name: SEED.user } },
  { id: 'users-add', group: 'master', path: '/master/users', press: 'role=button[name="추가"]' },
  { id: 'robots', group: 'master', path: '/master/robots', select: { name: SEED.robotModel } },
  { id: 'robots-add', group: 'master', path: '/master/robots', press: 'role=button[name="추가"]' },
  { id: 'equipments', group: 'master', path: '/master/equipments', select: { name: '충전기', generic: true } },
  { id: 'equipments-add', group: 'master', path: '/master/equipments', press: 'role=button[name="추가"]' },
  { id: 'payloads', group: 'master', path: '/master/payloads', select: { name: SEED.payload } },
  { id: 'payload-tags', group: 'master', path: '/master/payload-tags' },
  { id: 'protocols', group: 'master', path: '/master/protocols', select: { name: SHOT_PROTOCOL } },
  { id: 'work-instructions', group: 'master', path: '/master/work-instructions', select: { name: SEED.workInstruction } },
  { id: 'job-templates', group: 'master', path: '/master/job-templates', select: { name: SEED.jobTemplate } },
  { id: 'backgrounds', group: 'master', path: '/master/backgrounds', select: { name: SEED.map } },
  { id: 'background-editor', group: 'master', path: async (page) => `/master/backgrounds/${await mapId(page)}/editor` },
  { id: 'sw-packages', group: 'master', path: '/master/sw-packages' },
  { id: 'settings', group: 'other', path: '/settings' },
  { id: 'login', group: 'other', path: '/login', anonymous: true },
];

/** Gives the page a moment after the network goes quiet; fonts and the map draw after data. */
async function settle(page: Page): Promise<void> {
  await page.waitForLoadState('networkidle', { timeout: 15_000 }).catch(() => undefined);
  await page.waitForTimeout(700);
}

for (const shot of SHOTS) {
  for (const theme of THEMES) {
    test(`${shot.id} (${theme})`, async ({ browser, page: signedIn }) => {
      // A context made inside a test inherits the project's stored login; an empty storage state
      // is what signs it out, so /login does not redirect to the fleet view.
      const context = shot.anonymous
        ? await browser.newContext({ viewport: { width: 1440, height: 900 }, storageState: { cookies: [], origins: [] } })
        : shot.robotScreen
          ? await browser.newContext({
              viewport: ROBOT_SCREEN,
              hasTouch: true,
              storageState: test.info().project.use.storageState,
            })
          : null;
      const page = context ? await context.newPage() : signedIn;
      const misses: string[] = [];
      await page.addInitScript((mode) => localStorage.setItem('probe.themeMode', mode), theme);
      if (shot.orderSim) await stubOrderSim(page);
      if (shot.standby) await mockStandbyFleet(page, shot.standby);
      if (shot.fleet) {
        if (shot.kinds) await ensureKindRobots(page);
        await mockFleet(page, shot.kinds ? KIND_ROBOTS : (SITE ?? undefined));
        if (shot.heldDays) await mockEndingsHeldFor(page, shot.heldDays);
        if (shot.driveLimits) await mockDriveLimits(page);
        if (SITE) {
          const site = await siteOnMockFleet(page);
          await page.addInitScript(([key, id]) => localStorage.setItem(key, id), [PICKED_LIVE_KEY, site] as const);
        }
      }

      const path = typeof shot.path === 'string' ? shot.path : await shot.path(page);
      await page.goto(path);
      await settle(page);

      if (shot.select) {
        const row = shot.select.generic ? genericRowByName(page, shot.select.name) : rowByName(page, shot.select.name);
        await row
          .first()
          .click({ timeout: 5_000 })
          .catch(() => misses.push(`row ${shot.select!.name}`));
        await settle(page);
      }
      for (const step of shot.steps ?? (shot.press ? [shot.press] : [])) {
        if (typeof step !== 'string') {
          if ('zoomBeside' in step) {
            await zoomBeside(page, step.zoomBeside).catch(() => misses.push(`zoom beside ${step.zoomBeside}`));
          } else {
            await longPressRobot(page, step.longPress).catch(() => misses.push(`long press ${step.longPress}`));
          }
          await settle(page);
          continue;
        }
        await page
          .locator(step)
          .first()
          .click({ timeout: 5_000 })
          .catch(() => misses.push(`button ${step}`));
        await settle(page);
      }

      await page.screenshot({ path: join(OUT, `${shot.id}-${theme}.png`) });
      const axe = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
      // The elements too, so a count can be traced to what to fix without running axe again.
      const violations = axe.violations.map((v) => ({
        id: v.id,
        impact: v.impact,
        nodes: v.nodes.length,
        targets: v.nodes.map((n) => ({ target: n.target.join(' '), summary: n.failureSummary ?? '' })),
      }));
      writeFileSync(
        join(OUT, `${shot.id}-${theme}.json`),
        JSON.stringify({ id: shot.id, group: shot.group, theme, path, misses, violations }, null, 2),
      );
      await context?.close();
    });
  }
}
