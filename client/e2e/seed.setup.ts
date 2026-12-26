import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, request as playwrightRequest, test as setup } from '@playwright/test';
import { apiToken, E2E_BASE_URL, FLEET_WS_URL, standInFleetInstall } from './helpers';
import { DEMO_BACKGROUND_DXF, DEMO_WORLD_IR, SEED, SIM_SERIALS } from './seed-data';

/**
 * Fixed demo seed.
 *
 * Read specs and manual browser checks used to stand on dev data that happened to be there.
 * `master-layout.spec.ts` picks the first grid row in each view, and it passed only because
 * hand-made rows existed in one dev DB; one empty view or a fresh DB would break it quietly.
 * Manual browser checks find defects only when there is always something to look at.
 *
 * Names and the prefix rule live in `seed-data.ts` (test files cannot import one another).
 *
 * Idempotent: looks up by name first and creates only when missing. Existing rows are left
 * alone; updating them would undo on every run whatever a person changed on that row.
 *
 * To seed for browsing only: `npm run e2e:seed`.
 */

/** The list filter is `ILIKE '%v%'`, so an exact-match re-filter is required. */
async function findId(
  api: Awaited<ReturnType<typeof playwrightRequest.newContext>>,
  token: string,
  path: string,
  field: string,
  value: string,
): Promise<string | null> {
  const params = new URLSearchParams({
    page: '0',
    page_size: '100',
    [`filter[${field}]`]: value,
  });
  const res = await api.get(`/api/v1/${path}?${params.toString()}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!res.ok()) return null;
  const body = (await res.json()) as { items?: Array<Record<string, unknown>> };
  for (const item of body.items ?? []) {
    if (item[field] === value && typeof item.id === 'string') return item.id;
  }
  return null;
}

/** Creates the row when missing and leaves an existing one alone; always returns the id. */
async function ensure(
  api: Awaited<ReturnType<typeof playwrightRequest.newContext>>,
  token: string,
  path: string,
  field: string,
  value: string,
  body: Record<string, unknown>,
): Promise<string> {
  const existing = await findId(api, token, path, field, value);
  if (existing) return existing;

  const res = await api.post(`/api/v1/${path}`, {
    headers: { Authorization: `Bearer ${token}` },
    data: body,
  });
  expect(res.ok(), `seed ${path} "${value}" (${res.status()}): ${await res.text()}`).toBeTruthy();
  const created = (await res.json()) as { id: string };
  return created.id;
}

/**
 * Gives a seed robot model made before it had deviation limits its limits, so a database
 * seeded earlier still promotes. The update replaces the whole row, so the rest goes back as it was.
 */
async function ensureDeviationLimits(
  api: Awaited<ReturnType<typeof playwrightRequest.newContext>>,
  token: string,
  modelId: string,
) {
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await api.get(`/api/v1/robot-models/${modelId}`, auth);
  expect(res.ok(), `read seed robot model (${res.status()})`).toBeTruthy();
  const model = (await res.json()) as Record<string, unknown>;
  if (model.path_deviation_mm != null && model.heading_deviation_deg != null) return;
  const put = await api.put(`/api/v1/robot-models/${modelId}`, {
    ...auth,
    data: { ...model, path_deviation_mm: 500, heading_deviation_deg: 45 },
  });
  expect(put.ok(), `give the seed robot model deviation limits (${put.status()}): ${await put.text()}`).toBeTruthy();
}

/** Prefix every stand-in fleet install's host name carries. */
const STAND_IN_PREFIX = 'e2e-stand-in-';

type InstallRow = Record<string, unknown> & { id: string; host_name: string; console_url?: string | null };

/**
 * Points every fleet install the e2e database can open a console to at the e2e fleet address
 * (`FLEET_WS_URL`): the stand-in installs, and any install a solution names as its fleet or its
 * backup.
 *
 * The console opens a link to the fleet of every live solution, at its install's console
 * address. An install registered while that address was another one (the stack's fleet on
 * 8081) keeps it, and so does one with no console address, which the server turns into its host at
 * the stack's console port; a site loaded for the album or a bench can bring such an install with
 * it. The seed leaves an existing solution alone, and a spec re-registers only the installs it
 * uses. Left alone, such a row sends every console the suite and the album open to whatever fleet
 * runs at the old address, with a token it refuses, and that refusal starts a token refresh in the
 * middle of a spec. This runs on every seed, ahead of everything else.
 *
 * A stand-in install is registered again under its host name, which moves its service address too, to
 * the port this server's stand-in for that host listens on. A running solution left at the port of an
 * earlier server would have every master-data save try it, and wait on whatever program holds that port
 * now. Of any other install only the console address moves; the row goes back as it was otherwise, and a
 * missing `service_url` would clear it.
 */
async function repointFleets(api: Awaited<ReturnType<typeof playwrightRequest.newContext>>, token: string) {
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const pageSize = 100;
  const stale = new Map<string, InstallRow>();
  for (let page = 0; ; page += 1) {
    const params = new URLSearchParams({
      page: String(page),
      page_size: String(pageSize),
      'filter[host_name]': STAND_IN_PREFIX,
    });
    const res = await api.get(`/api/v1/sw-instances?${params.toString()}`, auth);
    expect(res.ok(), `list stand-in fleet installs (${res.status()}): ${await res.text()}`).toBeTruthy();
    const items = ((await res.json()) as { items?: InstallRow[] }).items ?? [];
    for (const item of items) {
      if (item.host_name.startsWith(STAND_IN_PREFIX)) stale.set(item.id, item);
    }
    if (items.length < pageSize) break;
  }
  const named = new Set<string>();
  for (let page = 0; ; page += 1) {
    const params = new URLSearchParams({ page: String(page), page_size: String(pageSize) });
    const res = await api.get(`/api/v1/solutions?${params.toString()}`, auth);
    expect(res.ok(), `list solutions (${res.status()}): ${await res.text()}`).toBeTruthy();
    const items =
      ((await res.json()) as {
        items?: Array<{ fleet_sw_instance_id?: string | null; fleet_backup_sw_instance_id?: string | null }>;
      }).items ?? [];
    for (const item of items) {
      for (const id of [item.fleet_sw_instance_id, item.fleet_backup_sw_instance_id]) if (id) named.add(id);
    }
    if (items.length < pageSize) break;
  }
  for (const id of named) {
    if (stale.has(id)) continue;
    const res = await api.get(`/api/v1/sw-instances/${id}`, auth);
    expect(res.ok(), `read fleet install ${id} (${res.status()}): ${await res.text()}`).toBeTruthy();
    const row = (await res.json()) as InstallRow;
    if (row.console_url !== FLEET_WS_URL) stale.set(id, row);
  }
  for (const row of stale.values()) {
    if (row.host_name.startsWith(STAND_IN_PREFIX)) {
      await standInFleetInstall(api, auth, row.host_name);
      continue;
    }
    const put = await api.put(`/api/v1/sw-instances/${row.id}`, { ...auth, data: { ...row, console_url: FLEET_WS_URL } });
    expect(put.ok(), `repoint ${String(row.host_name)} (${put.status()}): ${await put.text()}`).toBeTruthy();
  }
}

setup('fixed demo seed gives every master view something to show', async () => {
  const api = await playwrightRequest.newContext({ baseURL: E2E_BASE_URL });
  const token = await apiToken(api);
  await repointFleets(api, token);

  const organizationId = await ensure(api, token, 'organizations', 'name', SEED.organization, {
    name: SEED.organization,
    code: SEED.organizationCode,
    location: '서울 본사',
  });

  // Users are soft-deleted (BR-SOL-05), so a username stays taken forever; looking up first
  // is mandatory here, not just idempotence.
  await ensure(api, token, 'users', 'username', SEED.user, {
    username: SEED.user,
    password: 'demo-pw-12345',
    role: 'Operator',
    organization_id: organizationId,
  });

  const modelId = await ensure(api, token, 'robot-models', 'name', SEED.robotModel, {
    name: SEED.robotModel,
    // The manufacturer is an organization reference; the seed organization doubles as the manufacturer.
    manufacturer_id: organizationId,
    // Dimensions and drive let the promotion gate's geometry checks actually run instead of reporting not run.
    width_mm: 600,
    depth_mm: 900,
    drive: 'differential',
    // One payload slot, so `payload_handling_covered` can check that the model carries the declared payload.
    payload_slots: { rows: 1, cols: 1, levels: 1, cells: [{ id: 'A1', row: 0, col: 0, level: 0 }] },
    // Battery cycle, which `battery_swap_enough` estimates from once a swap station is placed. The demo charges instead.
    runtime_min: 480,
    charge_time_min: 120,
    // Path deviation limits, without which `deviation_limits_set` refuses to promote a driving model.
    path_deviation_mm: 500,
    heading_deviation_deg: 45,
  });
  await ensureDeviationLimits(api, token, modelId);
  await ensure(api, token, 'robot-instances', 'serial_number', SEED.robotSerial, {
    model_id: modelId,
    serial_number: SEED.robotSerial,
    organization_id: organizationId,
  });
  // The demo solution's robots. Assignment uses the instance id (ADR-073).
  const simInstanceIds: string[] = [];
  for (const serial of SIM_SERIALS) {
    simInstanceIds.push(
      await ensure(api, token, 'robot-instances', 'serial_number', serial, {
        model_id: modelId,
        serial_number: serial,
        organization_id: organizationId,
      }),
    );
  }

  // Instances point at a type (ADR-062); the generic Charger type is a seeded row named after its kind.
  const chargerTypeId = await findId(api, token, 'equipment-types', 'name', 'Charger');
  expect(chargerTypeId, 'seeded generic Charger type').toBeTruthy();
  // The demo world's three chargers are three instances (A, B, C); the overlay placements point at them (ADR-062).
  const equipmentIds: string[] = [];
  for (const name of SEED.equipments) {
    equipmentIds.push(
      await ensure(api, token, 'equipments', 'name', name, {
        name,
        type_id: chargerTypeId,
        organization_id: organizationId,
        properties: {
          rated_power_kw: 7.4,
          supported_voltage_v: 48,
          connector_type: 'PinContact',
          auto_docking: true,
        },
      }),
    );
  }

  // Payload before the demo world: the seed solution declares that it carries this payload.
  const payloadId = await ensure(api, token, 'payloads', 'name', SEED.payload, {
    name: SEED.payload,
    material: 'Plastic',
    weight_kg: 25,
    instance_tracking: true,
    // Handling and dimensions let the gate actually judge whether the robot can carry it and
    // the loaded width. A quarter pallet (600 × 400) keeps the envelope within the demo AMR's
    // 600 width; a 1,000 width would push the loaded envelope past the south corridor's
    // bidirectional link (1.87 m) and the seed would not be promoted.
    handling: 'standard_single',
    length_mm: 600,
    width_mm: 400,
    height_mm: 150,
  });

  const mapId = await ensure(api, token, 'maps', 'name', SEED.map, {
    name: SEED.map,
    organization_id: organizationId,
  });
  await ensureDemoWorld(api, token, mapId, modelId, equipmentIds, simInstanceIds, payloadId);

  await ensure(api, token, 'job-templates', 'name', SEED.jobTemplate, {
    name: SEED.jobTemplate,
    description: '입고 구역에서 보관 구역으로 이송',
    organization_id: organizationId,
  });

  await ensure(api, token, 'payload-instances', 'serial_number', SEED.payloadSerial, {
    payload_id: payloadId,
    serial_number: SEED.payloadSerial,
    organization_id: organizationId,
  });

  await ensure(api, token, 'work-instructions', 'name', SEED.workInstruction, {
    name: SEED.workInstruction,
    steps: [{ step_type: 'Move', parameters: { to: 'dock-1' } }],
  });

  await api.dispose();
});

// Demo world. The seed goes as far as a running live solution with background v1 (example
// DXF), the milk-run route graph, zones, charging docks and SIM wiring; the monitoring map's
// four layers (graph, paths, occupancy, equipment) have something to show only on this stage.

type Api = Awaited<ReturnType<typeof playwrightRequest.newContext>>;

/** WorldModel IR shape of `demo-world.ir.json`; only the fields the seed reads. */
interface DemoWorldIr {
  semantic: {
    zones: Array<{ id: string; label: string; polygon: { vertices: number[][] }; tags: string[] }>;
    equipments: Array<{ id: string; label: string; equipment_type: string; pose: object }>;
    ports: Array<{ id: string; label?: string; node_id: string; level?: number }>;
  };
  navigation: { route_nodes: object[]; route_links: object[] };
}

/**
 * Converts the IR (probe-world canonical) into an overlay document (editor contract). Zones
 * and equipment differ in shape.
 *
 * Ports are carried over from the IR as is. Leaving them `[]` would have the fleet route to
 * ports the console can neither draw nor pick; keeping the demo world as one file with two
 * readers exists to prevent exactly that drift.
 *
 * Equipment points at master-data instances instead of the IR's kind string (ADR-062): the
 * i-th charger in the IR is the i-th seeded instance. The server fills name and type on GET.
 * The fleet still reads the IR file, so that side keeps its shape.
 */
function overlayFromIr(ir: DemoWorldIr, equipmentIds: string[]) {
  return {
    zones: ir.semantic.zones.map((z) => ({
      id: z.id,
      name: z.label,
      taxonomy: z.tags[0],
      polygon: z.polygon.vertices,
    })),
    nodes: ir.navigation.route_nodes,
    links: ir.navigation.route_links,
    ports: ir.semantic.ports ?? [],
    equipments: ir.semantic.equipments.map((e, i) =>
      equipmentIds[i] ? { id: e.id, equipment_id: equipmentIds[i], pose: e.pose } : e,
    ),
  };
}

/** Builds the demo world up to a running live solution; does nothing once the solution exists. */
async function ensureDemoWorld(
  api: Api,
  token: string,
  mapId: string,
  modelId: string,
  equipmentIds: string[],
  simInstanceIds: string[],
  payloadId: string,
) {
  const auth = { headers: { Authorization: `Bearer ${token}` } };

  // An existing solution means everything is done; leave it alone per the idempotence rule.
  // A live solution's definition is immutable, so a seed that repairs it could not work anyway.
  const existing = await findId(api, token, 'solutions', 'name', SEED.solution);
  if (existing) return;

  // 1) Background v1: publish the example DXF through the real pipeline only when no version
  //    exists. Mapping and scale: WALLS = structure, EQUIP-FIX = drawing, TEXT = excluded, ×1.0.
  const versions = (await (
    await api.get(`/api/v1/maps/${mapId}/versions?page=0&page_size=1`, auth)
  ).json()) as { total?: number; items?: unknown[] };
  if ((versions.items ?? []).length === 0) {
    const dxf = readFileSync(fileURLToPath(new URL(DEMO_BACKGROUND_DXF, import.meta.url)));
    const staged = (await (
      await api.post('/api/v1/map-imports', {
        ...auth,
        multipart: {
          file: { name: 'auto-assembly-60x40.dxf', mimeType: 'application/dxf', buffer: dxf },
        },
      })
    ).json()) as { import_id: string; detected_unit_scale?: number };
    // The example drawing declares metres. A prefill other than ×1.0 means the parser dropped
    // the unit: a regression in the asset or the parser, not in the seed.
    expect(staged.detected_unit_scale, 'detected_unit_scale must prefill ×1.0').toBe(1.0);

    const job = (await (
      await api.post(`/api/v1/maps/${mapId}/versions`, {
        ...auth,
        data: {
          import_id: staged.import_id,
          source_filename: 'auto-assembly-60x40.dxf',
          layer_mapping: [
            { layer: 'WALLS', semantic: 'structure' },
            { layer: 'EQUIP-FIX', semantic: 'drawing' },
            { layer: 'TEXT', semantic: 'excluded' },
          ],
          crs: { unit_scale: 1.0, origin_x: 0, origin_y: 0, y_axis_down: false },
        },
      })
    ).json()) as { id: string };
    for (let i = 0; ; i += 1) {
      const state = (await (
        await api.get(`/api/v1/maps/${mapId}/version-jobs/${job.id}`, auth)
      ).json()) as { status: string; error?: string };
      if (state.status === 'completed') break;
      expect(state.status, `background publish failed: ${state.error ?? ''}`).not.toBe('failed');
      expect(i, 'background publish did not finish within 30 s').toBeLessThan(60);
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
  }

  // 2) The checked-in IR is the overlay's source. The world pack is not built here; promotion
  //    assembles it from the pinned background version and the overlay (ADR-067).
  const ir = JSON.parse(
    readFileSync(fileURLToPath(new URL(DEMO_WORLD_IR, import.meta.url)), 'utf8'),
  ) as DemoWorldIr;

  // 3) Solution (pins the latest background version on creation, on a stand-in fleet install:
  //    a live solution needs a main one) → overlay (from the same IR) → SIM assignment →
  //    promote → start. The monitoring selector picks a solution only when lifecycle=live and
  //    it is Running.
  const fleet = await standInFleetInstall(api, auth, 'e2e-stand-in-demo');
  const solution = (await (
    await api.post('/api/v1/solutions', {
      ...auth,
      data: { name: SEED.solution, map_id: mapId, payload_ids: [payloadId], fleet_sw_instance_id: fleet },
    })
  ).json()) as { id: string };

  const overlayPut = await api.put(`/api/v1/solutions/${solution.id}/overlay`, {
    ...auth,
    data: { data: overlayFromIr(ir, equipmentIds) },
  });
  expect(overlayPut.ok(), `overlay: ${await overlayPut.text()}`).toBeTruthy();

  const assign = await api.put(`/api/v1/solutions/${solution.id}/robot-assignments`, {
    ...auth,
    data: { robot_assignments: [{ model_id: modelId, instances: simInstanceIds }] },
  });
  expect(assign.ok(), `assignments: ${await assign.text()}`).toBeTruthy();

  const promoted = (await (
    await api.post(`/api/v1/solutions/${solution.id}/promote`, { ...auth, data: {} })
  ).json()) as {
    promoted: boolean;
    gate?: { checks?: { key: string; status: string; detail?: string | null }[] };
  };
  const failed = (promoted.gate?.checks ?? [])
    .filter((c) => c.status === 'failed')
    .map((c) => `${c.key}: ${c.detail ?? ''}`)
    .join(' / ');
  expect(promoted.promoted, `promotion gate failed: ${failed}`).toBe(true);

  const started = await api.post(`/api/v1/solutions/${solution.id}/start`, auth);
  expect(started.ok(), `start: ${await started.text()}`).toBeTruthy();
}
