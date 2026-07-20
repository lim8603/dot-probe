/**
 * SW 패키지 공용 상수/포맷 (TASK-058C) — 뷰와 업로드 다이얼로그가 공유한다.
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

export function formatFileSize(bytes: number): string {
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
