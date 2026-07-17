import { test as setup } from '@playwright/test';
import { STORAGE_STATE, loginAsAdmin } from './helpers';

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
