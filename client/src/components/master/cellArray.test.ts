import { describe, expect, it } from 'vitest';

import {
  cellsByLevel,
  defaultCellId,
  fromDims,
  parseCellArray,
  resizeCellArray,
  rowLetters,
  serializeCellArray,
  summarizeCellArray,
  updateCell,
} from './cellArray';

describe('cellArray', () => {
  it('names cells like the server — row letter, 1-based column, level suffix only when stacked', () => {
    expect(rowLetters(0)).toBe('A');
    expect(rowLetters(25)).toBe('Z');
    expect(rowLetters(26)).toBe('AA');
    expect(defaultCellId(0, 0, 0, 1)).toBe('A1');
    expect(defaultCellId(1, 2, 1, 2)).toBe('B3-L2');
    expect(fromDims(2, 2, 1).cells.map((c) => c.id)).toEqual(['A1', 'A2', 'B1', 'B2']);
    expect(fromDims(1, 2, 2).cells.map((c) => c.id)).toEqual(['A1-L1', 'A1-L2', 'A2-L1', 'A2-L2']);
  });

  it('repairs old rows on read: missing enabled reads as true, dropped cells come back', () => {
    const parsed = parseCellArray({
      rows: 2,
      cols: 1,
      levels: 1,
      cells: [{ id: 'A1', row: 0, col: 0, level: 0, label: '좌' }],
    });
    expect(parsed.cells).toHaveLength(2);
    expect(parsed.cells[0]).toMatchObject({ id: 'A1', label: '좌', enabled: true });
    expect(parsed.cells[1]).toMatchObject({ id: 'B1', enabled: true });
    expect(parseCellArray(null)).toEqual({ rows: 0, cols: 0, levels: 0, cells: [] });
    expect(parseCellArray({ rows: 1, cols: 1, levels: 0 }).cells).toEqual([]);
  });

  it('resizes by whole rows/cols/levels, keeping label and enabled by position', () => {
    let arr = fromDims(2, 2, 1);
    arr = updateCell(arr, 'B2', { label: '고장', enabled: false });
    const grown = resizeCellArray(arr, 3, 2, 1);
    expect(grown.cells).toHaveLength(6);
    expect(grown.cells.find((c) => c.id === 'B2')).toMatchObject({ label: '고장', enabled: false });
    expect(grown.cells.find((c) => c.id === 'C1')).toMatchObject({ enabled: true });

    // A second level changes the key rule, so keys are regenerated but state survives.
    const stacked = resizeCellArray(grown, 3, 2, 2);
    expect(stacked.cells.map((c) => c.id)).toContain('B2-L1');
    expect(stacked.cells.find((c) => c.id === 'B2-L1')).toMatchObject({ label: '고장', enabled: false });

    // Shrinking drops the last row — there is no per-cell deletion.
    const shrunk = resizeCellArray(stacked, 1, 2, 2);
    expect(shrunk.cells.every((c) => c.row === 0)).toBe(true);
    expect(shrunk.cells).toHaveLength(4);
  });

  it('summarises usable positions and groups cells by level for the thumbnail', () => {
    let arr = fromDims(1, 3, 2);
    arr = updateCell(arr, 'A2-L2', { enabled: false });
    expect(summarizeCellArray(arr)).toEqual({ count: 6, enabled: 5, disabled: 1 });
    const levels = cellsByLevel(arr);
    expect(levels).toHaveLength(2);
    expect(levels[1].map((c) => c.id)).toEqual(['A1-L2', 'A2-L2', 'A3-L2']);
  });

  it('serialises without empty labels', () => {
    const arr = updateCell(fromDims(1, 2, 1), 'A1', { label: '왼쪽' });
    const json = serializeCellArray(arr);
    expect(json.cells[0]).toEqual({ id: 'A1', row: 0, col: 0, level: 0, label: '왼쪽', enabled: true });
    expect(json.cells[1]).toEqual({ id: 'A2', row: 0, col: 1, level: 0, enabled: true });
  });
});
