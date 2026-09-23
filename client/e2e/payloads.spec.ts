import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';

/**
 * 운반물 Pattern B 실서버 E2E (TASK-058D).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 추적 타입 생성(instance_tracking=on) → 선택 시 개체 하위 목록 노출
 * → 개체 생성 → "운영" 딥링크 → API 로 payload_id 결속 확인 → 개체·타입 정리 →
 * 비추적 타입은 개체 목록 대신 안내(notTracked)만.
 *
 * 성공 판정은 토스트 대신 다이얼로그 닫힘 + 행 등장/소멸로 한다(연속 생성/삭제
 * 시 토스트가 겹쳐 쌓이는 strict 위반 회피).
 */

test('운반물 타입→개체 마스터-디테일 + 추적 게이팅 + 운영 링크', async ({ page, request, cleanup }) => {
  const tracked = 'e2e-tote';
  const untracked = 'e2e-box';
  const serial = 'e2e-PL-0001';
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  cleanup.track('payload-instances', serial);
  cleanup.track('payloads', tracked);
  cleanup.track('payloads', untracked);
  await cleanup.reclaim();
  await page.goto('/master/payloads');
  // `exact` — 미선택 안내("운반물를 선택하세요")도 heading 이라 부분일치로는
  // 목록 제목과 구분되지 않는다(#110 2단 마스터-디테일 이후).
  await expect(page.getByRole('heading', { name: '운반물', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 추적 타입 생성 (개체 추적 on) ─────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('운반물 타입 추가')).toBeVisible();
  await dialog.getByLabel('이름').fill(tracked);
  // 치수는 W · D · H 순서(🧭 6차 15) — D 가 서버 `length_mm` 이다.
  await dialog.getByRole('textbox', { name: 'W', exact: true }).fill('400');
  await dialog.getByRole('textbox', { name: 'D', exact: true }).fill('300');
  await dialog.getByRole('textbox', { name: 'H', exact: true }).fill('150');
  await dialog.getByLabel('중량 (kg)').fill('12.5');
  // 적재 방식 = 닫힌 어휘(ADR-074) — 콤보만, 「직접 입력…」 없음. 저장값은 코드, 화면은 라벨.
  await dialog.getByRole('combobox', { name: '적재 방식' }).click();
  await expect(page.getByRole('option', { name: '직접 입력…' })).toHaveCount(0);
  await page.getByRole('option', { name: '표준 슬롯 · 단일 적재' }).click();
  await dialog.getByLabel('개체를 시리얼로 추적').check();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // 선택 → 개체(인스턴스) 섹션 노출.
  await page.getByPlaceholder('이름으로 검색…').fill(tracked);
  await expect(rowByName(page, tracked)).toBeVisible();
  await page.getByRole('gridcell', { name: tracked, exact: true }).click();
  await expect(page.getByText('개체 (인스턴스)')).toBeVisible();
  // 상세 속성 = 치수 · 중량 · 적재 방식 (TASK-176 ⑧ · B69 이름).
  // 목록 「치수(mm)」 열 + 상세 값 — 둘 다 단위 없이(🧭 운반물 원장 #204).
  await expect(page.getByText('400 × 300 × 150', { exact: true })).toHaveCount(2);
  await expect(page.getByText('표준 슬롯 · 단일 적재')).toBeVisible();

  // ── 타입 편집 = 카드 인라인(TASK-180 S9 · 규칙 13) — 「편집」이 격자를 풀고 저장 막대가 닫는다.
  await expect(rowByName(page, tracked).getByRole('button', { name: '편집' })).toHaveCount(0);
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await page.getByLabel('중량 (kg)').fill('13');
  // 인식 방식(옛 「라벨 규칙」 · B69) = 종류 콤보(D5 · ADR-074) — 다섯 종류, 탈출구 없음.
  await page.getByRole('combobox', { name: '인식 방식' }).click();
  await expect(page.getByRole('option', { name: 'RFID 태그' })).toBeVisible();
  await page.getByRole('option', { name: 'QR', exact: true }).click();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('저장되었습니다.')).toBeVisible();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  // 정확 일치 — 목록 「규격」 칸(「… mm · 13 kg」)도 같은 글자를 든다.
  await expect(page.getByText('13 kg', { exact: true })).toBeVisible();
  await expect(page.getByText('QR', { exact: true })).toBeVisible();

  // ── 개체 생성 = 일괄 다이얼로그(접두어 · 시작 번호 · 수량 — TASK-176 ③, #189) ──
  // 상세 영역의 "추가" = 마지막. `0001` 로 적은 자릿수가 시리얼에 유지된다.
  await page.getByRole('button', { name: '추가' }).last().click();
  await expect(dialog.getByText('개체 추가 · ')).toBeVisible();
  await dialog.getByRole('textbox', { name: '시리얼 접두어', exact: true }).fill('e2e-PL-');
  await dialog.getByRole('textbox', { name: '시작 번호', exact: true }).fill('0001');
  await expect(dialog.getByTestId('batch-preview')).toContainText(serial);
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(page.getByText('개체 1개를 만들었습니다.')).toBeVisible();
  await expect(rowByName(page, serial)).toBeVisible();

  // 058D 리뷰 회귀: max_usage 는 서버가 int32 — 소수는 폼에서 막아야 한다
  // (서버까지 보내면 원인 불명 실패가 된다). 만든 뒤 편집에서 정한다.
  await rowByName(page, serial).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('개체 편집')).toBeVisible();
  await dialog.getByLabel('최대 사용횟수').fill('3.7');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('0 이상의 정수만 입력할 수 있습니다')).toBeVisible();

  await dialog.getByLabel('최대 사용횟수').fill('10');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();
  // 운반물 행의 「위치」는 값이다(🧭 5차) — 아직 본 적 없는 개체는 「위치 미확인」.
  await expect(rowByName(page, serial)).toContainText('위치 미확인');

  // ── API 확인: 개체가 이 타입에 결속됐다 ───────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const typesRes = await request.get(
    `/api/v1/payloads?filter[name]=${encodeURIComponent(tracked)}`,
    auth,
  );
  const types = (await typesRes.json()) as {
    items: Array<{ id: string; instance_tracking: boolean; length_mm: number | null; handling: string | null }>;
  };
  expect(types.items.length).toBe(1);
  expect(types.items[0].instance_tracking).toBe(true);
  expect(types.items[0]).toMatchObject({ width_mm: 400, length_mm: 300, handling: 'standard_single', weight_kg: 13, label_rule: 'qr' });
  const payloadId = types.items[0].id;
  const instRes = await request.get(
    `/api/v1/payload-instances?filter[payload_id]=${payloadId}`,
    auth,
  );
  const instances = (await instRes.json()) as {
    items: Array<{ serial_number: string; payload_id: string; max_usage: number | null }>;
  };
  expect(instances.items.length).toBe(1);
  expect(instances.items[0]).toMatchObject({
    serial_number: serial,
    payload_id: payloadId,
    max_usage: 10,
  });

  // ── 「타입 교체」(ADR-069 · TASK-180 S8): 추적하는 다른 타입으로 개체를 옮긴다 ──
  // 후보는 개체를 추적하는 타입만 — 타입으로만 운영하는 것은 목록에 서지 않는다.
  const otherTracked = 'e2e-tote-b';
  cleanup.track('payloads', otherTracked);
  const otherRes = await request.post('/api/v1/payloads', {
    ...auth,
    data: { name: otherTracked, instance_tracking: true, length_mm: 600, width_mm: 400, height_mm: 200, weight_kg: 5 },
  });
  expect(otherRes.status()).toBe(201);
  await rowByName(page, serial).getByRole('button', { name: '타입 교체' }).click();
  await expect(dialog.getByText('타입 교체', { exact: true })).toBeVisible();
  await expect(dialog.getByText(`${serial} 가 가리키는 타입을 바꿉니다`)).toBeVisible();
  await expect(dialog.getByRole('button', { name: '타입을 고르세요' })).toBeDisabled();
  const candidate = dialog.getByRole('radio', { name: new RegExp(otherTracked) });
  // W × D × H = width · length · height.
  await expect(candidate).toContainText('400 × 600 × 200 mm · 5 kg');
  await candidate.click();
  await dialog.getByRole('button', { name: '타입 교체' }).click();
  await expect(dialog).toBeHidden();
  await expect(rowByName(page, serial)).toHaveCount(0);

  const swappedRes = await request.get(
    `/api/v1/payload-instances?filter[serial_number]=${encodeURIComponent(serial)}`,
    auth,
  );
  const swapped = (await swappedRes.json()) as {
    items: Array<{ payload_id: string; type_swapped_from: { id: string; name: string } | null }>;
  };
  expect(swapped.items.length).toBe(1);
  expect(swapped.items[0].payload_id).not.toBe(payloadId);
  expect(swapped.items[0].type_swapped_from).toMatchObject({ id: payloadId, name: tracked });

  // ── 정리: 첫 타입 삭제(개체는 옮겨 갔다). 옮겨 간 개체와 둘째 타입은 cleanup 이 치운다.
  await rowByName(page, tracked).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, tracked)).toHaveCount(0);

  // ── 비추적 타입: 개체 목록 대신 안내만 ────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).first().click();
  await expect(dialog.getByText('운반물 타입 추가')).toBeVisible();
  await dialog.getByLabel('이름').fill(untracked);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(untracked);
  await expect(rowByName(page, untracked)).toBeVisible();
  await page.getByRole('gridcell', { name: untracked, exact: true }).click();
  await expect(page.getByText(/개체 추적을 하지 않습니다/)).toBeVisible();
  await expect(page.getByText('개체 (인스턴스)')).toHaveCount(0);

  // ── 정리: 비추적 타입 삭제 ────────────────────────────────────────────────
  await rowByName(page, untracked).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, untracked)).toHaveCount(0);
});
