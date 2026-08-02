import { expect, test as setup } from '@playwright/test';
import { STORAGE_STATE, apiToken, loginAsAdmin } from './helpers';
import { forceDeletePath } from './fixtures';

/**
 * 인증 셋업 프로젝트 (#093 — 058B 리뷰 백로그: 로그인 1회화).
 *
 * 관리자 UI 로그인을 딱 1회 수행하고 세션(localStorage 토큰)을 storageState
 * 파일로 저장한다. chromium 프로젝트가 이 파일을 물려받아 모든 spec 이 로그인
 * 없이 바로 시작한다 — playwright.config.ts 의 projects/dependencies 참조.
 *
 * 주의: 토큰은 매 실행 시 새로 발급되지만 액세스 TTL 이 900s(서버
 * AUTH_ACCESS_TTL_SECS 기본값)이고 클라에 401→refresh 흐름이 없다 — 스위트
 * 총 소요가 15분에 근접하게 자라면 재로그인 전략(스펙 그룹별 setup 등)이 필요.
 */
setup('관리자 로그인 세션 저장', async ({ page }) => {
  await loginAsAdmin(page);
  await page.context().storageState({ path: STORAGE_STATE });
});

/**
 * 강제 삭제 경로 존재 확인 (#113, 이월 A3).
 *
 * 서버가 `--features test-support` 없이 떠 있으면 spec 의 뒷정리가 404 로
 * **조용히** 실패하고, 개발 DB 는 우리가 고치려던 그대로 다시 썩는다. 그 상태로
 * 40건을 통과시키는 것보다 여기서 세우는 게 낫다 — 셋업 프로젝트가 실패하면
 * 전 spec 이 실행되지 않는다.
 *
 * 존재하지 않는 uuid 로 찔러 본다: feature 가 있으면 204(멱등), 없으면 404.
 */
setup('테스트 지원 강제 삭제 경로 확인', async ({ request }) => {
  const token = await apiToken(request);
  const res = await request.delete(
    forceDeletePath('solutions', '00000000-0000-0000-0000-000000000000'),
    { headers: { Authorization: `Bearer ${token}` } },
  );
  expect(
    res.status(),
    [
      'Solution 서버에 test-support 강제 삭제 경로가 없다.',
      '이 경로 없이 E2E 를 돌리면 만들어진 데이터가 개발 DB 에 그대로 남는다.',
      '',
      '  cargo run -p probe-solution-server --bin solution-serve-test --features test-support,insecure-plaintext',
      '',
      '`solution-serve` 가 아니라 `solution-serve-test` 다 — 전자는 출하 바이너리라 이 경로가 없다.',
    ].join('\n'),
  ).toBe(204);
});
