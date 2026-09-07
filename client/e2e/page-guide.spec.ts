import { expect, test } from './fixtures';

/**
 * 페이지 안내 「?」 + 우측 드로어 (TASK-176 · 디자인 2차 A 판단 C).
 *
 * ① 소프트웨어 페이지 = 못 본 공지가 있어 「?」에 점 → 열면 공지가 맨 위 절 → 닫고
 *    새로고침해도 점은 다시 뜨지 않는다(localStorage).
 * ② 로봇 페이지 = 공지가 없어 점 없음 → 열면 리드미 절이 보이고, 본문에서 걷어 낸
 *    인스턴스 캡션은 본문에 없다.
 * ③ 설정 페이지 = 같은 자리 · 같은 드로어.
 */

test('소프트웨어 — 못 본 공지 점 → 드로어 → 본 뒤엔 점이 사라진다', async ({ page }) => {
  await page.goto('/master/sw-packages');
  await page.evaluate(() => localStorage.removeItem('probe.pageGuideSeen'));
  await page.reload();

  const guide = page.getByRole('button', { name: '페이지 안내' });
  await expect(guide).toBeVisible();
  await expect(page.getByTestId('page-guide-unread')).toBeVisible();

  await guide.click();
  const body = page.getByTestId('page-guide-body');
  await expect(body.getByText('세 층')).toBeVisible();
  await expect(body.getByText('공지').first()).toBeVisible();
  // 닫기는 Escape 로 — 이 페이지는 알림 토스트(z-index 가 드로어보다 위)의 「닫기」가
  // 드로어 머리와 같은 자리에 떠서 클릭이 가로채인다(실측 #192).
  await expect(page.getByTestId('page-guide-drawer').getByRole('button', { name: '닫기' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(body).toBeHidden();
  await expect(page.getByTestId('page-guide-unread')).toHaveCount(0);

  await page.reload();
  await expect(page.getByRole('button', { name: '페이지 안내' })).toBeVisible();
  await expect(page.getByTestId('page-guide-unread')).toHaveCount(0);
});

test('로봇 — 공지 없는 페이지는 점이 없고, 캡션은 본문이 아니라 드로어에 있다', async ({ page }) => {
  await page.goto('/master/robots');
  await expect(page.getByRole('button', { name: '페이지 안내' })).toBeVisible();
  await expect(page.getByTestId('page-guide-unread')).toHaveCount(0);
  await expect(page.getByText('실물 로봇 개체를 등록합니다', { exact: false })).toHaveCount(0);

  await page.getByRole('button', { name: '페이지 안내' }).click();
  const body = page.getByTestId('page-guide-body');
  await expect(body.getByText('모델과 인스턴스')).toBeVisible();
  await expect(body.getByText('적재 자리')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(body).toBeHidden();
});

test('설정 — 제목 오른쪽 같은 자리의 「?」가 같은 드로어를 연다', async ({ page }) => {
  await page.goto('/settings');
  await expect(page.getByRole('heading', { name: '설정', exact: true })).toBeVisible();
  await page.getByRole('button', { name: '페이지 안내' }).click();
  const body = page.getByTestId('page-guide-body');
  await expect(body.getByText('무엇을 정하나')).toBeVisible();
  await expect(body.getByText('관제 보존 값과 다르다')).toBeVisible();
});
