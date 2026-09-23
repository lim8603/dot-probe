/**
 * 날짜 · 시각 표기 한 벌(#212 리뷰 R3 · 시안 「2026-07-05」 · 「2026-06-28 14:02」) — 자릿수가 고정이라 표의 세로선이
 * 맞고 좁은 칸에서도 잘리지 않는다. 로컬 시각 기준이며, 값이 없거나 읽히지 않으면 `—`.
 */
type DateInput = string | number | Date | null | undefined;

const pad = (n: number) => String(n).padStart(2, '0');

function toDate(value: DateInput): Date | null {
  if (value === null || value === undefined || value === '') return null;
  const date = value instanceof Date ? value : new Date(value);
  return Number.isNaN(date.getTime()) ? null : date;
}

/** `YYYY-MM-DD` */
export function formatDate(value: DateInput): string {
  const d = toDate(value);
  return d ? `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}` : '—';
}

/** `YYYY-MM-DD HH:mm` */
export function formatDateTime(value: DateInput): string {
  const d = toDate(value);
  return d ? `${formatDate(d)} ${pad(d.getHours())}:${pad(d.getMinutes())}` : '—';
}
