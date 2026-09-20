import { createPrivateKey, sign as edSign } from 'node:crypto';
import { expect, type APIRequestContext } from '@playwright/test';

import { DEVELOPER_PASS, DEVELOPER_USER, apiTokenAs } from './helpers';

/**
 * 소프트웨어 계열 · 릴리즈를 API 로 세우는 공용 시드 (`background.ts` 와 같은 자리).
 *
 * **Developer 자리를 탄다.** 계열 · 릴리즈의 등록과 회수는 Developer 전용이고
 * (ADR-046 §3-1 · `solution:package:register`) admin 은 403 이다. 그래서 admin
 * storageState 를 물려받은 spec 도 **이 시드만은 다른 토큰으로** 부른다 — 화면
 * 조작까지 Developer 로 하고 싶은 spec 은 `loginAs(page, DEVELOPER_USER, …)` 로
 * 빈 세션에서 들어간다(`sw-packages.spec.ts`).
 *
 * 아래 개인키는 **테스트 전용 픽스처**이고(비밀 아님 — 운영 키와 무관) 서버의
 * `OTA_PUBLIC_KEY` 와 쌍이어야 릴리즈 업로드가 통과한다:
 *
 *   OTA_PUBLIC_KEY=032fcd2723f63c50d7d2838bdfb7030369b4832952e802d6b3e9c02d7e49a5d4
 *
 * 다른 키로 떠 있으면 업로드가 422 이므로, 릴리즈가 **필요한** 단언은
 * [`serverUsesFixtureKey`] 로 먼저 가른다.
 */
const FIXTURE_PRIVATE_KEY = createPrivateKey({
  key: Buffer.from('MC4CAQAwBQYDK2VwBCIEIHkqwQrp+ywZw1VNr1e/efHPkKCSXToZQFhRiubr/Sty', 'base64'),
  format: 'der',
  type: 'pkcs8',
});

/** 픽스처 키로 서명한다 — 업로드의 `signature` 칸. */
export function signHex(data: Buffer): string {
  return edSign(null, data, FIXTURE_PRIVATE_KEY).toString('hex');
}

/** 부트스트랩 Developer 의 API 토큰 — 그 자리가 없는 DB 면 `null`. */
export function developerToken(request: APIRequestContext): Promise<string | null> {
  return apiTokenAs(request, DEVELOPER_USER, DEVELOPER_PASS);
}

async function developerAuth(request: APIRequestContext) {
  const token = await developerToken(request);
  expect(token, 'developer API login').not.toBeNull();
  return { headers: { Authorization: `Bearer ${token!}` } };
}

/** 계열 하나를 세우고 그 id 를 돌려준다 — 릴리즈는 계열 아래에만 산다. */
export async function createSeries(
  request: APIRequestContext,
  name: string,
  organizationId?: string,
): Promise<string> {
  const res = await request.post('/api/v1/sw-packages', {
    ...(await developerAuth(request)),
    data: {
      name,
      target_device_type: 'server',
      ...(organizationId ? { manufacturer_id: organizationId } : {}),
    },
  });
  expect(res.status(), await res.text()).toBe(201);
  return ((await res.json()) as { id: string }).id;
}

/**
 * 계열 아래에 OS 빌드 하나를 올리고 그 릴리즈 id 를 돌려준다.
 *
 * 업로드는 multipart 이고 서버가 저장한 파일을 **다시 읽어** 해시와 Ed25519
 * 서명을 재확인한다(BR-SOL-04). 그래서 바이트와 서명이 같은 값에서 나와야 한다.
 */
export async function createRelease(
  request: APIRequestContext,
  seriesId: string,
  version: string,
): Promise<string> {
  const bytes = Buffer.from(`e2e release payload ${seriesId} ${version}`);
  const res = await request.post('/api/v1/sw-releases', {
    ...(await developerAuth(request)),
    multipart: {
      package_id: seriesId,
      version,
      os: 'linux',
      signature: signHex(bytes),
      file: { name: 'release.bin', mimeType: 'application/octet-stream', buffer: bytes },
    },
  });
  expect(res.status(), await res.text()).toBe(201);
  // 응답은 릴리즈 행 + `artifacts` 가 **평평하게** 붙는다(`SwReleaseDetail` = serde flatten).
  return ((await res.json()) as { id: string }).id;
}

/** 계열을 통째로 회수한다(릴리즈 · 빌드 동반) — 강제 삭제 API 가 세 단을 함께 든다. */
export async function dropSeries(request: APIRequestContext, id: string): Promise<void> {
  await request.delete(`/api/v1/test-support/sw-packages/${id}`, await developerAuth(request));
}

/** 서버가 픽스처 키로 떠 있는가 — 프로브 업로드로 판별하고 그 자리에서 치운다. */
export async function serverUsesFixtureKey(request: APIRequestContext): Promise<boolean> {
  const bytes = Buffer.from('probe-key-probe');
  const seriesId = await createSeries(request, 'e2e-key-probe');
  try {
    const res = await request.post('/api/v1/sw-releases', {
      ...(await developerAuth(request)),
      multipart: {
        package_id: seriesId,
        version: '0.0.0',
        os: 'linux',
        signature: signHex(bytes),
        file: { name: 'probe.bin', mimeType: 'application/octet-stream', buffer: bytes },
      },
    });
    return res.ok();
  } finally {
    await dropSeries(request, seriesId);
  }
}
