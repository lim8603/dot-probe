import { apiToken } from './helpers';
import { expect, test } from './fixtures';

/**
 * 작업지시서 마스터-디테일 + 승인 워크플로우 실서버 E2E (TASK-137).
 * 전제/헬퍼 = ./helpers.ts, 뒷정리 = ./fixtures.ts (#113).
 *
 * 커버 흐름: 생성(Draft) → 리치 스텝 추가·저장(서버 해시 재계산) → 검토 요청
 * (Draft→Review) → 승인(Review→Approved, BR-SOL-08 확인 다이얼로그) → 새 버전
 * (clone, 같은 family Draft) → API 로 상태·스텝·계보 결속 확인 → clone Draft 삭제.
 *
 * 성공 판정은 토스트 대신 상태별 액션 버튼 가시성(검토 요청/승인/새 버전)과
 * API 결속으로 한다(토스트 겹침 strict 위반 회피 — 058D 관용구).
 *
 * 정리 노트: **승인된 팩은 공개 API 로 삭제할 수 없다**(불변 기록). 본문은
 * clone Draft 만 지우고 Approved 원본은 남기는데, 그게 매 실행 1건씩 쌓여
 * 왔다(#113 실측). `cleanup` 픽스처의 강제 삭제가 그 원본을 치운다 — 불변성
 * 규칙 자체는 그대로다.
 */

interface PackRow {
  id: string;
  name: string;
  approval_state: string;
  family_id: string;
  pack_hash: string;
}
interface PackDetail {
  pack: PackRow & { approved_at: string | null };
  steps: Array<{ step_type: string; parameters: { body: string } }>;
}

test('작업지시서 — 생성 → 스텝 저장 → 검토 → 승인 → 새 버전 + 계보 결속', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-wi';
  // 같은 이름의 family 두 건(Approved 원본 + clone Draft)이 모두 잡힌다.
  cleanup.track('work-instructions', name);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();
  const body = '지정된 랙 앞에 정차하고 QR 코드를 스캔하여 위치를 확인한다.';
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const dialog = page.getByRole('dialog');

  await page.goto('/master/work-instructions');
  await expect(page.getByRole('button', { name: '추가' })).toBeVisible();

  // ── 생성 (Draft) ──────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업지시서 추가')).toBeVisible();
  await dialog.getByLabel('명칭').fill(name);
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  // 생성 직후 디테일 패널이 열린다(수정일 desc 정렬로 최상단 자동 선택).
  await expect(page.getByRole('button', { name: '스텝 추가' })).toBeVisible();

  // ── 리치 스텝 추가 + 저장 (서버가 해시 재계산) ────────────────────────────
  await page.getByRole('button', { name: '스텝 추가' }).click();
  await page.getByLabel('지시 본문').fill(body);
  await page.getByRole('button', { name: '저장', exact: true }).click();
  // 저장 성공 = dirty 해소 → 저장 버튼 비활성(완료 신호, PUT 커밋 대기).
  await expect(page.getByRole('button', { name: '저장', exact: true })).toBeDisabled();

  // API 결속: Draft + 스텝 1개(본문 = { body } 컨벤션) + 해시 비어있지 않음.
  const found = await request.get(
    `/api/v1/work-instructions?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const list = (await found.json()) as { items: PackRow[] };
  const pack = list.items.find((p) => p.name === name);
  expect(pack, 'created pack visible via API').toBeTruthy();
  expect(pack?.approval_state).toBe('Draft');

  const draftRes = await request.get(`/api/v1/work-instructions/${pack!.id}`, auth);
  const draft = (await draftRes.json()) as PackDetail;
  expect(draft.steps.length).toBe(1);
  expect(draft.steps[0].parameters.body).toBe(body);
  expect(draft.pack.pack_hash.length).toBeGreaterThan(0);

  // ── 검토 요청 (Draft → Review) ────────────────────────────────────────────
  await page.getByRole('button', { name: '검토 요청' }).click();
  // Review 로 넘어가면 승인/반려 액션이 노출된다.
  await expect(page.getByRole('button', { name: '승인', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: '반려' })).toBeVisible();

  // ── 승인 (Review → Approved, BR-SOL-08 확인) ──────────────────────────────
  await page.getByRole('button', { name: '승인', exact: true }).click();
  await expect(dialog.getByText('이 버전을 승인할까요?')).toBeVisible();
  await dialog.getByRole('button', { name: '승인 확정' }).click();
  await expect(dialog).toBeHidden();
  // Approved 로 넘어가면 "새 버전 만들기"만 남는다.
  await expect(page.getByRole('button', { name: '새 버전 만들기' })).toBeVisible();

  const approvedRes = await request.get(`/api/v1/work-instructions/${pack!.id}`, auth);
  const approved = (await approvedRes.json()) as PackDetail;
  expect(approved.pack.approval_state).toBe('Approved');
  expect(approved.pack.approved_at).not.toBeNull();

  // ── 새 버전 (clone → 같은 family 의 Draft) ────────────────────────────────
  await page.getByRole('button', { name: '새 버전 만들기' }).click();
  // clone Draft 가 선택되어 편집기(스텝 추가)가 다시 보인다.
  await expect(page.getByRole('button', { name: '스텝 추가' })).toBeVisible();

  const familyRes = await request.get(
    `/api/v1/work-instructions?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const family = ((await familyRes.json()) as { items: PackRow[] }).items.filter(
    (p) => p.family_id === pack!.family_id,
  );
  expect(family.length).toBe(2);
  expect(family.map((p) => p.approval_state).sort()).toEqual(['Approved', 'Draft']);

  // ── 정리: clone Draft 삭제 (Approved 원본은 불변 기록으로 잔존) ────────────
  await page.getByRole('button', { name: '삭제', exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  // 확인 다이얼로그가 닫히면 DELETE 가 커밋되고 선택이 풀린다(완료 신호 —
  // 배경 aria-hidden 이 아니라 실제 삭제 완료를 기다린다).
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page.getByRole('button', { name: '스텝 추가' })).toBeHidden();

  // API 결속: clone Draft 소멸 → 같은 family 에 Approved 원본만 남는다.
  const afterRes = await request.get(
    `/api/v1/work-instructions?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const remaining = ((await afterRes.json()) as { items: PackRow[] }).items.filter(
    (p) => p.family_id === pack!.family_id,
  );
  expect(remaining.length).toBe(1);
  expect(remaining[0].approval_state).toBe('Approved');
});
