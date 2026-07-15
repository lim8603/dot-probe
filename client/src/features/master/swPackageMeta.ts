/**
 * SW 패키지 공용 상수/포맷 (TASK-058C) — 뷰와 업로드 다이얼로그가 공유한다.
 * (컴포넌트 파일에서 분리 — react-refresh/only-export-components.)
 */

/** 배포 대상 장치 타입 — deploy 호환성 검사(S-SOL-05)가 문자열 일치라 상수로 통일. */
export const SW_TARGET_DEVICE_TYPES = ['server', 'robot_controller', 'charger_fw'] as const;

export function formatFileSize(bytes: number): string {
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
