/**
 * 운영 현황 내보내기 (#122) — **보이는 범위**만 CSV 로 낸다.
 *
 * "전체 이력"이 아니다: 타임라인은 상한이 있고(`TIMELINE_LIMIT`) 되감기 창
 * 밖은 클라에 없다. 그래서 메뉴 문구도 범위를 말한다 — 서버 집계 export 는
 * 계약이 없다.
 */

/**
 * CSV 한 칸 이스케이프. 큰따옴표로 감싸는 조건은 구분자·따옴표·개행이고,
 * 안의 따옴표는 두 번 적는다(RFC 4180).
 */
export function csvCell(value: string): string {
  return /[",\r\n]/.test(value) ? `"${value.replace(/"/g, '""')}"` : value;
}

/** 헤더 + 행 → CSV 본문. 개행은 CRLF(엑셀이 기대하는 형태). */
export function toCsv(headers: string[], rows: string[][]): string {
  return [headers, ...rows].map((row) => row.map(csvCell).join(',')).join('\r\n');
}

/**
 * 브라우저 다운로드. BOM 을 붙이는 이유는 **엑셀이 UTF-8 CSV 를 기본으로
 * 못 알아보기 때문**이다 — 없으면 한글 헤더가 깨진 채로 열린다. 문자를 그대로
 * 적지 않고 이스케이프를 쓰는 이유는 눈에 보이지 않아서다.
 */
const BOM = '\uFEFF';

export function downloadCsv(filename: string, csv: string): void {
  const blob = new Blob([`${BOM}${csv}`], { type: 'text/csv;charset=utf-8;' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  anchor.click();
  URL.revokeObjectURL(url);
}
