/**
 * Triggers a browser download; shared by master-data JSON export and the solution's
 * integration reference table. Uses the same anchor-click idiom as `fleetExport.downloadCsv`.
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

/** Turns a user-given name into a file name part: path separators, quotes and control characters become `_`. */
export function fileNameSafe(name: string): string {
  const cleaned = name.replace(/[\\/:*?"<>|]|\p{Cc}/gu, '_').trim();
  return cleaned.length > 0 ? cleaned : 'export';
}
