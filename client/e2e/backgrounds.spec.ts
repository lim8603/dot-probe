import { fileURLToPath } from 'node:url';
import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * 배경(Map) Pattern A 얇은 카탈로그 실서버 E2E (TASK-137 후속 잔여).
 * 전제/헬퍼 = ./helpers.ts, 뒷정리 = ./fixtures.ts (#113).
 *
 * 커버 흐름: 이연 안내 배너 확인 → 명칭 필수 검증 → 생성(명칭·소스 종류) → 행
 * 등장 → 편집(명칭 변경) → API 로 값 결속 확인 → 삭제 → 행 소멸.
 *
 * 두 번째 스펙 = **배경 임포트 위저드**(ADR-028, TASK-059B 스트림 B): 4단계를
 * 실제로 통과해 배경 버전을 발행하고, 계보와 타일이 실제로 생겼는지 확인한다.
 *
 * 데이터소스 = `/maps` · `/map-imports` · `/maps/{id}/versions` (ADR-024 명명).
 */

test('배경 CRUD — 배너 + 필수 검증 + 생성/편집/삭제 + 값 결속', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-bg';
  const renamed = `${name}-renamed`;
  cleanup.track('maps', name);
  cleanup.track('maps', renamed);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();
  await page.goto('/master/backgrounds');
  await expect(page.getByRole('heading', { name: '배경', exact: true })).toBeVisible();

  // ── 안내 배너 (DXF·PNG 는 지원, PDF 만 이연 — #108 D2) ────────────────────
  await expect(page.getByText('PDF 임포트는 준비 중입니다', { exact: false })).toBeVisible();

  const dialog = page.getByRole('dialog');

  // ── 명칭 필수 검증 ────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('배경 추가')).toBeVisible();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();

  // ── 생성 (명칭·소스 종류) ─────────────────────────────────────────────────
  await dialog.getByLabel('명칭').fill(name);
  await dialog.getByLabel('소스 종류').fill('DXF');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();

  // ── 편집 (명칭 변경) ──────────────────────────────────────────────────────
  await rowByName(page, name).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('배경 편집')).toBeVisible();
  await dialog.getByLabel('명칭').fill(renamed);
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(renamed);
  await expect(rowByName(page, renamed)).toBeVisible();

  // ── API 확인: 값이 그대로 결속됐다 ────────────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/maps?filter[name]=${encodeURIComponent(renamed)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{ id: string; name: string; cad_source_type: string }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0]).toMatchObject({ name: renamed, cad_source_type: 'DXF' });

  // ── 선택 시 계보 패널 2종 노출 (아직 발행분 없음) ─────────────────────────
  await rowByName(page, renamed).getByRole('gridcell', { name: renamed, exact: true }).click();
  await expect(page.getByRole('heading', { name: '발행 배경 버전', exact: true })).toBeVisible();
  await expect(page.getByText('발행된 배경 버전이 없습니다', { exact: false })).toBeVisible();
  await expect(page.getByRole('heading', { name: '월드팩 계보', exact: true })).toBeVisible();

  // ── 정리: 삭제 ────────────────────────────────────────────────────────────
  await rowByName(page, renamed).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, renamed)).toHaveCount(0);
});

test('배경 임포트 위저드 — DXF 업로드 → 레이어 매핑 → 좌표계 → 발행', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-import';
  // 임포트는 배경 버전 + 타일 자산까지 만든다 — 강제 삭제가 디스크 자산도 회수한다.
  cleanup.track('maps', name);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();
  const fixture = fileURLToPath(new URL('fixtures/site-plan.dxf', import.meta.url));

  await page.goto('/master/backgrounds');
  const dialog = page.getByRole('dialog');

  // ── ① 업로드 ──────────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '임포트' }).click();
  // DialogTitle(h2)이 제목 Typography(h6)를 감싸 같은 이름이 2개 잡힌다 — exact 로 고른다.
  await expect(dialog.getByRole('heading', { name: '배경 임포트', exact: true })).toBeVisible();
  await dialog.getByLabel('배경 이름').fill(name);
  // 파일 선택 input 은 숨겨져 있다 — 드롭존 대신 input 에 직접 넣는다.
  await dialog.locator('input[type="file"]').setInputFiles(fixture);

  // 스테이징 응답이 도착하면 파일 카드로 바뀌고, 헤더의 단위(mm)가 읽힌다.
  await expect(dialog.getByText('site-plan.dxf')).toBeVisible();
  await expect(dialog.getByText('레이어 2개', { exact: false })).toBeVisible();
  await dialog.getByRole('button', { name: '다음' }).click();

  // ── ② 레이어 매핑 ────────────────────────────────────────────────────────
  const wallsRow = dialog.getByRole('row').filter({ hasText: 'WALLS' });
  await expect(wallsRow).toBeVisible();
  // 미리보기는 발행과 같은 래스터라이저가 그린 실제 도면이다.
  await expect(dialog.getByRole('img', { name: '도면 미리보기' })).toBeVisible();
  // 미매핑 기본값은 '도면' — 벽으로 조용히 승격되지 않는다(ADR-028 §5).
  await expect(dialog.getByText('벽·구조물 0', { exact: false })).toBeVisible();
  await wallsRow.getByRole('combobox').click();
  await page.getByRole('option', { name: '벽·구조물' }).click();
  await expect(dialog.getByText('벽·구조물 1', { exact: false })).toBeVisible();
  await dialog.getByRole('button', { name: '다음' }).click();

  // ── ③ 좌표계 ─────────────────────────────────────────────────────────────
  // $INSUNITS=4(mm) 를 읽어 스케일이 프리필된다 → 10 m × 6 m 예상 범위.
  await expect(dialog.getByText('폭 10.0 m × 높이 6.0 m')).toBeVisible();
  await dialog.getByRole('button', { name: '임포트 시작' }).click();

  // ── ④ 생성 ───────────────────────────────────────────────────────────────
  // 발행은 202 + 작업 리소스이고 위저드가 그것을 폴링한다(ADR-028 §7) — 체크리스트
  // 마지막 항목까지 서버 단계로 채워져야 완료다.
  await expect(dialog.getByText('배경 버전이 생성되었습니다')).toBeVisible({ timeout: 30_000 });
  await expect(dialog.getByText('자산 기록·버전 등록')).toBeVisible();
  await expect(dialog.getByText('v1 @', { exact: false })).toBeVisible();
  // 결과 카드 3칸 — extent 는 발행된 값(서버 산출)이다.
  await expect(dialog.getByText('폭 10.0 m × 높이 6.0 m')).toBeVisible();
  await expect(dialog.getByText('z0 – z', { exact: false })).toBeVisible();
  // 헤더의 X(aria-label 닫기)와 하단 버튼이 같은 접근성 이름을 갖는다 — 하단 것.
  await dialog.getByRole('button', { name: '닫기' }).last().click();
  await expect(dialog).toBeHidden();

  // ── 계보에 발행 버전이 올라온다 ───────────────────────────────────────────
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  await expect(page.getByRole('heading', { name: '발행 배경 버전', exact: true })).toBeVisible();
  await expect(page.getByRole('cell', { name: 'v1' })).toBeVisible();

  // ── 타일이 실제로 서빙된다 (z0 = 현장 전체 1장) ───────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const maps = (await (
    await request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(name)}`, auth)
  ).json()) as { items: Array<{ id: string; cad_source_type: string }> };
  expect(maps.items.length).toBe(1);
  // 카탈로그 행이 발행을 반영한다.
  expect(maps.items[0].cad_source_type).toBe('DXF');
  const mapId = maps.items[0].id;

  const versions = (await (
    await request.get(`/api/v1/maps/${mapId}/versions`, auth)
  ).json()) as { items: Array<{ id: string; tile_count: number }> };
  expect(versions.items.length).toBe(1);
  expect(versions.items[0].tile_count).toBeGreaterThan(0);

  const tile = await request.get(
    `/api/v1/maps/${mapId}/versions/${versions.items[0].id}/tiles/0/0/0`,
    auth,
  );
  expect(tile.ok()).toBeTruthy();
  expect(tile.headers()['content-type']).toBe('image/png');

  // ── 정리 ─────────────────────────────────────────────────────────────────
  await request.delete(`/api/v1/maps/${mapId}`, auth);
});

test('배경 임포트 위저드 — PNG 는 매핑 단계를 건너뛰고 축척으로 발행한다', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-raster';
  cleanup.track('maps', name);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();
  const fixture = fileURLToPath(new URL('fixtures/site-plan.png', import.meta.url));

  await page.goto('/master/backgrounds');
  const dialog = page.getByRole('dialog');

  await page.getByRole('button', { name: '임포트' }).click();
  await dialog.getByLabel('배경 이름').fill(name);
  await dialog.locator('input[type="file"]').setInputFiles(fixture);
  await expect(dialog.getByText('site-plan.png')).toBeVisible();
  // 래스터에는 분류할 레이어가 없다 — 그 사실이 매핑 단계를 지운다.
  await expect(dialog.getByText('레이어 0개', { exact: false })).toBeVisible();

  // ① 업로드 → 곧바로 ③ 좌표계. 매핑 단계 자체가 스테퍼에 없다.
  await expect(dialog.getByText('레이어 매핑')).toBeHidden();
  await dialog.getByRole('button', { name: '다음' }).click();
  await expect(dialog.getByText('이미지 배경은 레이어가 없어', { exact: false })).toBeVisible();

  // 400 x 200 px 이미지에 5 cm/px → 20 m × 10 m.
  await dialog.getByLabel('직접 입력').fill('0.05');
  await expect(dialog.getByText('폭 20.0 m × 높이 10.0 m')).toBeVisible();
  await dialog.getByRole('button', { name: '임포트 시작' }).click();

  await expect(dialog.getByText('배경 버전이 생성되었습니다')).toBeVisible({ timeout: 30_000 });
  await expect(dialog.getByText('v1 @', { exact: false })).toBeVisible();
  await dialog.getByRole('button', { name: '닫기' }).last().click();
  await expect(dialog).toBeHidden();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const maps = (await (
    await request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(name)}`, auth)
  ).json()) as { items: Array<{ id: string; cad_source_type: string }> };
  expect(maps.items.length).toBe(1);
  expect(maps.items[0].cad_source_type).toBe('PNG');

  const versions = (await (
    await request.get(`/api/v1/maps/${maps.items[0].id}/versions`, auth)
  ).json()) as { items: Array<{ id: string; layer_mapping: unknown[]; tile_count: number }> };
  expect(versions.items[0].layer_mapping).toEqual([]);
  expect(versions.items[0].tile_count).toBeGreaterThan(0);

  await request.delete(`/api/v1/maps/${maps.items[0].id}`, auth);
});
