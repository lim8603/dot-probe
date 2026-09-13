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
  /** 데모 월드 충전기 세 대 — IR `EQ-CH1..3` 순서와 같다(오버레이 배치가 가리킨다). */
  equipments: [`${DEMO}충전기-A`, `${DEMO}충전기-B`, `${DEMO}충전기-C`],
  map: `${DEMO}1층-레이아웃`,
  jobTemplate: `${DEMO}입고-이송`,
  payload: `${DEMO}표준-파렛트`,
  payloadSerial: `${DEMO}PL-0001`,
  workInstruction: `${DEMO}피킹-작업`,
  /** 라이브 데모 솔루션 (B11) — 배경 v1 + 밀크런 라우트 그래프를 핀한다. */
  solution: `${DEMO}1층-운영`,
} as const;

/**
 * 시뮬 플릿 결선용 로봇 개체 serial (B11, #113 실측 규칙).
 *
 * **`demo-` 접두사를 붙이지 않는 유일한 시드다** — 이 serial 은 fleet 런너가
 * 시뮬 로봇에 붙이는 이름(`fleet-serve` 의 `SIM-01`/`SIM-02`)과 문자 단위로
 * 같아야 관제의 기준정보 조인(B3)과 초기 위치 저장이 성립한다. 접두사를 붙여
 * "소유 표시"를 하면 그 순간 조인이 끊긴다.
 */
export const SIM_SERIALS = ['SIM-01', 'SIM-02'] as const;

/**
 * 데모 월드(라우트 그래프·영역·충전 도크)의 캐노니컬 자산 경로 — 리포 체크인
 * (`deploy/examples/demo-world.ir.json`). 시드(오버레이·월드팩)와 fleet 런너
 * (`WORLD_IR_PATH`)가 **같은 파일**을 읽는다: 데이터가 두 벌이면 관제의 계획
 * 경로(플릿이 아는 그래프)와 화면의 라우트 그래프(오버레이)가 조용히 어긋난다.
 */
export const DEMO_WORLD_IR = '../../deploy/examples/demo-world.ir.json';

/** 배경 v1 의 원본 도면 — ②에서 파이프라인 실소비를 검증한 예제 DXF. */
export const DEMO_BACKGROUND_DXF = '../../deploy/examples/auto-assembly-60x40.dxf';
