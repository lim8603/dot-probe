import { fileURLToPath } from 'node:url';
import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * 배경(Map) 실서버 E2E (TASK-137 후속 · TASK-176 배경 슬라이스 #191 — 시안 `MapMasterDetail`).
 * 전제/헬퍼 = ./helpers.ts, 뒷정리 = ./fixtures.ts (#113).
 *
 * 첫 스펙 = **「+ 추가」 빈 배경** → 배경 + 빈 v1(프레임) → 버전 표(현재 · 발행자 · 출처
 * 「빈 배경」 · 설명 칸 없음) → 편집(이름 · 배경 설명) → API 결속 → 삭제.
 * 둘째 스펙 = **「+ 추가」 파일(DXF)** → 크기 분석값 잠김 → 「다음」 → 위저드 레이어 매핑 →
 * 좌표계 → 발행 → v1 출처 「임포트」 → API 로 v2 발행 → **되돌리기(확인만)** → v3 출처
 * 「v1 에서 복원」 + `restored_from` → 타일 서빙 확인.
 * 셋째 스펙 = PNG 는 매핑 단계를 건너뛰고 축척으로 발행한다.
 *
 * 데이터소스 = `/maps` · `/map-imports` · `/maps/{id}/versions[/blank|/vector|/{v}/restore]`.
 */

test('배경 추가 — 빈 배경 v1 + 버전 표 + 편집(배경 설명) + 값 결속 + 삭제', async ({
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
  // 「PDF 는 준비 중」 안내는 본문이 아니라 페이지 안내 드로어에 있다(#192).

  const dialog = page.getByRole('dialog');

  // ── 「+ 추가」 = 원본 파일 | 빈 배경. 명칭 · 크기 필수 ────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('배경 추가')).toBeVisible();
  await dialog.getByRole('radio', { name: '빈 배경' }).click();
  // 명칭 · 크기가 서기 전에는 「추가」가 잠겨 있다.
  await expect(dialog.getByRole('button', { name: '추가' })).toBeDisabled();

  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await dialog.getByLabel('배경 설명').fill('e2e 빈 현장');
  await dialog.getByLabel('폭 (m)').fill('24');
  await dialog.getByLabel('높이 (m)').fill('12');
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(page.getByText('빈 배경이 v1 로 만들어졌습니다.')).toBeVisible({ timeout: 30_000 });
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();

  // ── 선택 → 버전 표: v1 현재 · 발행자 · 출처 「빈 배경」 · 설명 열 없음 ─────
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  // 참조 솔루션 표(넷 같은 셋째 탭 · 같은 표 — 디자인 답 3) — 아직 아무도 핀하지 않았다 · 빈 배경(프레임 넷)도 편집기가 연다.
  await page.getByTestId('detail-tab-references').click();
  await expect(page.getByTestId('background-references')).toContainText('참조하는 솔루션이 없습니다');
  await page.getByTestId('detail-tab-compose').click();
  await expect(page.getByTestId('background-open-editor')).toBeEnabled();
  // 현장 범위 = 빈 프레임 24 × 12.
  await expect(page.getByText('폭 24.0 m × 높이 12.0 m')).toBeVisible();
  await page.getByTestId('detail-tab-versions').click();
  const versions = page.getByRole('table', { name: '발행 배경 버전' });
  await expect(versions.getByRole('columnheader', { name: '발행자' })).toBeVisible();
  await expect(versions.getByRole('columnheader', { name: '출처' })).toBeVisible();
  await expect(versions.getByRole('columnheader', { name: '설명' })).toHaveCount(0);
  await expect(versions.getByText('v1', { exact: true })).toBeVisible();
  await expect(versions.getByText('현재')).toBeVisible();
  await expect(versions.getByText('빈 배경')).toBeVisible();
  await expect(versions.getByText('admin')).toBeVisible();
  // 최신 행에는 되돌리기가 없다.
  await expect(versions.getByRole('button', { name: '되돌리기' })).toHaveCount(0);
  await expect(page.getByRole('heading', { name: '월드팩 계보', exact: true })).toHaveCount(0);
  await page.getByTestId('detail-tab-compose').click();

  // ── 편집 (명칭 · 배경 설명) — 소스 종류 칸은 없다(발행이 채운다) ──────────
  // 편집 = 카드 안(규칙 13 · TASK-189 A7) — 행에는 편집 아이콘이 없다.
  await expect(rowByName(page, name).getByRole('button', { name: '편집' })).toHaveCount(0);
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await expect(page.getByLabel('소스 종류')).toHaveCount(0);
  await page.getByRole('textbox', { name: '이름', exact: true }).fill(renamed);
  await page.getByRole('textbox', { name: '배경 설명' }).fill('e2e 빈 현장 · 이름 변경');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(renamed);
  await expect(rowByName(page, renamed)).toBeVisible();

  // ── API 확인: 배경 설명은 배경 속성 · 버전엔 설명이 없고 출처가 있다 ──────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(renamed)}`, auth);
  const body = (await res.json()) as {
    items: Array<{ id: string; name: string; description: string | null; cad_source_type: string | null }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0]).toMatchObject({ name: renamed, description: 'e2e 빈 현장 · 이름 변경', cad_source_type: 'probe-vec' });
  const versionList = (await (
    await request.get(`/api/v1/maps/${body.items[0].id}/versions`, auth)
  ).json()) as { items: Array<Record<string, unknown>> };
  expect(versionList.items.length).toBe(1);
  expect(versionList.items[0]).toMatchObject({ version_no: 1, source_filename: 'blank.probe-vec', restored_from: null });
  expect(versionList.items[0]).not.toHaveProperty('description');

  // ── 정리: 삭제 ────────────────────────────────────────────────────────────
  await rowByName(page, renamed).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, renamed)).toHaveCount(0);
});

test('배경 추가 — DXF 파일 → 위저드 매핑 · 좌표계 · 발행 → 되돌리기(확인만)', async ({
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

  // ── 「+ 추가」 원본 = 파일: 이름 → 파일 선택 → 크기 분석값 · 잠김 → 「다음」 ─
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('배경 추가')).toBeVisible();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await dialog.getByTestId('background-file-input').setInputFiles(fixture);
  await expect(dialog.getByText('site-plan.dxf')).toBeVisible();
  await expect(dialog.getByText('레이어 2개', { exact: false })).toBeVisible();
  // $INSUNITS=4(mm) 를 읽어 10 m × 6 m — 분석값이고 잠겨 있다(빈 배경과 같은 폭 · 높이 두 칸).
  await expect(dialog.getByLabel('폭 (m)')).toHaveValue('10.0');
  await expect(dialog.getByLabel('높이 (m)')).toHaveValue('6.0');
  await expect(dialog.getByLabel('폭 (m)')).toBeDisabled();
  await expect(dialog.getByText('분석값 · 잠김')).toBeVisible();
  await dialog.getByRole('button', { name: '다음' }).click();

  // ── 위저드 = 페이지를 교체하는 전면 화면 · 업로드 단계 없이 레이어 매핑부터 연다 ──
  const wizard = page.getByTestId('background-import');
  await expect(wizard.getByRole('heading', { name: '배경 임포트', exact: true })).toBeVisible();
  await expect(wizard.getByTestId('background-import-target')).toHaveText(`${name} → v1`);
  await expect(wizard.getByText('파일 업로드')).toHaveCount(0);
  const wallsRow = wizard.getByRole('row').filter({ hasText: 'WALLS' });
  await expect(wallsRow).toBeVisible();
  await expect(wizard.getByRole('img', { name: '도면 미리보기' })).toBeVisible();
  // 미매핑 기본값은 '도면' — 벽으로 조용히 승격되지 않는다(ADR-028 §5).
  await expect(wizard.getByText('벽·구조물 0', { exact: false })).toBeVisible();
  await wallsRow.getByRole('combobox').click();
  await page.getByRole('option', { name: '벽·구조물' }).click();
  await expect(wizard.getByText('벽·구조물 1', { exact: false })).toBeVisible();
  await wizard.getByRole('button', { name: '다음' }).click();

  // ── 좌표계: 스케일 프리필 → 10 m × 6 m 현장 범위 → 발행 ───────────────────
  await expect(wizard.getByText('폭 10.0 m × 높이 6.0 m')).toBeVisible();
  await wizard.getByRole('button', { name: '임포트 시작' }).click();
  await expect(wizard.getByText('배경 버전이 생성되었습니다')).toBeVisible({ timeout: 30_000 });
  await expect(wizard.getByText('v1 @', { exact: false })).toBeVisible();
  // 머리 띠의 「닫기」와 푸터의 「닫기」가 같은 이름이다 — 푸터 것.
  await wizard.getByRole('button', { name: '닫기' }).last().click();
  await expect(wizard).toBeHidden();

  // ── 버전 표: v1 출처 「임포트 · DXF」 ──────────────────────────────────────
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  await page.getByTestId('detail-tab-versions').click();
  const versions = page.getByRole('table', { name: '발행 배경 버전' });
  await expect(versions.getByText('v1', { exact: true })).toBeVisible();
  await expect(versions.getByText('임포트 · DXF')).toBeVisible();

  // ── API 로 v2(편집기 발행) 를 얹고 화면에서 v1 을 되돌린다 ─────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const maps = (await (
    await request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(name)}`, auth)
  ).json()) as { items: Array<{ id: string; cad_source_type: string }> };
  expect(maps.items.length).toBe(1);
  expect(maps.items[0].cad_source_type).toBe('DXF');
  const mapId = maps.items[0].id;
  const job = await request.post(`/api/v1/maps/${mapId}/versions/vector`, {
    ...auth,
    data: {
      source: {
        layers: [{ name: 'frame', semantic: 'drawing' }],
        segments: [
          { layer: 0, x1: 0, y1: 0, x2: 8, y2: 0 },
          { layer: 0, x1: 8, y1: 0, x2: 8, y2: 5 },
        ],
      },
      crs: { unit_scale: 1, origin_x: 0, origin_y: 0, y_axis_down: false },
    },
  });
  expect(job.status()).toBe(202);
  // 발행 작업이 끝나 v2 가 서면 화면이 새로 읽는다.
  await expect
    .poll(
      async () => {
        const list = (await (await request.get(`/api/v1/maps/${mapId}/versions`, auth)).json()) as {
          items: Array<{ version_no: number }>;
        };
        return list.items.length;
      },
      { timeout: 30_000 },
    )
    .toBe(2);
  await page.reload();
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  await page.getByTestId('detail-tab-versions').click();
  await expect(versions.getByText('v2', { exact: true })).toBeVisible();
  await expect(versions.getByText('편집기')).toBeVisible();

  // v1 행의 「되돌리기」 → 확인만(입력 칸 없음) → v3 · 출처 「v1 에서 복원」.
  const v1Row = versions.getByRole('row').filter({ hasText: '임포트 · DXF' });
  await v1Row.getByRole('button', { name: '되돌리기' }).click();
  await expect(dialog.getByText('v1 로 되돌리기')).toBeVisible();
  await expect(dialog.getByText('되돌리면 v3 이 됩니다', { exact: false })).toBeVisible();
  await expect(dialog.getByRole('textbox')).toHaveCount(0);
  await dialog.getByRole('button', { name: '되돌리기' }).click();
  await expect(page.getByText('v1 을 v3 으로 복원했습니다.')).toBeVisible();
  await expect(versions.getByText('v3', { exact: true })).toBeVisible();
  await expect(versions.getByText('v1 에서 복원')).toBeVisible();

  const list = (await (await request.get(`/api/v1/maps/${mapId}/versions?sort=version_no:desc`, auth)).json()) as {
    items: Array<{ id: string; version_no: number; restored_from: number | null; tile_count: number; created_by_name: string }>;
  };
  expect(list.items.map((v) => [v.version_no, v.restored_from])).toEqual([
    [3, 1],
    [2, null],
    [1, null],
  ]);
  expect(list.items[0].created_by_name).toBe('admin');

  // ── 타일이 실제로 서빙된다 (z0 = 현장 전체 1장) ───────────────────────────
  const v1 = list.items[2];
  expect(v1.tile_count).toBeGreaterThan(0);
  const tile = await request.get(`/api/v1/maps/${mapId}/versions/${v1.id}/tiles/0/0/0`, auth);
  expect(tile.ok()).toBeTruthy();
  expect(tile.headers()['content-type']).toBe('image/png');

  // ── 정리 ─────────────────────────────────────────────────────────────────
  await request.delete(`/api/v1/maps/${mapId}`, auth);
});

test('배경 추가 — PNG 는 매핑 단계를 건너뛰고 축척으로 발행한다', async ({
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

  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await dialog.getByTestId('background-file-input').setInputFiles(fixture);
  await expect(dialog.getByText('site-plan.png')).toBeVisible();
  // 래스터에는 분류할 레이어가 없다 — 그 사실이 매핑 단계를 지운다.
  await expect(dialog.getByText('레이어 0개', { exact: false })).toBeVisible();
  // 이미지는 단위를 모른다 — 크기는 픽셀(도면 단위)로 잠긴다.
  await expect(dialog.getByLabel('폭 (도면 단위)')).toHaveValue('400.0');
  await expect(dialog.getByLabel('높이 (도면 단위)')).toHaveValue('200.0');
  await dialog.getByRole('button', { name: '다음' }).click();

  // 위저드는 곧바로 좌표계 — 매핑 단계 자체가 스테퍼에 없다.
  const wizard = page.getByTestId('background-import');
  await expect(wizard.getByRole('heading', { name: '배경 임포트', exact: true })).toBeVisible();
  await expect(wizard.getByText('레이어 매핑')).toBeHidden();
  await expect(wizard.getByText('이미지 배경은 레이어가 없어', { exact: false })).toBeVisible();

  // 400 x 200 px 이미지에 5 cm/px → 20 m × 10 m. 이미지는 「직접 입력」으로 열린다.
  await expect(wizard.getByRole('combobox', { name: '단위 스케일' })).toContainText('직접 입력');
  await wizard.getByLabel('도면 1단위 (m)').fill('0.05');
  await expect(wizard.getByText('폭 20.0 m × 높이 10.0 m')).toBeVisible();
  await wizard.getByRole('button', { name: '임포트 시작' }).click();

  await expect(wizard.getByText('배경 버전이 생성되었습니다')).toBeVisible({ timeout: 30_000 });
  await expect(wizard.getByText('v1 @', { exact: false })).toBeVisible();
  await wizard.getByRole('button', { name: '닫기' }).last().click();
  await expect(wizard).toBeHidden();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const maps = (await (
    await request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(name)}`, auth)
  ).json()) as { items: Array<{ id: string; cad_source_type: string }> };
  expect(maps.items.length).toBe(1);
  expect(maps.items[0].cad_source_type).toBe('PNG');

  const versions = (await (
    await request.get(`/api/v1/maps/${maps.items[0].id}/versions`, auth)
  ).json()) as { items: Array<{ id: string; layer_mapping: unknown[]; tile_count: number; source_format: string }> };
  expect(versions.items[0].layer_mapping).toEqual([]);
  expect(versions.items[0].tile_count).toBeGreaterThan(0);

  // 래스터 원본은 **보정만** 연다(B68) — 도구는 보정 하나, 그림의 틀이 문서, 저장 = 같은 그림을
  // 새 보정으로 다시 발행. 원점을 2 m 옮겨 저장하면 v2 가 PNG 그대로 그 자리에 선다.
  expect(versions.items[0].source_format).toBe('PNG');
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  await page.getByTestId('background-open-editor').click();
  const editor = page.getByTestId('background-editor');
  await expect(page).toHaveURL(new RegExp(`/master/backgrounds/${maps.items[0].id}/editor$`));
  await expect(editor.getByTestId('background-editor-raster')).toHaveText('보정만');
  await expect(editor.getByTestId('background-tool-calibrate')).toHaveAttribute('aria-pressed', 'true');
  await expect(editor.getByTestId('background-tool-select')).toHaveCount(0);
  await expect(editor.getByTestId('background-tool-snap')).toHaveCount(0);
  await expect(editor.getByTestId('background-editor-raster-note')).toBeVisible();
  await expect(editor.getByTestId('calibrate-unit')).toContainText('0.05 m');
  const originX = editor.getByTestId('calibrate-origin-x');
  await originX.fill('2');
  await originX.press('Enter');
  await editor.getByTestId('background-editor-save').click();
  const saveDialog = page.getByRole('dialog');
  await expect(saveDialog.getByTestId('background-save-outcome')).toHaveText('저장하면 v2 이 됩니다 — 저장 후에는 고칠 수 없습니다');
  await expect(saveDialog.getByTestId('background-change-origin')).toContainText('(0, 0) → (2, 0) m');
  await saveDialog.getByTestId('background-save-confirm').click();
  await expect(page.getByText('v2 으로 저장했습니다')).toBeVisible({ timeout: 30_000 });
  await expect(page).toHaveURL(/\/master\/backgrounds$/);

  const republished = (await (
    await request.get(`/api/v1/maps/${maps.items[0].id}/versions?sort=version_no:desc`, auth)
  ).json()) as { items: Array<{ version_no: number; source_format: string; crs: { origin_x: number; unit_scale: number }; extent: { min_x: number }; tile_count: number }> };
  expect(republished.items[0].version_no).toBe(2);
  expect(republished.items[0].source_format).toBe('PNG');
  expect(republished.items[0].crs.origin_x).toBe(2);
  expect(republished.items[0].crs.unit_scale).toBe(0.05);
  expect(republished.items[0].extent.min_x).toBeCloseTo(2, 6);
  expect(republished.items[0].tile_count).toBeGreaterThan(0);

  await request.delete(`/api/v1/maps/${maps.items[0].id}`, auth);
});
