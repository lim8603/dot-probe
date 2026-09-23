import { describe, expect, it } from 'vitest';
import { formatDate, formatDateTime } from './dateFormat';

describe('dateFormat', () => {
  it('pads to fixed width in local time', () => {
    const d = new Date(2026, 6, 5, 9, 3);
    expect(formatDate(d)).toBe('2026-07-05');
    expect(formatDateTime(d)).toBe('2026-07-05 09:03');
  });

  it('reads ISO strings and epoch numbers', () => {
    const d = new Date(2026, 11, 31, 23, 59);
    expect(formatDateTime(d.toISOString())).toBe('2026-12-31 23:59');
    expect(formatDate(d.getTime())).toBe('2026-12-31');
  });

  it('falls back to a dash for missing or unreadable values', () => {
    for (const v of [null, undefined, '', 'not-a-date']) {
      expect(formatDate(v)).toBe('—');
      expect(formatDateTime(v)).toBe('—');
    }
  });
});
