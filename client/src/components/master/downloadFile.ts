/**
 * 브라우저 다운로드 한 벌 — 기준정보 「내보내기」(JSON) 와 솔루션 연동 참조표가 같이 쓴다.
 * `fleetExport.downloadCsv` 와 같은 앵커 클릭 관용구. 파일 이름은 OS 가 못 쓰는 글자만 걷는다.
 */
export function downloadBlob(filename: string, blob: Blob): void {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  anchor.click();
  URL.revokeObjectURL(url);
}

export function downloadJson(filename: string, value: unknown): void {
  downloadBlob(filename, new Blob([JSON.stringify(value, null, 2)], { type: 'application/json' }));
}

/** 사람이 지은 이름을 파일 이름 조각으로 — 경로 구분자 · 따옴표 · 제어 문자만 `_`. */
export function fileNameSafe(name: string): string {
  const cleaned = name.replace(/[\\/:*?"<>|]|\p{Cc}/gu, '_').trim();
  return cleaned.length > 0 ? cleaned : 'export';
}
