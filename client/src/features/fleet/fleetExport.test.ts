import { describe, expect, it } from 'vitest';
import { csvCell, toCsv } from './fleetExport';

describe('csvCell', () => {
  it('leaves plain values as they are', () => {
    expect(csvCell('AMR-001')).toBe('AMR-001');
    expect(csvCell('작업 실패')).toBe('작업 실패');
  });

  it('quotes values containing a separator or newline', () => {
    expect(csvCell('a,b')).toBe('"a,b"');
    expect(csvCell('a\nb')).toBe('"a\nb"');
  });

  // Quoting without doubling inner quotes ends the cell early and shifts every later column.
  it('doubles inner quotes', () => {
    expect(csvCell('T-1: "link lost"')).toBe('"T-1: ""link lost"""');
  });

  // Faults and order ids come from robots and upstream systems; a spreadsheet evaluates a cell
  // that opens with a formula trigger.
  it('neutralises a leading formula trigger and leaves plain numbers alone', () => {
    expect(csvCell('=HYPERLINK("http://x","y")')).toBe('"\'=HYPERLINK(""http://x"",""y"")"');
    expect(csvCell('+1+1')).toBe("'+1+1");
    expect(csvCell('-12V_RAIL_FAULT')).toBe("'-12V_RAIL_FAULT");
    expect(csvCell('@SUM(A1:A2)')).toBe("'@SUM(A1:A2)");
    expect(csvCell('\tcmd')).toBe("'\tcmd");
    expect(csvCell('-12.5')).toBe('-12.5');
    expect(csvCell('+3')).toBe('+3');
  });
});

describe('toCsv', () => {
  it('joins header and rows with CRLF', () => {
    expect(toCsv(['시각', '로봇'], [['14:52', 'AMR-001'], ['14:47', 'AMR-002']])).toBe(
      '시각,로봇\r\n14:52,AMR-001\r\n14:47,AMR-002',
    );
  });

  it('keeps the header when there are no rows (an empty table, not an empty file)', () => {
    expect(toCsv(['시각', '로봇'], [])).toBe('시각,로봇');
  });
});
