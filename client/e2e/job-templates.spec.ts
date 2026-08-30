import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * 작업양식(JobTemplate) Pattern A + 임무 골격 실서버 E2E (ADR-021, TASK-137 후속 잔여).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 명칭 필수 검증 → Primitive 스텝 추가 후 action 비움 → 클라 골격
 * 검증 게이트(에러 배너, 다이얼로그 유지) → action·노드({자리}) 채움 → 생성 →
 * 행 등장 → API 로 mission_skeleton(target 포함) 결속 확인 → 상세에 파생 자리 칩 →
 * 삭제 → 행 소멸.
 *
 * 성공 판정은 다이얼로그 닫힘 + 행 등장/소멸로 한다(토스트 겹침 회피).
 */

test('작업양식 CRUD — 골격 검증 게이트 + Primitive 스텝 생성 + 결속', async ({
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

  // ── 명칭 필수 검증 ────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업양식 추가')).toBeVisible();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();

  // ── 스텝 추가 (Primitive, action 비움) → 골격 검증 게이트 ──────────────────
  await dialog.getByLabel('명칭').fill(name);
  await dialog.getByRole('button', { name: '스텝 추가' }).click();
  await dialog.getByRole('button', { name: '저장' }).click();
  // action 이 비어 유효하지 않다 — 에러 배너가 뜨고 다이얼로그는 유지된다.
  await expect(dialog.getByText('고정작업은 동작이', { exact: false })).toBeVisible();
  await expect(dialog).toBeVisible();

  // ── action + 노드({자리}) 채움 → 생성 ─────────────────────────────────────
  await dialog.getByLabel('동작(action)').fill('navigate');
  // 노드에 자리를 저작한다 — 서버가 이 target 에서 자리(station)를 파생한다.
  await dialog.getByLabel('노드').fill('{station}');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();

  // ── API 확인: mission_skeleton 이 target 과 함께 결속됐다 ──────────────────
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
  expect(body.items[0].mission_skeleton).toEqual([
    { kind: 'Primitive', action: 'navigate', target: '{station}' },
  ]);
  // 서버가 target 에서 자리를 파생해 노출한다.
  expect(body.items[0].placeholders).toEqual(['station']);

  // ── 상세: 파생 자리(station)가 칩으로 선다 ────────────────────────────────
  await rowByName(page, name).click();
  await expect(page.locator('[data-template-slot="station"]')).toBeVisible();

  // ── 정리: 삭제 ────────────────────────────────────────────────────────────
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, name)).toHaveCount(0);
});

/**
 * 회귀(#097): PackRef(지시작업) 스텝의 셀렉트가 승인된 작업지시서를 실제로 노출한다.
 * `useApprovedPacks` 가 잘못된 엔드포인트(`/work-instruction-packs`)를 부르면 404 를
 * 삼켜 옵션이 영영 비고 "noPacks" 만 뜨는 결함을 가드한다. Approved 팩을 API 로 시딩한
 * 뒤 셀렉트에 그 이름이 옵션으로 나타나는지 확인한다.
 */
test('작업양식 PackRef 스텝 — 승인된 작업지시서가 셀렉트 옵션으로 노출된다', async ({
  page,
  request,
  cleanup,
}) => {
  const packName = 'e2e-jt-pack';
  // 승인된 팩은 불변 기록이라 공개 경로로 지울 수 없다(#113 실측 잔재).
  cleanup.track('work-instructions', packName);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };

  // Approved 작업지시서 시딩: 생성 → 제출 → 승인.
  const created = await request.post('/api/v1/work-instructions', {
    ...auth,
    data: { name: packName, steps: [{ step_type: 'Move', parameters: { to: 'dock-1' } }] },
  });
  expect(created.ok()).toBeTruthy();
  const packId = ((await created.json()) as { pack: { id: string } }).pack.id;
  expect((await request.post(`/api/v1/work-instructions/${packId}/submit`, auth)).ok()).toBeTruthy();
  expect(
    (await request.post(`/api/v1/work-instructions/${packId}/approve`, auth)).ok(),
  ).toBeTruthy();

  // 작업양식 추가 다이얼로그에서 PackRef 스텝의 셀렉트를 연다.
  await page.goto('/master/job-templates');
  const dialog = page.getByRole('dialog');
  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByRole('button', { name: '스텝 추가' }).click();

  // 종류 = 작업지시서(PackRef)로 전환.
  await dialog.getByLabel('종류').click();
  await page.getByRole('option', { name: '작업지시서' }).click();

  // 셀렉트를 열면 시딩한 팩이 옵션으로 보이고, "noPacks" 안내는 뜨지 않는다.
  // 종류 콤보박스의 표시값도 '작업지시서'라 라벨이 겹치므로, 팩 셀렉트만
  // 정확 이름(값 없는 라벨 단독)으로 지정한다.
  await expect(dialog.getByText('승인된 작업지시서가 없습니다')).toHaveCount(0);
  await dialog.getByRole('combobox', { name: '작업지시서', exact: true }).click();
  await expect(page.getByRole('option', { name: packName })).toBeVisible();

  // 정리: 다이얼로그 취소. (Approved 팩은 삭제 불가 — 테스트 DB 잔존 허용.)
  await page.keyboard.press('Escape');
  await dialog.getByRole('button', { name: '취소' }).click();
});
