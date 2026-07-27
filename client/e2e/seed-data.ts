/**
 * 고정 데모 시드의 이름들 (#115, 이월 A9).
 *
 * `seed.setup.ts` 가 이 이름으로 만들고, 읽기 spec 이 이 이름을 겨냥한다.
 * **테스트 파일이 아니라 여기에 두는 이유**: Playwright 는 테스트 파일이 다른
 * 테스트 파일을 import 하는 것을 거부한다(setup 도 테스트 파일이다).
 *
 * **왜 타임스탬프가 없는가.** 시안 대조는 같은 화면을 두 번 보는 일이다. 이름이
 * 실행마다 달라지면 두 번째 화면은 첫 번째와 다른 화면이고, 무엇이 바뀐 것인지
 * 사람이 매번 판별해야 한다.
 *
 * **왜 `e2e-` 가 아니라 `demo-` 인가.** 접두사가 소유를 정한다. `cleanup`
 * 픽스처와 `deploy/purge-test-data*.mjs` 는 `e2e-` 를 테스트 잔재로 보고 지운다.
 * 시드는 **남아야 하는 것**이므로 그 규칙 밖에 둔다 — 같은 접두사를 쓰면 정리가
 * 곧 시드 파괴다.
 */

/** 시드 소유 접두사. 정리 규칙(`e2e-`)과 겹치지 않아야 한다. */
export const DEMO = 'demo-';

export const SEED = {
  organization: `${DEMO}조직-1센터`,
  organizationCode: `${DEMO}ORG-1`,
  user: `${DEMO}operator`,
  robotModel: `${DEMO}AMR-500`,
  robotSerial: `${DEMO}SN-0001`,
  equipment: `${DEMO}충전기-A`,
  map: `${DEMO}1층-레이아웃`,
  jobTemplate: `${DEMO}입고-이송`,
  payload: `${DEMO}표준-파렛트`,
  payloadSerial: `${DEMO}PL-0001`,
  workInstruction: `${DEMO}피킹-작업`,
} as const;
