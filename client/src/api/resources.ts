/**
 * `useCrudResource` 가 받을 수 있는 목록 리소스 세그먼트 (#097 C4 부분 조치).
 *
 * 경로가 생문자열이면 오타가 **런타임 404 로만** 드러난다 — #097 A1(HIGH)이
 * 정확히 그 형태였다(`/work-instruction-packs` ≠ `/work-instructions`).
 * 서버 목록 계약(ListSpec, `servers/solution/src/page.rs`)이 있는 세그먼트만
 * 등재한다 — 새 리소스는 서버 라우트 추가와 함께 여기 한 줄을 더하면 이후
 * 모든 오타가 컴파일에서 걸린다. (임시 경로 20여 곳의 전면 타입화 =
 * openapi paths 코드젠 전환은 별도 판단 — #117 세션 로그.)
 */
export const CRUD_RESOURCES = [
  'equipment-types',
  'equipments',
  'job-templates',
  'maps',
  'organizations',
  'payload-instances',
  'payloads',
  'protocols',
  'robot-instances',
  'robot-models',
  'solutions',
  'sw-instances',
  'sw-packages',
  'sw-releases',
  'users',
  'work-instructions',
] as const;

export type CrudResource = (typeof CRUD_RESOURCES)[number];
