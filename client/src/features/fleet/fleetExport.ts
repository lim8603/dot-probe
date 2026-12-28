/**
 * Operations panel export: writes only the **visible range** as CSV.
 *
 * This is not the full history. The timeline is capped (`TIMELINE_LIMIT`) and nothing outside
 * the rewind window is on the client, so the menu label names the range. There is no
 * server-side export contract.
 */

/**
 * Escapes one CSV cell: quotes it when it contains a separator, quote or newline, and doubles
 * inner quotes (RFC 4180).
 *
 * A cell that opens with a formula trigger (`=`, `+`, `-`, `@`, tab, CR) gets a leading `'`, since
 * the export carries text robots and upstream systems wrote (faults, order ids) and a spreadsheet
 * would evaluate it. A plain number such as `-12.5` is left as a number.
 */
export function csvCell(value: string): string {
  const safe = /^[=+\-@\t\r]/.test(value) && !/^[+-]?\d+(\.\d+)?$/.test(value) ? `'${value}` : value;
  return /[",\r\n]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
}

/** Joins header and rows into a CSV body with CRLF line breaks, as Excel expects. */
export function toCsv(headers: string[], rows: string[][]): string {
  return [headers, ...rows].map((row) => row.map(csvCell).join(',')).join('\r\n');
}

/**
 * UTF-8 byte order mark. Excel does not detect UTF-8 CSV without it and opens non-ASCII
 * headers garbled. Written as an escape because the character is invisible.
 */
const BOM = '\uFEFF';

/** Starts a browser download of `csv`, prefixed with the BOM. */
export function downloadCsv(filename: string, csv: string): void {
  const blob = new Blob([`${BOM}${csv}`], { type: 'text/csv;charset=utf-8;' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  anchor.click();
  URL.revokeObjectURL(url);
}
