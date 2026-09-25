import { createPrivateKey, sign as edSign } from 'node:crypto';
import { expect, type APIRequestContext } from '@playwright/test';

import { DEVELOPER_PASS, DEVELOPER_USER, apiTokenAs } from './helpers';

/**
 * Shared seed that creates software series and releases through the API.
 *
 * Uses the Developer account: registering and removing series and releases is Developer-only
 * (`require_package_register` on the server) and admin gets 403. So specs that inherit the
 * admin storageState still call this seed with a different token. A spec that also drives
 * the screen as Developer signs in from an empty session with
 * `loginAs(page, DEVELOPER_USER, …)`. See ADR-046.
 *
 * The private key below is a test-only fixture (not a secret, unrelated to production keys).
 * Release upload passes only when the server's `OTA_PUBLIC_KEY` is its pair:
 *
 *   OTA_PUBLIC_KEY=032fcd2723f63c50d7d2838bdfb7030369b4832952e802d6b3e9c02d7e49a5d4
 *
 * With another key the upload returns 422, so assertions that need a release check
 * `serverUsesFixtureKey` first.
 */
const FIXTURE_PRIVATE_KEY = createPrivateKey({
  key: Buffer.from('MC4CAQAwBQYDK2VwBCIEIHkqwQrp+ywZw1VNr1e/efHPkKCSXToZQFhRiubr/Sty', 'base64'),
  format: 'der',
  type: 'pkcs8',
});

/** Signs with the fixture key, for the upload's `signature` field. */
export function signHex(data: Buffer): string {
  return edSign(null, data, FIXTURE_PRIVATE_KEY).toString('hex');
}

/** API token of the bootstrap Developer, or `null` on a DB without that account. */
export function developerToken(request: APIRequestContext): Promise<string | null> {
  return apiTokenAs(request, DEVELOPER_USER, DEVELOPER_PASS);
}

async function developerAuth(request: APIRequestContext) {
  const token = await developerToken(request);
  expect(token, 'developer API login').not.toBeNull();
  return { headers: { Authorization: `Bearer ${token!}` } };
}

/** Creates a series and returns its id; releases live only under a series. */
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
 * Uploads one OS build under a series and returns the release id.
 *
 * The upload is multipart, and the server re-reads the stored file to recheck the hash and
 * the Ed25519 signature (BR-SOL-04), so the bytes and the signature must come from the same
 * value.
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
  // The response is the release row with `artifacts` flattened in (`SwReleaseDetail` uses serde flatten).
  return ((await res.json()) as { id: string }).id;
}

/** Removes a whole series with its releases and builds; the force-delete API covers all three levels. */
export async function dropSeries(request: APIRequestContext, id: string): Promise<void> {
  await request.delete(`/api/v1/test-support/sw-packages/${id}`, await developerAuth(request));
}

/** Whether the server runs with the fixture key; tells by a probe upload that it removes right away. */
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
