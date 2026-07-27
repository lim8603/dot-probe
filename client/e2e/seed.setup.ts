import { expect, request as playwrightRequest, test as setup } from '@playwright/test';
import { apiToken } from './helpers';
import { DEMO, SEED } from './seed-data';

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
    contact: '02-0000-0000',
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
    manufacturer: `${DEMO}Probe Robotics`,
    robot_type: 'AMR',
  });
  await ensure(api, token, 'robot-instances', 'serial_number', SEED.robotSerial, {
    model_id: modelId,
    serial_number: SEED.robotSerial,
    organization_id: organizationId,
  });

  await ensure(api, token, 'equipments', 'name', SEED.equipment, {
    name: SEED.equipment,
    equipment_type: 'Charger',
    organization_id: organizationId,
    properties: {
      rated_power_kw: 7.4,
      supported_voltage_v: 48,
      connector_type: 'PinContact',
      auto_docking: true,
    },
  });

  await ensure(api, token, 'maps', 'name', SEED.map, {
    name: SEED.map,
    organization_id: organizationId,
  });

  await ensure(api, token, 'job-templates', 'name', SEED.jobTemplate, {
    name: SEED.jobTemplate,
    description: '입고 구역에서 보관 구역으로 이송',
    organization_id: organizationId,
  });

  const payloadId = await ensure(api, token, 'payloads', 'name', SEED.payload, {
    name: SEED.payload,
    material: 'Plastic',
    weight_kg: 25,
    instance_tracking: true,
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
