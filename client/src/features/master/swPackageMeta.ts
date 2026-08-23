/**
 * 소프트웨어 공용 상수/포맷 (TASK-058C) — 뷰와 업로드 다이얼로그가 공유한다.
 * (컴포넌트 파일에서 분리 — react-refresh/only-export-components.)
 */
import type { components } from '../../api/generated';

/** 배포 대상 장치 타입 — 서버 OpenAPI enum(`TargetDeviceType`)이 SSOT. */
export type SwTargetDeviceType = components['schemas']['TargetDeviceType'];

// Record 전수성: 서버 enum에 값이 추가/개명되면 gen:api 후 여기서 컴파일이
// 깨진다 — 수기 미러의 드리프트 창이 닫힘(#102 Sage).
const ALL_TARGETS: Record<SwTargetDeviceType, true> = {
  server: true,
  robot_controller: true,
  charger_fw: true,
};
export const SW_TARGET_DEVICE_TYPES = Object.keys(ALL_TARGETS) as [
  SwTargetDeviceType,
  ...SwTargetDeviceType[],
];

/** 릴리즈 빌드의 OS — 서버 OpenAPI enum(`ReleaseOs`)이 SSOT (0031). */
export type SwReleaseOs = components['schemas']['ReleaseOs'];

// 같은 전수성 규율. 서버가 OS 를 늘리면 여기서 컴파일이 깨진다.
const ALL_OS: Record<SwReleaseOs, true> = {
  linux: true,
  windows: true,
  macos: true,
};
export const SW_RELEASE_OS = Object.keys(ALL_OS) as [SwReleaseOs, ...SwReleaseOs[]];

/** `os_list`(`"linux,windows"`)를 화면이 쓰는 배열로 편다. 빈 문자열이면 빈 배열. */
export function parseOsList(osList: string): string[] {
  return osList ? osList.split(',') : [];
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/**
 * 설치본의 원격 상태 — **원장 어휘 그대로**다 (0038 CHECK).
 *
 * `Unresponsive` 는 **B46 이 세운 다섯째**다: agent 가 OS 프로세스 목록을 봐서
 * *"프로세스는 도는데 `Alive` 에 대답을 안 한다"*(무응답)를 *"아예 안 뜬다·못 닿는다"*
 * (`Unreachable`)와 가른다. 이 둘을 가른 뒤에야 **강제 종료**가 무응답에서만 열린다.
 */
export const SW_INSTANCE_STATES = [
  'Unknown',
  'Running',
  'Stopped',
  'Unresponsive',
  'Unreachable',
] as const;
export type SwInstanceState = (typeof SW_INSTANCE_STATES)[number];

export function asInstanceState(raw: string | null | undefined): SwInstanceState {
  return (SW_INSTANCE_STATES as readonly string[]).includes(raw ?? '')
    ? (raw as SwInstanceState)
    : 'Unknown';
}

/** 상태 칩의 색 — 상태를 숫자가 아니라 **형태로** 읽게 한다. */
export const SW_STATE_COLOR: Record<SwInstanceState, 'success' | 'default' | 'error' | 'warning'> =
  {
    Running: 'success',
    Stopped: 'default',
    // 무응답 = 프로세스는 살아 있는데 멎었다. `Unreachable`(못 닿음)과 같은 심각도라
    // 둘 다 붉게 두되, 가르는 것은 **라벨**이다 — 무응답에서만 강제 종료가 열린다.
    Unresponsive: 'error',
    Unreachable: 'error',
    Unknown: 'warning',
  };

/**
 * 이 호스트가 무엇인가 — 승인이 한 번 정한다 (0032).
 * 패키지의 `target_device_type`(배포 대상 라벨)과 **다른 층**이다.
 */
export const SW_HOST_KINDS = ['Server', 'Robot', 'Equipment'] as const;
export type SwHostKind = (typeof SW_HOST_KINDS)[number];

/** 화면이 보낼 수 있는 조작 — 서버 `VERBS` 와 같아야 한다. */
export const SW_CONTROL_VERBS = ['Start', 'Stop', 'Restart'] as const;
export type SwControlVerb = (typeof SW_CONTROL_VERBS)[number];

/** 한 조작이 지금 열려 있는가. `false` 면 **감추지 않고 흐리게 둔다**. */
export interface SwOpsGate {
  observe: boolean;
  install: boolean;
  start: boolean;
  stop: boolean;
  update: boolean;
}

/**
 * 상태 × 조작 — 시안 `design-context` §기동·정지의 최종표를 **원장 어휘 4종으로
 * 접은 것**이다.
 *
 * 닫힌 버튼을 감추지 않는 이유는 시안의 판단 그대로다: 버튼 자리가 흔들리면
 * 「정지」를 손이 기억하지 못한다.
 *
 * 여기 없는 둘 — **강제 종료**는 이제 `무응답`(B46) 에서 열리지만 이 표가 아니라
 * 화면에서 등급(`solution:forceStop`)·상태·개체 결속으로 가른다(아래). **제거**는
 * 원장 삭제일 뿐 agent 에 아무것도 안 묻는다 — 아직 계약이 없어 `*` 로 표시하고
 * 열지 않는다(있는 척하는 버튼이 없는 버튼보다 나쁘다).
 *
 * 강제 종료를 여기 안 넣는 이유 — 이 표는 *"지금 상태에서 말이 되는가"* 만 답하는데
 * 강제 종료는 **등급으로도**(developer 전용, Master #147) **개체 결속으로도**(로봇·설비에
 * 매인 것은 관제 질의 선행) 닫힌다. 그 셋을 한 함수에 섞으면 어느 쪽이 닫았는지 사유가
 * 안 나온다 — 그래서 화면이 세 가름을 각각 툴팁 사유로 편다(`SwInstancesPanel`).
 */
export function opsGate(state: SwInstanceState): SwOpsGate {
  switch (state) {
    case 'Running':
      // 이미 도는 것을 또 띄우지 않는다.
      return { observe: true, install: true, start: false, stop: true, update: true };
    case 'Stopped':
      return { observe: true, install: true, start: true, stop: false, update: true };
    case 'Unresponsive':
      // 프로세스는 살아 있으나 멎었다 (B46). 정상 조작(기동·정지·설치)은 무의미하고
      // — 답하지 않는 것에 대고 정지를 걸 수 없다 — **강제 종료**가 답인데 그것은
      // 이 표가 아니라 등급(`solution:forceStop`)으로 열린다. 여기선 질의만 둔다.
      return { observe: true, install: false, start: false, stop: false, update: false };
    case 'Unreachable':
      // **질의만 열어 둔다** — 끊긴 행이 화면으로 돌아오는 유일한 길이다(시안 A-6).
      return { observe: true, install: false, start: false, stop: false, update: false };
    default:
      // `Unknown` = 아무도 안 봤다. 물어보는 것이 첫 걸음이라 그 버튼이 강조된다.
      return { observe: true, install: true, start: true, stop: true, update: true };
  }
}

/** 닫힌 버튼이 **왜** 닫혔는지 — 툴팁이 이 키로 문구를 찾는다. */
export function opsReason(state: SwInstanceState, op: keyof SwOpsGate): string {
  if (state === 'Unresponsive') return 'unresponsive';
  if (state === 'Unreachable') return 'unreachable';
  if (state === 'Running' && op === 'start') return 'alreadyRunning';
  if (state === 'Stopped' && op === 'stop') return 'alreadyStopped';
  return 'unavailable';
}
