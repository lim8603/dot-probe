import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * 작업양식(JobTemplate) Pattern A + 임무 골격 실서버 E2E (ADR-021, TASK-137 후속 잔여 ·
 * TASK-176 「+ 추가」). 전제/헬퍼 = ./helpers.ts.
 *
 * 첫 스펙 = 「+ 추가」 **빈 골격**(명칭 필수) → 행 등장 → 「편집」에서 Primitive 스텝 추가
 * 후 action 비움 → 클라 골격 검증 게이트(에러 배너, 다이얼로그 유지) → action·노드({자리})
 * 채움 → 저장 → API 로 mission_skeleton(target 포함) 결속 확인 → 상세에 파생 자리 칩
 * (종류 = 노드) → 삭제 → 행 소멸.
 * 둘째 스펙 = 「+ 추가」 **JSON 임포트** — 골격 배열 파일 → 자리 칩이 바로 선다.
 * 셋째 스펙 = PackRef 스텝 셀렉트가 승인된 작업지시서를 노출한다(편집 다이얼로그).
 *
 * 성공 판정은 다이얼로그 닫힘 + 행 등장/소멸로 한다(토스트 겹침 회피).
 */

test('작업양식 — 빈 골격 추가 → 편집에서 골격 검증 게이트 + Primitive 스텝 + 결속', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-jt';
  cleanup.track('job-templates', name);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();
  await page.goto('/master/job-templates');
  await expect(page.getByRole('heading', { name: '작업양식', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 「+ 추가」 = 원본 JSON | 빈 골격. 명칭이 비면 제출이 잠긴다 ──────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업양식 추가')).toBeVisible();
  await dialog.getByRole('radio', { name: '빈 것에서 시작' }).click();
  await expect(dialog.getByRole('button', { name: '추가' })).toBeDisabled();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // 방금 만든 양식이 열린다 — 스텝 없음.
  await expect(page.getByText('등록된 스텝이 없습니다')).toBeVisible();

  // ── 카드 「편집」 → 스텝 추가 (Primitive, action 비움) → 골격 검증 게이트 ─────
  // 작업양식은 저장마다 새 버전이다(ADR-065 ⑧) — 저장 막대가 「저장하면 v2」를 말한다.
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('edit-toggle-note')).toHaveText('저장하면 v2');
  await page.getByRole('button', { name: '스텝 추가' }).click();
  await page.getByTestId('edit-toggle-save').click();
  // action 이 비어 유효하지 않다 — 에러 배너가 뜨고 편집은 유지된다.
  await expect(page.getByText('고정작업은 동작이', { exact: false })).toBeVisible();
  await expect(page.getByTestId('edit-toggle-bar')).toBeVisible();

  // ── action + 노드({자리}) 채움 → 저장 → 카드가 읽기로 · v2 ───────────────────
  await page.getByLabel('동작', { exact: true }).fill('navigate');
  // 노드에 자리를 저작한다 — 서버가 이 target 에서 자리(station)를 파생한다.
  await page.getByLabel('노드').fill('{station}');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();
  await expect(rowByName(page, name)).toContainText('v2');

  // ── 「버전」 탭: v2 현재 · v1 되돌리기 → v3(작업양식은 늘 새 버전) · 출처 「v1 에서 복원」 ──
  await page.getByTestId('detail-tab-versions').click();
  const versionTable = page.getByRole('table', { name: '작업양식 버전' });
  await expect(versionTable.locator('[data-version-row]')).toHaveCount(2);
  await versionTable.locator('[data-version-row="1"]').getByRole('button', { name: '되돌리기' }).click();
  await expect(page.getByTestId('version-restore-outcome')).toHaveText('되돌리면 v3 이 됩니다 — 출처에 「v1 에서 복원」이 적힙니다.');
  await dialog.getByRole('button', { name: '되돌리기' }).click();
  await expect(page.getByText('v1 을 v3 으로 복원했습니다.')).toBeVisible();
  await expect(versionTable.locator('[data-version-row="3"]')).toContainText('v1 에서 복원');
  await page.getByTestId('detail-tab-compose').click();
  // 되돌린 v3 = v1 의 빈 골격 — 스텝이 없다.
  await expect(page.getByText('등록된 스텝이 없습니다')).toBeVisible();

  // ── API 확인: v2 스냅샷에 mission_skeleton 이 target 과 함께 결속됐다 ──────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/job-templates?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{
      id: string;
      name: string;
      mission_skeleton: Array<{ kind: string; action?: string; target?: string }>;
      placeholders: string[];
    }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0].mission_skeleton).toEqual([]);
  const v2 = (await (
    await request.get(`/api/v1/job-templates/${body.items[0].id}/versions/2`, auth)
  ).json()) as { mission_skeleton: Array<{ kind: string; action?: string; target?: string }> };
  expect(v2.mission_skeleton).toEqual([{ kind: 'Primitive', action: 'navigate', target: '{station}' }]);

  // ── 상세: 파생 자리(station) 칩은 v2 에서 섰다 — v3(빈 골격)에는 없다 ──
  await expect(page.locator('[data-template-slot="station"]')).toHaveCount(0);

  // ── 정리: 삭제 ────────────────────────────────────────────────────────────
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, name)).toHaveCount(0);
});

test('작업양식 — JSON 임포트: 골격 배열 파일 → 스텝 · 자리 칩이 바로 선다', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-jt-import';
  cleanup.track('job-templates', name);
  await cleanup.reclaim();
  const dialog = page.getByRole('dialog');

  await page.goto('/master/job-templates');
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업양식 추가')).toBeVisible();
  // 기본값은 「빈 골격」(🧭 6차 18) — 파일 칸은 임포트를 고른 뒤 선다.
  await dialog.getByRole('radio', { name: '파일에서 가져오기' }).click();

  // 규칙을 어긴 골격은 파일을 고를 때 잡힌다(서버 422 전에).
  await dialog.getByTestId('job-template-file-input').setInputFiles({
    name: 'bad.json',
    mimeType: 'application/json',
    buffer: Buffer.from('[{"kind":"Primitive","action":"go","target":"{}"}]'),
  });
  await expect(dialog.getByText('골격이 규칙에 맞지 않습니다', { exact: false })).toBeVisible();

  // 서버가 주는 JobTemplate 꼴 — 이름 · 설명이 빈 칸을 채우고 골격이 실린다.
  await dialog.getByTestId('job-template-file-input').setInputFiles({
    name: `${name}.json`,
    mimeType: 'application/json',
    buffer: Buffer.from(
      JSON.stringify({
        name,
        description: '야간 반송',
        mission_skeleton: [
          { kind: 'Primitive', action: 'navigate', target: '{from}' },
          { kind: 'Primitive', action: 'pick', target: '{from}' },
          { kind: 'Primitive', action: 'drop', target: '{to}' },
        ],
      }),
    ),
  });
  await expect(dialog.getByText('총 3 스텝')).toBeVisible();
  await expect(dialog.getByRole('textbox', { name: '이름', exact: true })).toHaveValue(name);
  await expect(dialog.getByLabel('설명')).toHaveValue('야간 반송');
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // 상세가 열리고 자리 둘(from · to)이 칩으로 선다.
  await expect(page.locator('[data-template-slot="from"]')).toBeVisible();
  await expect(page.locator('[data-template-slot="to"]')).toBeVisible();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/job-templates?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{ description: string | null; placeholders: string[]; mission_skeleton: unknown[] }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0].description).toBe('야간 반송');
  expect(body.items[0].mission_skeleton).toHaveLength(3);
  expect(body.items[0].placeholders).toEqual(['from', 'to']);
});

/**
 * 회귀(#097): PackRef(지시작업) 스텝의 셀렉트가 작업지시서를 실제로 노출한다.
 * `usePacks` 가 잘못된 엔드포인트(`/work-instruction-packs`)를 부르면 404 를
 * 삼켜 옵션이 영영 비고 "noPacks" 만 뜨는 결함을 가드한다. 팩을 API 로 시딩한
 * 뒤 편집 다이얼로그의 셀렉트에 그 이름이 옵션으로 나타나는지 확인한다.
 */
test('작업양식 PackRef 스텝 — 작업지시서가 셀렉트 옵션으로 노출된다', async ({
  page,
  request,
  cleanup,
}) => {
  const packName = 'e2e-jt-pack';
  const templateName = 'e2e-jt-packref';
  cleanup.track('work-instructions', packName);
  cleanup.track('job-templates', templateName);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };

  // 작업지시서 시딩 — 승인 절차는 없다(ADR-065 · 0053): 머리 id 가 곧 참조 대상.
  const created = await request.post('/api/v1/work-instructions', {
    ...auth,
    data: { name: packName, steps: [{ step_type: 'Move', parameters: { to: 'dock-1' } }] },
  });
  expect(created.ok()).toBeTruthy();
  // 스텝을 편집할 양식 하나 — 스텝 편집은 「편집」 다이얼로그의 몫이다(추가는 골격을 받지 않는다).
  expect(
    (
      await request.post('/api/v1/job-templates', {
        ...auth,
        data: { name: templateName, mission_skeleton: [] },
      })
    ).ok(),
  ).toBeTruthy();

  // 카드 「편집」에서 PackRef 스텝의 셀렉트를 연다.
  await page.goto('/master/job-templates');
  await page.getByPlaceholder('이름으로 검색…').fill(templateName);
  await page.getByRole('gridcell', { name: templateName, exact: true }).click();
  await page.getByTestId('detail-edit').click();
  await page.getByRole('button', { name: '스텝 추가' }).click();

  // 종류 = 작업지시서(PackRef)로 전환.
  await page.getByLabel('종류').click();
  await page.getByRole('option', { name: '작업지시서' }).click();

  // 셀렉트를 열면 시딩한 팩이 옵션으로 보이고, "noPacks" 안내는 뜨지 않는다.
  // 종류 콤보박스의 표시값도 '작업지시서'라 라벨이 겹치므로, 팩 셀렉트만
  // 정확 이름(값 없는 라벨 단독)으로 지정한다.
  await expect(page.getByText('등록된 작업지시서가 없습니다')).toHaveCount(0);
  await page.getByRole('combobox', { name: '작업지시서', exact: true }).click();
  await expect(page.getByRole('option', { name: packName })).toBeVisible();

  // 정리: 편집 취소. (팩은 cleanup 픽스처가 치운다.)
  await page.keyboard.press('Escape');
  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
});
