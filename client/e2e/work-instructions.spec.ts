import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * 작업지시서 마스터-디테일 + 버전 모델 실서버 E2E (TASK-137 · TASK-176 「+ 추가」 · TASK-177 S0).
 * 전제/헬퍼 = ./helpers.ts, 뒷정리 = ./fixtures.ts (#113).
 *
 * 첫 스펙 = 「+ 추가」 **빈 초안** → 리치 스텝 추가·저장(서버 해시 재계산 · 핀 없으니
 * v1 제자리) → API 로 버전 행 결속 확인 → 삭제. 승인 워크플로는 0053 에서 걷었다
 * (ADR-065 · TASK-177 S0) — 버전 탭 · 되돌리기 화면은 S1/S2.
 * 둘째 스펙 = 「+ 추가」 **팩 파일 임포트** — 서버가 주는 `PackDetail` JSON 을 그대로
 * 되돌려 스텝이 실린 초안이 서고, 빈 이름 칸이 파일의 이름으로 채워진다.
 *
 * 성공 판정은 토스트 대신 버튼 상태와 API 결속으로 한다(토스트 겹침 strict 위반
 * 회피 — 058D 관용구). 핀한 솔루션이 있는 팩만 삭제가 거부된다.
 */

interface PackRow {
  id: string;
  name: string;
  version: number;
  pack_hash: string;
}
interface PackDetail {
  pack: PackRow;
  steps: Array<{ step_type: string; parameters: { body: string } }>;
}

test('작업지시서 — 빈 초안 추가 → 스텝 저장(v1 제자리) → 삭제', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-wi';
  cleanup.track('work-instructions', name);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();
  const body = '지정된 랙 앞에 정차하고 QR 코드를 스캔하여 위치를 확인한다.';
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const dialog = page.getByRole('dialog');

  await page.goto('/master/work-instructions');
  await expect(page.getByRole('button', { name: '추가' })).toBeVisible();

  // ── 「+ 추가」 = 원본 팩 파일 | 빈 초안. 빈 초안은 이름만 있으면 선다 ─────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업지시서 추가')).toBeVisible();
  // 기본 원본 = 팩 파일 — 파일 없이는 제출이 잠긴다.
  await expect(dialog.getByRole('button', { name: '추가' })).toBeDisabled();
  await dialog.getByRole('radio', { name: '빈 것에서 시작' }).click();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await expect(dialog.getByText('빈 초안이 v1 로 섭니다')).toBeVisible();
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // 생성 직후 카드가 읽기로 열린다(수정일 desc 정렬로 최상단 자동 선택) — 머리는 v1 · 스텝 없음.
  await expect(page.getByRole('heading', { name })).toBeVisible();
  await expect(page.getByText('등록된 스텝이 없습니다')).toBeVisible();
  await expect(rowByName(page, name).getByText('v1')).toBeVisible();

  // ── 「편집」 → 리치 스텝 추가 + 저장 (서버가 해시 재계산 · 핀 없으니 v1 제자리) ──
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('edit-toggle-note')).toHaveText('핀한 솔루션이 없어 v1 제자리에서 저장됩니다');
  await page.getByRole('button', { name: '스텝 추가' }).click();
  await page.getByLabel('지시 본문').fill(body);
  await page.getByTestId('edit-toggle-save').click();
  // 저장 성공 = 카드가 읽기로 돌아온다(저장 막대 사라짐 · PUT 커밋 완료).
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  await expect(page.getByText(body)).toBeVisible();

  // 「버전」 탭 — 제자리 저장이라 v1 한 행 · 최신 행엔 되돌리기 없음.
  await page.getByTestId('detail-tab-versions').click();
  const versionTable = page.getByRole('table', { name: '작업지시서 버전' });
  await expect(versionTable.locator('[data-version-row]')).toHaveCount(1);
  await expect(versionTable.getByText('현재')).toBeVisible();
  await expect(versionTable.getByRole('button', { name: '되돌리기' })).toHaveCount(0);
  await page.getByTestId('detail-tab-compose').click();

  // API 결속: v1 그대로 + 스텝 1개(본문 = { body } 컨벤션) + 해시 + 버전 행 1(발행자 = admin).
  const found = await request.get(
    `/api/v1/work-instructions?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const list = (await found.json()) as { items: PackRow[] };
  const pack = list.items.find((p) => p.name === name);
  expect(pack, 'created pack visible via API').toBeTruthy();
  expect(pack?.version).toBe(1);

  const draftRes = await request.get(`/api/v1/work-instructions/${pack!.id}`, auth);
  const draft = (await draftRes.json()) as PackDetail;
  expect(draft.steps.length).toBe(1);
  expect(draft.steps[0].parameters.body).toBe(body);
  expect(draft.pack.pack_hash.length).toBeGreaterThan(0);
  const versions = (await (
    await request.get(`/api/v1/work-instructions/${pack!.id}/versions`, auth)
  ).json()) as Array<{ version: number; created_by_name: string | null; restored_from: number | null }>;
  expect(versions.map((v) => v.version)).toEqual([1]);
  expect(versions[0].restored_from).toBeNull();

  // ── 정리: 삭제 (핀한 솔루션이 없으니 지워진다) ───────────────────────────────
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page.getByTestId('detail-edit')).toHaveCount(0);
  const afterRes = await request.get(
    `/api/v1/work-instructions?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  expect(((await afterRes.json()) as { items: PackRow[] }).items.length).toBe(0);
});

test('작업지시서 — 팩 파일 임포트: 서버 PackDetail JSON 왕복 → 스텝 실린 초안 + 이름 프리필', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-wi-import';
  cleanup.track('work-instructions', name);
  await cleanup.reclaim();
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const dialog = page.getByRole('dialog');

  // 서버가 내려주는 꼴 그대로 — 사람이 손으로 만든 포맷이 아니라 GET 응답이 곧 팩 파일이다.
  const packFile: PackDetail = {
    pack: {
      id: '00000000-0000-0000-0000-000000000000',
      name,
      version: 3,
      pack_hash: 'deadbeef',
    },
    steps: [
      { step_type: 'move', parameters: { body: '입고 랙 앞으로 이동한다.' } },
      { step_type: 'verify', parameters: { body: 'QR 을 읽어 위치를 확인한다.' } },
    ],
  };

  await page.goto('/master/work-instructions');
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업지시서 추가')).toBeVisible();
  // 기본값은 「빈 초안」(🧭 6차 16) — 파일 칸은 임포트를 고른 뒤 선다.
  await dialog.getByRole('radio', { name: '파일에서 가져오기' }).click();

  // 잘못된 파일은 그 자리에서 사유를 보이고 제출은 잠긴 채다.
  await dialog.getByTestId('work-instruction-file-input').setInputFiles({
    name: 'not-a-pack.json',
    mimeType: 'application/json',
    buffer: Buffer.from('{"name":"x"}'),
  });
  await expect(dialog.getByText('팩 꼴이 아닙니다', { exact: false })).toBeVisible();
  await expect(dialog.getByRole('button', { name: '추가' })).toBeDisabled();

  // 팩 파일을 고르면 스텝 수가 요약되고, 빈 이름 칸이 파일의 이름으로 채워진다.
  await dialog.getByTestId('work-instruction-file-input').setInputFiles({
    name: `${name}.json`,
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify(packFile)),
  });
  await expect(dialog.getByText('스텝 2개')).toBeVisible();
  await expect(dialog.getByRole('textbox', { name: '이름', exact: true })).toHaveValue(name);
  await expect(dialog.getByText('가져온 지시서가 v1 로 섭니다')).toBeVisible();
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // 카드가 읽기로 열리고 임포트한 스텝 본문이 실려 있다.
  await expect(page.getByRole('heading', { name })).toBeVisible();
  await expect(page.getByText('QR 을 읽어 위치를 확인한다.')).toBeVisible();

  // API 결속: v1 · 스텝 2 · 카테고리 · 본문이 파일 그대로(파일의 버전 번호는 안 따라온다).
  const found = await request.get(
    `/api/v1/work-instructions?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const pack = ((await found.json()) as { items: PackRow[] }).items.find((p) => p.name === name);
  expect(pack?.version).toBe(1);
  const detail = (await (
    await request.get(`/api/v1/work-instructions/${pack!.id}`, auth)
  ).json()) as PackDetail;
  expect(detail.steps.map((s) => [s.step_type, s.parameters.body])).toEqual([
    ['move', '입고 랙 앞으로 이동한다.'],
    ['verify', 'QR 을 읽어 위치를 확인한다.'],
  ]);
});
