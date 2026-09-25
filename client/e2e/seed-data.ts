/**
 * Names of the fixed demo seed.
 *
 * `seed.setup.ts` creates rows under these names and the read specs target them. They live
 * outside the test files because Playwright refuses to let one test file import another
 * (setup files are test files too).
 *
 * No timestamps: comparing against a mockup means looking at the same screen twice. If the
 * names changed per run, the second screen would differ from the first and a person would
 * have to work out what changed every time.
 *
 * `demo-` rather than `e2e-`: the prefix decides ownership. `deploy/purge-test-data*.mjs`
 * deletes `e2e-` rows as test leftovers, and specs give what the `cleanup` fixture removes
 * the same prefix. The seed must survive, so it stays outside that rule; sharing the prefix
 * would make every cleanup destroy the seed.
 */

/** Seed ownership prefix; must not overlap the test-leftover prefix (`e2e-`). */
export const DEMO = 'demo-';

/** Seed row names, one set per master view. */
export const SEED = {
  organization: `${DEMO}조직-1센터`,
  organizationCode: `${DEMO}ORG-1`,
  user: `${DEMO}operator`,
  robotModel: `${DEMO}AMR-500`,
  robotSerial: `${DEMO}SN-0001`,
  equipment: `${DEMO}충전기-A`,
  /** The demo world's three chargers, in the order of the IR's `EQ-CH1..3`; the overlay placements point at them. */
  equipments: [`${DEMO}충전기-A`, `${DEMO}충전기-B`, `${DEMO}충전기-C`],
  map: `${DEMO}1층-레이아웃`,
  jobTemplate: `${DEMO}입고-이송`,
  payload: `${DEMO}표준-파렛트`,
  payloadSerial: `${DEMO}PL-0001`,
  workInstruction: `${DEMO}피킹-작업`,
  /** The live demo solution: pins background v1 and carries the milk-run route graph overlay. */
  solution: `${DEMO}1층-운영`,
} as const;

/**
 * Robot instance serials wired to the simulated fleet.
 *
 * The only seed without the `demo-` prefix: each serial must match, character for character,
 * the name the fleet runner gives its simulated robot (`SIM-01` / `SIM-02` in `fleet-serve`)
 * so the monitoring master-data join and the saved initial pose line up. A prefix marking
 * ownership would break that join.
 */
export const SIM_SERIALS = ['SIM-01', 'SIM-02'] as const;

/**
 * Checked-in canonical asset of the demo world (route graph, zones, charging docks). The
 * seed (overlay) and the fleet runner (`WORLD_IR_PATH`) read the same file: with two copies,
 * the paths the fleet plans and the route graph drawn on screen would drift apart silently.
 */
export const DEMO_WORLD_IR = '../../deploy/examples/demo-world.ir.json';

/** Source drawing of background v1, an example DXF the import pipeline consumes. */
export const DEMO_BACKGROUND_DXF = '../../deploy/examples/auto-assembly-60x40.dxf';
