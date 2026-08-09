import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * 로봇 Pattern B(레퍼런스+인스턴스) 실서버 E2E (TASK-058D).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 모델(레퍼런스) 생성(능력 Chip 포함) → 행 선택 시 factsheet+인스턴스
 * 하위 목록 노출 → 인스턴스 생성(model_id 고정) → 목록에 시리얼 + "운영" 딥링크
 * → API 로 model_id 결속·능력 배열 확인 → 정리(인스턴스·모델 삭제).
 *
 * 성공 판정은 토스트 대신 다이얼로그 닫힘 + 행 등장으로 한다 — 연속 생성 시
 * 성공 토스트가 겹쳐 쌓이면 텍스트 매칭이 모호해지기 때문(strict 위반 회피).
 */

test('로봇 모델→인스턴스 마스터-디테일 + 능력 칩 + 운영 링크', async ({ page, request, cleanup }) => {
  const model = 'e2e-amr';
  const serial = 'e2e-SN-0001';
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  cleanup.track('robot-instances', serial);
  cleanup.track('robot-models', model);
  await cleanup.reclaim();
  await page.goto('/master/robots');
  await expect(page.getByRole('heading', { name: '로봇', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 모델(레퍼런스) 생성: 능력 Chip 을 Autocomplete 로 추가 ────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('로봇 모델 추가')).toBeVisible();
  await dialog.getByLabel('모델명').fill(model);
  // 제조사는 자유 문자열이 아니라 **조직 선택**이다 (ADR-030 Amendment 1).
  await dialog.getByLabel('제조사').click();
  await page.getByRole('option', { name: SEED.organization }).click();
  await dialog.getByLabel('타입').fill('AMR'); // 필수 필드는 접근명이 "타입 *" — exact 금지
  // 어휘는 카탈로그가 정한다(ADR-038 — 카탈로그 밖 문자열은 422). 하나는
  // 카탈로그에서, 하나는 `x-` 벤더 확장에서 골라 두 경로를 함께 덮는다.
  const caps = dialog.getByLabel('능력', { exact: true });
  await caps.fill('navigation');
  await caps.press('Enter');
  await caps.fill('x-probe-tow');
  await caps.press('Enter');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  // ── 행 선택 → 상세(factsheet + 인스턴스 섹션) ─────────────────────────────
  await page.getByPlaceholder('모델명으로 검색…').fill(model);
  await expect(rowByName(page, model)).toBeVisible();
  await page.getByRole('gridcell', { name: model, exact: true }).click();
  await expect(page.getByText('인스턴스 (실물 유닛)')).toBeVisible();

  // ── 인스턴스 생성: 상세 영역의 "추가"(마지막 = 인스턴스 테이블) ────────────
  await page.getByRole('button', { name: '추가' }).last().click();
  await expect(dialog.getByText(`인스턴스 추가 — ${model}`)).toBeVisible();
  await dialog.getByLabel('시리얼 번호').fill(serial);
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  // 인스턴스 행 + "운영" 딥링크.
  await expect(rowByName(page, serial)).toBeVisible();
  await expect(rowByName(page, serial).getByRole('link', { name: '운영' })).toBeVisible();

  // 058D 리뷰 회귀: 레퍼런스 행의 편집 아이콘 클릭이 행 선택까지 토글해
  // 상세 패널을 닫아버리면 안 된다(액션 셀 stopPropagation).
  await rowByName(page, model).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('로봇 모델 편집')).toBeVisible();
  await dialog.getByRole('button', { name: '취소' }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('인스턴스 (실물 유닛)')).toBeVisible();
  await expect(rowByName(page, serial)).toBeVisible();

  // ── API 확인: 인스턴스가 이 모델에 결속됐고 능력 배열이 저장됐다 ───────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const modelsRes = await request.get(
    `/api/v1/robot-models?filter[name]=${encodeURIComponent(model)}`,
    auth,
  );
  const models = (await modelsRes.json()) as {
    items: Array<{ id: string; capabilities: unknown }>;
  };
  expect(models.items.length).toBe(1);
  const modelId = models.items[0].id;
  expect(models.items[0].capabilities).toEqual(['navigation', 'x-probe-tow']);

  const instRes = await request.get(`/api/v1/robot-instances?filter[model_id]=${modelId}`, auth);
  const instances = (await instRes.json()) as {
    items: Array<{ id: string; serial_number: string; model_id: string }>;
  };
  expect(instances.items.length).toBe(1);
  expect(instances.items[0]).toMatchObject({ serial_number: serial, model_id: modelId });

  // ── 정리: 인스턴스(모델 선택 유지) → 모델 삭제 ────────────────────────────
  await rowByName(page, serial).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, serial)).toHaveCount(0);

  await rowByName(page, model).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, model)).toHaveCount(0);
});
