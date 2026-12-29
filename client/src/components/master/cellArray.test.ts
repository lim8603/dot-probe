import { describe, expect, it } from 'vitest';

import {
  type CellArray,
  LOAD_SLOT_LIMITS,
  MAX_DIM,
  acceptedPayloads,
  cellMatrix,
  dimLimit,
  cellsByLevel,
  defaultCellId,
  mergeSelection,
  fromDims,
  fromList,
  parseCellArray,
  resizeCellArray,
  rectCellIds,
  resizeList,
  rowLetters,
  serializeCellArray,
  setAllPayloads,
  setCellMode,
  singleLoadSlot,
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
    expect(parseCellArray(null)).toEqual({ rows: 0, cols: 0, levels: 0, mode: 'grid', cells: [] });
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

  it('carries payload sensing through read, resize and save, and sends it only when set', () => {
    const read = parseCellArray({
      rows: 1,
      cols: 2,
      levels: 1,
      cells: [
        { id: 'A1', row: 0, col: 0, level: 0, senses_payload: true },
        { id: 'A2', row: 0, col: 1, level: 0, senses_payload: 'yes' },
      ],
    });
    expect(read.cells[0].senses_payload).toBe(true);
    expect(read.cells[1].senses_payload, 'only a true boolean senses').toBe(false);
    const grown = resizeCellArray(read, 1, 3, 1);
    expect(grown.cells[0].senses_payload).toBe(true);
    const json = serializeCellArray(grown);
    expect(json.cells[0]).toMatchObject({ id: 'A1', senses_payload: true });
    expect(json.cells[1]).not.toHaveProperty('senses_payload');
    expect(json.cells[2]).not.toHaveProperty('senses_payload');
  });

  // A robot slot names the payload types it takes; saving a model must not forget them.
  it('carries slot payload types through read, resize, mode switch and save, and sends them only when set', () => {
    const pallet = '11111111-1111-4111-8111-111111111111';
    const tray = '22222222-2222-4222-8222-222222222222';
    const read = parseCellArray({
      rows: 1,
      cols: 2,
      levels: 1,
      cells: [
        { id: 'A1', row: 0, col: 0, level: 0, payload_ids: [pallet, tray] },
        { id: 'A2', row: 0, col: 1, level: 0, payload_ids: [7, '', pallet] },
      ],
    });
    expect(read.cells[0].payload_ids).toEqual([pallet, tray]);
    expect(read.cells[1].payload_ids, 'only non-empty strings are ids').toEqual([pallet]);

    const grown = resizeCellArray(read, 1, 3, 1);
    expect(grown.cells[0].payload_ids).toEqual([pallet, tray]);
    expect(grown.cells[2].payload_ids ?? []).toEqual([]);
    expect(setCellMode(grown, 'list').cells[0].payload_ids).toEqual([pallet, tray]);

    const json = serializeCellArray(grown);
    expect(json.cells[0]).toMatchObject({ id: 'A1', payload_ids: [pallet, tray] });
    expect(json.cells[1]).toMatchObject({ id: 'A2', payload_ids: [pallet] });
    // Empty means any payload, which the server writes as a missing field.
    expect(json.cells[2]).not.toHaveProperty('payload_ids');
  });

  it('reads the payload types a robot takes as the server does: an enabled slot naming none takes any', () => {
    const pallet = '11111111-1111-4111-8111-111111111111';
    const tray = '22222222-2222-4222-8222-222222222222';
    let arr = updateCell(fromDims(1, 3, 1), 'A1', { payload_ids: [pallet] });
    expect(acceptedPayloads(arr), 'A2 and A3 name none').toBeNull();
    arr = updateCell(arr, 'A2', { payload_ids: [tray, pallet] });
    arr = updateCell(arr, 'A3', { enabled: false });
    expect(acceptedPayloads(arr)).toEqual([pallet, tray]);
    expect(acceptedPayloads(updateCell(fromDims(1, 1, 1), 'A1', { enabled: false })), 'no usable slot').toEqual([]);
  });

  it('gives every slot the same payload types, disabled ones too, without sharing one list', () => {
    const pallet = '11111111-1111-4111-8111-111111111111';
    const arr = updateCell(fromDims(1, 3, 1), 'A3', { enabled: false, payload_ids: ['x'] });
    const same = setAllPayloads(arr, [pallet]);
    expect(same.cells.map((c) => c.payload_ids)).toEqual([[pallet], [pallet], [pallet]]);
    expect(same.cells[2].enabled).toBe(false);
    expect(same.cells[0].payload_ids).not.toBe(same.cells[1].payload_ids);
    expect(setAllPayloads(same, []).cells.every((c) => c.payload_ids?.length === 0)).toBe(true);
  });

  // Turning multi-load off leaves one slot; it keeps what the model took.
  it('collapses to one slot without losing the payload types the model took', () => {
    const pallet = '11111111-1111-4111-8111-111111111111';
    const tray = '22222222-2222-4222-8222-222222222222';
    const one = updateCell(fromDims(1, 1, 1), 'A1', { label: '데크', payload_ids: [pallet] });
    expect(singleLoadSlot(one)).toEqual(one);
    expect(singleLoadSlot(fromDims(0, 0, 0))).toEqual(fromDims(1, 1, 1));

    let many = updateCell(fromDims(2, 1, 1), 'A1', { payload_ids: [pallet] });
    many = updateCell(many, 'B1', { payload_ids: [tray] });
    const collapsed = singleLoadSlot(many);
    expect(collapsed).toMatchObject({ rows: 1, cols: 1, levels: 1 });
    expect(collapsed.cells).toHaveLength(1);
    expect(collapsed.cells[0]).toMatchObject({ id: 'A1', enabled: true, payload_ids: [pallet, tray] });
    expect(singleLoadSlot(updateCell(many, 'B1', { payload_ids: [] })).cells[0].payload_ids ?? []).toEqual([]);
  });

  // Port cells declare direction and offset, which registration copies to the instance's ports.
  it('carries a port cell direction and offset through read, resize and save', () => {
    const read = parseCellArray({
      rows: 1,
      cols: 2,
      levels: 1,
      cells: [
        { id: 'A1', row: 0, col: 0, level: 0, direction: 'In', contact_offset: { x: 0, y: -300, z: 900 } },
        { id: 'A2', row: 0, col: 1, level: 0, direction: '비스듬히', contact_offset: { x: 1, y: 2 } },
      ],
    });
    expect(read.cells[0].direction).toBe('In');
    expect(read.cells[0].contact_offset).toEqual({ x: 0, y: -300, z: 900 });
    // Unknown directions and partial coordinates read as none, as on the server.
    expect(read.cells[1].direction).toBeNull();
    expect(read.cells[1].contact_offset).toBeNull();

    // Growing the columns keeps each surviving cell's direction and offset.
    const grown = resizeCellArray(read, 1, 3, 1);
    expect(grown.cells[0].direction).toBe('In');
    expect(grown.cells[0].contact_offset).toEqual({ x: 0, y: -300, z: 900 });
    expect(grown.cells[2].direction).toBeNull();

    const json = serializeCellArray(grown);
    expect(json.cells[0]).toEqual({
      id: 'A1',
      row: 0,
      col: 0,
      level: 0,
      enabled: true,
      direction: 'In',
      contact_offset: { x: 0, y: -300, z: 900 },
    });
    // Empty values are omitted; sending `null` would pin "none" as a value.
    expect(json.cells[1]).toEqual({ id: 'A2', row: 0, col: 1, level: 0, enabled: true });
  });

  it('carries where a robot slot sits and its faces through read, resize, levels, mode switch and save', () => {
    const place = { body_offset: { x_mm: -350, y_mm: 0, z_mm: 620 }, transfer_mrad: [1_571, -1_571] };
    const stored = {
      rows: 1,
      cols: 2,
      levels: 1,
      cells: [
        { id: 'A1', row: 0, col: 0, level: 0, enabled: true },
        { id: 'rear', row: 0, col: 1, level: 0, enabled: true, ...place },
      ],
    };
    const read = parseCellArray(stored);
    expect(serializeCellArray(read)).toEqual(stored);
    const rear = (arr: CellArray) => serializeCellArray(arr).cells.find((c) => c.col === 1 && c.level === 0);
    expect(rear(updateCell(read, 'rear', { label: 'back' }))).toMatchObject({ label: 'back', ...place });
    expect(rear(resizeCellArray(read, 2, 3, 1))).toMatchObject({ id: 'rear', ...place });
    expect(rear(resizeCellArray(read, 1, 2, 2))).toMatchObject({ id: 'A2-L1', ...place });
    expect(rear(setCellMode(read, 'list'))).toMatchObject({ id: 'P2', ...place });
    expect(rear(setAllPayloads(read, ['p-1']))).toMatchObject(place);
  });

  it('keeps the place of a model with one slot, and leaves it unmeasured where several collapse into one', () => {
    const place = { body_offset: { x_mm: 100, y_mm: 0, z_mm: 500 }, transfer_mrad: [0] };
    const one = updateCell(fromDims(1, 1, 1), 'A1', place);
    expect(singleLoadSlot(one).cells[0]).toMatchObject(place);
    const collapsed = serializeCellArray(singleLoadSlot(updateCell(fromDims(1, 2, 1), 'A1', place))).cells[0];
    expect(collapsed).not.toHaveProperty('body_offset');
    expect(collapsed).not.toHaveProperty('transfer_mrad');
  });

  it('reads a place only when all three axes are there, zeros included, and each face once', () => {
    const read = (cell: object) =>
      parseCellArray({ rows: 1, cols: 1, levels: 1, cells: [{ id: 'A1', row: 0, col: 0, level: 0, ...cell }] }).cells[0];
    expect(read({ body_offset: { x_mm: 1, y_mm: 2 } }).body_offset).toBeNull();
    expect(read({ body_offset: { x_mm: 0, y_mm: 0, z_mm: 0 } }).body_offset).toEqual({ x_mm: 0, y_mm: 0, z_mm: 0 });
    expect(read({ transfer_mrad: [1_571, 1_571, 'left'] }).transfer_mrad).toEqual([1_571]);
  });

  // `0, 0, 0` is a measurement at the contact node, not "never measured".
  it('keeps a zero offset as a measurement', () => {
    const arr = updateCell(fromDims(1, 1, 1), 'A1', { contact_offset: { x: 0, y: 0, z: 0 } });
    expect(serializeCellArray(arr).cells[0].contact_offset).toEqual({ x: 0, y: 0, z: 0 });
  });

  // A list is one row of P1 ... and cell values follow in order when switching modes.
  it('lays a list out as one row of P1 … and switches mode without losing cell values', () => {
    const list = fromList(3);
    expect(list).toMatchObject({ rows: 1, cols: 3, levels: 1, mode: 'list' });
    expect(list.cells.map((c) => c.id)).toEqual(['P1', 'P2', 'P3']);
    expect(serializeCellArray(list).mode).toBe('list');
    expect(serializeCellArray(fromDims(1, 1, 1)).mode).toBeUndefined();
    const reread = parseCellArray(serializeCellArray(list));
    expect(reread.mode).toBe('list');
    expect(reread.cells.map((c) => c.id)).toEqual(['P1', 'P2', 'P3']);

    const grown = resizeList(updateCell(list, 'P2', { label: '출구' }), 4);
    expect(grown.cells.map((c) => c.id)).toEqual(['P1', 'P2', 'P3', 'P4']);
    expect(grown.cells[1].label).toBe('출구');
    expect(resizeList(grown, 0).cells).toEqual([]);

    const grid = setCellMode(grown, 'grid');
    expect(grid).toMatchObject({ rows: 1, cols: 4, levels: 1, mode: 'grid' });
    expect(grid.cells.map((c) => c.id)).toEqual(['A1', 'A2', 'A3', 'A4']);
    expect(grid.cells[1].label).toBe('출구');
    expect(setCellMode(fromDims(2, 2, 1), 'list').cells.map((c) => c.id)).toEqual(['P1', 'P2', 'P3', 'P4']);
  });
});

describe('flattening the grid into one matrix', () => {
  it('higher levels come first, and within a level rows run down from A', () => {
    const arr = fromDims(2, 3, 2);
    const matrix = cellMatrix(arr);
    // Level 2's two rows first, then level 1's: four lines of three columns.
    expect(matrix.map((m) => [m.level, m.row])).toEqual([
      [1, 0],
      [1, 1],
      [0, 0],
      [0, 1],
    ]);
    expect(matrix.every((m) => m.cells.length === 3)).toBe(true);
    expect(matrix[0]?.cells.every((c) => c?.level === 1)).toBe(true);
  });

  it('a rectangle selection gives the keys inside the box of two points, in either direction', () => {
    const matrix = cellMatrix(fromDims(1, 3, 2));
    const forward = rectCellIds(matrix, 0, 0, 1, 1);
    const backward = rectCellIds(matrix, 1, 1, 0, 0);
    expect(forward).toHaveLength(4);
    expect(new Set(backward)).toEqual(new Set(forward));
  });

  it('skips holes: a coordinate without a cell yields no key', () => {
    const arr = fromDims(1, 3, 1);
    const holed = { ...arr, cells: arr.cells.filter((c) => c.col !== 1) };
    expect(rectCellIds(cellMatrix(holed), 0, 0, 0, 2)).toHaveLength(2);
  });

  it('an additive selection keeps order without duplicates; a plain one replaces', () => {
    expect(mergeSelection(['A1', 'B1'], ['B1', 'C1'], true)).toEqual(['A1', 'B1', 'C1']);
    expect(mergeSelection(['A1', 'B1'], ['C1'], false)).toEqual(['C1']);
  });
});

describe('dimLimit', () => {
  it('holds a robot\'s load slots to eight rows and columns and four levels', () => {
    expect(dimLimit('rows', LOAD_SLOT_LIMITS)).toBe(8);
    expect(dimLimit('cols', LOAD_SLOT_LIMITS)).toBe(8);
    expect(dimLimit('levels', LOAD_SLOT_LIMITS)).toBe(4);
  });

  it('leaves an equipment port array at the drawing limit', () => {
    expect(dimLimit('rows')).toBe(MAX_DIM);
    expect(dimLimit('levels')).toBe(MAX_DIM);
  });
});
