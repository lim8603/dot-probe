import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, request as playwrightRequest, test as setup } from '@playwright/test';
import { apiToken } from './helpers';
import { DEMO_BACKGROUND_DXF, DEMO_WORLD_IR, SEED, SIM_SERIALS } from './seed-data';

/**
 * 고정 데모 시드 (#115, 이월 A9).
 *
 * **무엇을 고치는가.** 읽기 spec 과 브라우저 육안 대조가 *우연히 거기 있는*
 * 개발 데이터 위에 서 있었다. `master-layout.spec.ts` 는 여섯 뷰에서 그리드의
 * **첫 행**을 잡는데, 그게 통과한 이유는 이 머신의 개발 DB 에 손으로 만든 행이
 * 마침 있었기 때문이다 — 비어 있는 뷰가 하나 생기거나 새 DB 에서 돌리면 조용히
 * 깨진다. #110·#111·#112 가 전부 브라우저 육안으로 결함을 잡았으므로, 볼 것이
 * 항상 거기 있어야 그 방법이 성립한다.
 *
 * 이름과 접두사 규칙은 [`seed-data`] 에 있다(테스트 파일끼리는 import 할 수
 * 없어서 분리했다).
 *
 * **멱등이다.** 이름으로 먼저 조회하고 없을 때만 만든다. 이미 있으면 손대지
 * 않는다 — 갱신까지 하면 사람이 그 행을 만져 둔 상태를 시드가 매번 되돌린다.
 *
 * 브라우저로 보기만 하려면 `npm run e2e:seed`.
 */

/** 목록 필터는 `ILIKE '%v%'` 이므로 정확 일치 재필터가 필수다(#111 SW 계열과 같은 함정). */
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

/** 없으면 만들고, 있으면 그대로 둔다. 반환은 언제나 id. */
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

setup('고정 데모 시드 — 아홉 뷰가 항상 볼 것을 갖게 한다', async () => {
  const api = await playwrightRequest.newContext({ baseURL: 'http://localhost:5173' });
  const token = await apiToken(api);

  const organizationId = await ensure(api, token, 'organizations', 'name', SEED.organization, {
    name: SEED.organization,
    code: SEED.organizationCode,
    location: '서울 본사',
  });

  // 사용자는 논리삭제(BR-SOL-05)라 이름이 영구히 점유된다 — 조회로 먼저 확인하는
  // 멱등 규칙이 여기서는 선택이 아니라 필수다.
  await ensure(api, token, 'users', 'username', SEED.user, {
    username: SEED.user,
    password: 'demo-pw-12345',
    role: 'Operator',
    organization_id: organizationId,
  });

  const modelId = await ensure(api, token, 'robot-models', 'name', SEED.robotModel, {
    name: SEED.robotModel,
    // 제조사 = 조직 참조 (ADR-030 Amendment 1) — 시드 조직이 제조사 역할도 맡는다.
    manufacturer_id: organizationId,
    robot_type: 'AMR',
    // 치수와 구동방식이 있어야 승격 게이트의 기하 검사가 「미실행」이 아니라 실제로 돈다(TASK-165 S2).
    width_mm: 600,
    depth_mm: 900,
    drive: 'differential',
    // 적재 자리 하나 — 선언한 운반물을 나를 수 있어야 `payload_handling_covered` 가 돈다(TASK-165 S3).
    payload_slots: { rows: 1, cols: 1, levels: 1, cells: [{ id: 'A1', row: 0, col: 0, level: 0 }] },
    // 배터리 주기 — 교체장치가 놓이면 `battery_swap_enough` 가 어림한다(TASK-165 S4). 데모는 충전 방식.
    runtime_min: 480,
    charge_time_min: 120,
  });
  await ensure(api, token, 'robot-instances', 'serial_number', SEED.robotSerial, {
    model_id: modelId,
    serial_number: SEED.robotSerial,
    organization_id: organizationId,
  });
  // 시뮬 플릿 결선 (B11) — serial 이 fleet 런너의 시뮬 로봇 이름과 같아야 하는
  // 이유는 `seed-data.ts` 의 SIM_SERIALS 주석에 있다. 배정은 개체 **id** 로 한다(ADR-073).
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

  // 개체는 타입을 가리킨다(ADR-062) — 범용 충전기 시드 행(이름 = kind, 0039).
  const chargerTypeId = await findId(api, token, 'equipment-types', 'name', 'Charger');
  expect(chargerTypeId, 'seeded generic Charger type').toBeTruthy();
  // 데모 월드의 충전기 세 대 = 개체 세 대(A·B·C). 오버레이 배치가 이 개체를
  // 가리킨다(ADR-062 ③→②) — 시드가 두 신원을 따로 쓰던 자리를 하나로 묶었다.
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

  // 운반물은 데모 월드보다 먼저 — 시드 솔루션이 이것을 나른다고 선언한다(TASK-165 S3).
  const payloadId = await ensure(api, token, 'payloads', 'name', SEED.payload, {
    name: SEED.payload,
    material: 'Plastic',
    weight_kg: 25,
    instance_tracking: true,
    // 적재 방식과 치수가 있어야 게이트가 「나를 수 있는가」와 적재 시 폭을 실제로 판정한다.
    // 쿼터 파렛트(600 × 400) — 데모 AMR(600 폭)에 실려도 봉투가 안 넓어진다. 1,000 폭을 주면
    // 적재 봉투가 남 회랑의 양방향 링크(1.87 m)에 걸려 시드가 승격되지 않는다(#210 실측).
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

// ── 데모 월드 (B11 슬라이스 1) ────────────────────────────────────────────
// 배경 v1(예제 DXF) + 밀크런 라우트 그래프 + 영역 + 충전 도크 + SIM 결선을 가진
// **가동 중 라이브 솔루션**까지가 시드다 — 관제 맵의 네 표현(그래프·경로·점유·
// 설비)은 이 무대가 있어야 볼 것이 생긴다.

type Api = Awaited<ReturnType<typeof playwrightRequest.newContext>>;

/** `demo-world.ir.json` 의 WorldModel IR 형태 — 시드가 소비하는 필드만. */
interface DemoWorldIr {
  semantic: {
    zones: Array<{ id: string; label: string; polygon: { vertices: number[][] }; tags: string[] }>;
    equipments: Array<{ id: string; label: string; equipment_type: string; pose: object }>;
    ports: Array<{ id: string; label?: string; node_id: string; level?: number }>;
  };
  navigation: { route_nodes: object[]; route_links: object[] };
}

/**
 * IR(probe-world 캐노니컬) → 오버레이 문서(편집기 계약). 형태 차이는 영역과 설비다.
 *
 * 포트는 **IR 에서 그대로 나른다.** 여기서 `[]` 로 비워 두면 플릿은 포트로
 * 라우팅하는데 콘솔은 그 포트를 그리지도 고르지도 못한다 — 데모 월드를 한 파일
 * 두 소비자로 둔 이유가 정확히 그 드리프트를 막는 것이다(#132).
 *
 * 설비는 IR 의 종류 문자열 대신 **기준정보 개체를 가리킨다**(ADR-062 ③→②) — IR 의
 * i 번째 충전기가 시드 개체 i 번째다. 이름·타입은 서버가 GET 에서 채운다.
 * (플릿은 여전히 IR 파일을 읽으므로 그쪽 모양은 그대로다.)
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

  // 솔루션이 이미 있으면 전부 끝난 상태다 — 멱등 규칙대로 손대지 않는다.
  // (라이브는 정의 불변이라 "고쳐 주는" 시드는 애초에 성립하지 않는다.)
  const existing = await findId(api, token, 'solutions', 'name', SEED.solution);
  if (existing) return;

  // 1) 배경 v1 — 버전이 하나도 없을 때만 예제 DXF 를 실파이프라인으로 발행한다.
  //    매핑·스케일은 #117 승인값(WALLS=벽 / EQUIP-FIX=도면 / TEXT=제외, ×1.0).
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
    // 예제 도면은 m 단위를 선언한다 — 프리필이 ×1.0 이 아니면 파서가 단위를
    // 떨어뜨린 것이므로(#117 R12 함정) 시드가 아니라 자산·파서 쪽 회귀다.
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
      expect(state.status, `배경 발행 실패: ${state.error ?? ''}`).not.toBe('failed');
      expect(i, '배경 발행이 30초 안에 끝나지 않았다').toBeLessThan(60);
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
  }

  // 2) 체크인된 IR — 오버레이의 재료다. 월드팩은 더 이상 여기서 만들지 않는다:
  //    승격이 핀된 배경 버전 + 오버레이에서 조립한다(ADR-067).
  const ir = JSON.parse(
    readFileSync(fileURLToPath(new URL(DEMO_WORLD_IR, import.meta.url)), 'utf8'),
  ) as DemoWorldIr;

  // 3) 솔루션(생성 시 최신 배경 버전을 핀) → 오버레이(같은 IR 유래) → SIM 배정 → 승격 → 실행.
  //    관제 셀렉터는 lifecycle=live **그리고** Running 일 때만 잡는다.
  const solution = (await (
    await api.post('/api/v1/solutions', {
      ...auth,
      data: { name: SEED.solution, map_id: mapId, payload_ids: [payloadId] },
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
  expect(promoted.promoted, `승격 게이트 실패: ${failed}`).toBe(true);

  const started = await api.post(`/api/v1/solutions/${solution.id}/start`, auth);
  expect(started.ok(), `start: ${await started.text()}`).toBeTruthy();
}
