/**
 * Pure helpers for cell arrays: robot model load slots and equipment type port arrays.
 *
 * Mirrors the server's `CellArray` in probe-world. Keys are `A1` (row letter, 1-based
 * column) with `-L2` appended when there is more than one level. Cells are never removed:
 * an array always holds rows x columns x levels, and unusable cells are `enabled: false`.
 * Resizing works per row, column or level, and position decides which cells drop.
 *
 * Two modes: `grid` (rows x columns x levels) and `list` (one by one, keys `P1` ...).
 * A list is stored as 1 row x n columns x 1 level, so position rules are shared and only
 * keys and presentation differ. See ADR-066.
 */

import { type PortDirection, type ContactOffset, isPortDirection, offsetOf } from './equipmentPortList';
import { facesMrad, facesText } from './robotFaces';

/**
 * Where a robot slot sits, in mm from the centre of the body to the surface its payload rests on:
 * `x` ahead, `y` to the left, `z` up from the floor.
 */
export interface BodyOffset {
  x_mm: number;
  y_mm: number;
  z_mm: number;
}

export interface Cell {
  id: string;
  row: number;
  col: number;
  level: number;
  label?: string | null;
  enabled: boolean;
  /**
   * Port cells only: the side loads pass through. Registering an equipment instance copies
   * it to the instance's port, which owns it from then on. Meaningless for robot load slots.
   */
  direction?: PortDirection | null;
  /** Port position in mm from its contact node (ADR-094); port cells only. */
  contact_offset?: ContactOffset | null;
  /** Whether the equipment senses a payload at this port (ADR-085); port cells only. */
  senses_payload?: boolean;
  /**
   * Robot slots only: the payload types this slot takes, by payload id. Empty or missing
   * means any payload. See ADR-086.
   */
  payload_ids?: string[];
  /** Robot slots only; missing means not measured, read as the body's centre. See ADR-115. */
  body_offset?: BodyOffset | null;
  /**
   * Robot slots only: the faces the slot's payload passes through, in mrad from the heading,
   * counter-clockwise. Empty or missing means every transfer face of the model. See ADR-115.
   */
  transfer_mrad?: number[];
  /**
   * The faces as typed while a form edits them, never sent. A text half typed says no angles yet,
   * and must neither be lost on moving to another slot nor saved as something else.
   */
  faces_typed?: string;
}

/** Values a cell carries besides its key and position; the same set `updateCell` may change. */
export type CellPortValues = Pick<
  Cell,
  | 'label'
  | 'enabled'
  | 'direction'
  | 'contact_offset'
  | 'senses_payload'
  | 'payload_ids'
  | 'body_offset'
  | 'transfer_mrad'
  | 'faces_typed'
>;

/** `grid` = rows x columns x levels, `list` = one by one. */
export type CellMode = 'grid' | 'list';

export interface CellArray {
  rows: number;
  cols: number;
  levels: number;
  mode: CellMode;
  cells: Cell[];
}

/** Wire shape sent to the server; grids omit `mode`, matching the server's canonical form. */
export type CellArrayJson = Omit<CellArray, 'mode'> & { mode?: CellMode };

const EMPTY_PORT_VALUES: Pick<Cell, 'direction' | 'contact_offset'> = { direction: null, contact_offset: null };

export const EMPTY_CELL_ARRAY: CellArray = { rows: 0, cols: 0, levels: 0, mode: 'grid', cells: [] };

/** Largest dimension the UI draws; the server has no limit, but thumbnails stop being readable beyond it. */
export const MAX_DIM = 26;

/** One limit per axis; an axis left out takes `MAX_DIM`. */
export type DimLimits = Partial<Record<'rows' | 'cols' | 'levels', number>>;

/** A robot's load slots: a deck holds at most eight rows and columns, stacked four high. */
export const LOAD_SLOT_LIMITS: DimLimits = { rows: 8, cols: 8, levels: 4 };

/** The largest count `dim` may take under `limits`. */
export function dimLimit(dim: 'rows' | 'cols' | 'levels', limits?: DimLimits): number {
  return Math.min(limits?.[dim] ?? MAX_DIM, MAX_DIM);
}

/** Row letters in spreadsheet order: `0 -> A`, `25 -> Z`, `26 -> AA`. */
export function rowLetters(index: number): string {
  let i = index;
  let out = '';
  for (;;) {
    out = String.fromCharCode(65 + (i % 26)) + out;
    if (i < 26) break;
    i = Math.floor(i / 26) - 1;
  }
  return out;
}

/** Mirrors the server's `CellArray::default_id`. */
export function defaultCellId(row: number, col: number, level: number, levels: number): string {
  const base = `${rowLetters(row)}${col + 1}`;
  return levels > 1 ? `${base}-L${level + 1}` : base;
}

/** Mirrors the server's `CellArray::list_id`: `P1`, `P2`, ... */
function listCellId(col: number): string {
  return `P${col + 1}`;
}

function cellIdFor(mode: CellMode, row: number, col: number, level: number, levels: number): string {
  return mode === 'list' ? listCellId(col) : defaultCellId(row, col, level, levels);
}

/** Regular array with default keys, all cells enabled. */
export function fromDims(rows: number, cols: number, levels: number, mode: CellMode = 'grid'): CellArray {
  const cells: Cell[] = [];
  if (rows > 0 && cols > 0 && levels > 0) {
    for (let row = 0; row < rows; row += 1) {
      for (let col = 0; col < cols; col += 1) {
        for (let level = 0; level < levels; level += 1) {
          cells.push({
            id: cellIdFor(mode, row, col, level, levels),
            row,
            col,
            level,
            enabled: true,
            ...EMPTY_PORT_VALUES,
          });
        }
      }
    }
  }
  return { rows, cols, levels, mode, cells };
}

/** Rows in key order for when the geometry is unknown; the caller supplies cell values. */
export function listGeometryOf(ids: string[]): CellArray {
  const depth = ids.length > 0 ? 1 : 0;
  return {
    rows: depth,
    cols: ids.length,
    levels: depth,
    mode: 'list',
    cells: ids.map((id, col) => ({ id, row: 0, col, level: 0, enabled: true })),
  };
}

/** `count` cells laid out one by one; mirrors the server's `CellArray::from_list`. */
export function fromList(count: number): CellArray {
  const depth = count > 0 ? 1 : 0;
  return fromDims(depth, count, depth, 'list');
}

function positionKey(row: number, col: number, level: number): string {
  return `${row}:${col}:${level}`;
}

function asNonNegativeInt(value: unknown): number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0 ? value : 0;
}

function asIdList(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((v): v is string => typeof v === 'string' && v !== '') : [];
}

function bodyOffsetOf(value: unknown): BodyOffset | null {
  if (typeof value !== 'object' || value === null) return null;
  const { x_mm, y_mm, z_mm } = value as Record<string, unknown>;
  const whole = (v: unknown): v is number => Number.isInteger(v);
  return whole(x_mm) && whole(y_mm) && whole(z_mm) ? { x_mm, y_mm, z_mm } : null;
}

function asAngles(value: unknown): number[] {
  return Array.isArray(value) ? [...new Set(value.filter((v): v is number => Number.isInteger(v)))] : [];
}

/**
 * Parses server JSON into an array.
 *
 * A malformed value reads as an empty array. Legacy rows (no `enabled`, missing cells) are
 * repaired with default keys, because saving requires every cell.
 */
export function parseCellArray(value: unknown): CellArray {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return EMPTY_CELL_ARRAY;
  const raw = value as Record<string, unknown>;
  const mode: CellMode = raw.mode === 'list' ? 'list' : 'grid';
  const rows = asNonNegativeInt(raw.rows);
  const cols = asNonNegativeInt(raw.cols);
  const levels = asNonNegativeInt(raw.levels);
  if (rows === 0 || cols === 0 || levels === 0) return { ...EMPTY_CELL_ARRAY, mode };
  const given = new Map<string, Cell>();
  if (Array.isArray(raw.cells)) {
    for (const item of raw.cells) {
      if (typeof item !== 'object' || item === null) continue;
      const c = item as Record<string, unknown>;
      const row = asNonNegativeInt(c.row);
      const col = asNonNegativeInt(c.col);
      const level = asNonNegativeInt(c.level);
      if (row >= rows || col >= cols || level >= levels) continue;
      given.set(positionKey(row, col, level), {
        id: typeof c.id === 'string' && c.id.trim() ? c.id : cellIdFor(mode, row, col, level, levels),
        row,
        col,
        level,
        label: typeof c.label === 'string' && c.label ? c.label : null,
        enabled: c.enabled !== false,
        direction: isPortDirection(c.direction) ? c.direction : null,
        contact_offset: offsetOf(c.contact_offset),
        senses_payload: c.senses_payload === true,
        payload_ids: asIdList(c.payload_ids),
        body_offset: bodyOffsetOf(c.body_offset),
        transfer_mrad: asAngles(c.transfer_mrad),
      });
    }
  }
  const base = fromDims(rows, cols, levels, mode);
  return {
    ...base,
    cells: base.cells.map((cell) => given.get(positionKey(cell.row, cell.col, cell.level)) ?? cell),
  };
}

/**
 * `old` moved to the position of `cell`. Everything it holds goes along unnamed, so a value added
 * to {@link Cell} later is not lost when an array changes shape.
 */
function carry(cell: Cell, old: Cell, keepId: boolean): Cell {
  return { ...old, id: keepId ? old.id : cell.id, row: cell.row, col: cell.col, level: cell.level };
}

/**
 * Changes rows, columns and levels. Surviving cells keep label, enabled flag and key; new
 * cells get defaults. Crossing between one and several levels changes the key rule
 * (`-L{n}`), so only the keys are regenerated. Lists stay 1 row x 1 level and only the
 * column count (port count) moves.
 */
export function resizeCellArray(prev: CellArray, rows: number, cols: number, levels: number): CellArray {
  const clamp = (n: number) => Math.max(0, Math.min(MAX_DIM, Math.floor(n)));
  const nextCols = clamp(cols);
  const list = prev.mode === 'list';
  const nextRows = list ? (nextCols > 0 ? 1 : 0) : clamp(rows);
  const nextLevels = list ? (nextCols > 0 ? 1 : 0) : clamp(levels);
  const base = fromDims(nextRows, nextCols, nextLevels, prev.mode);
  const suffixChanged = !list && (prev.levels > 1) !== (nextLevels > 1);
  const byPos = new Map(prev.cells.map((c) => [positionKey(c.row, c.col, c.level), c]));
  return {
    ...base,
    cells: base.cells.map((cell) => {
      const old = byPos.get(positionKey(cell.row, cell.col, cell.level));
      return old ? carry(cell, old, !suffixChanged) : cell;
    }),
  };
}

/** Changes the port count of a list array. */
export function resizeList(prev: CellArray, count: number): CellArray {
  return resizeCellArray({ ...prev, mode: 'list' }, 1, count, 1);
}

/**
 * Switches mode. The cell count stays; labels, enabled flags, directions and offsets move
 * over in order and keys follow the new mode's rule (a grid becomes 1 row x n columns).
 */
export function setCellMode(prev: CellArray, mode: CellMode): CellArray {
  if (prev.mode === mode) return prev;
  const ordered = [...prev.cells].sort((a, b) => a.level - b.level || a.row - b.row || a.col - b.col);
  const count = ordered.length;
  const next = mode === 'list' ? fromList(count) : fromDims(count > 0 ? 1 : 0, count, count > 0 ? 1 : 0);
  return {
    ...next,
    cells: next.cells.map((cell, index) => {
      const old = ordered[index];
      return old ? carry(cell, old, false) : cell;
    }),
  };
}

/** Updates one cell's values; key and position stay. */
export function updateCell(arr: CellArray, id: string, patch: Partial<CellPortValues>): CellArray {
  return {
    ...arr,
    cells: arr.cells.map((c) => (c.id === id ? { ...c, ...patch } : c)),
  };
}

/** Gives every slot, disabled ones too, the same payload types; each cell gets its own copy. */
export function setAllPayloads(arr: CellArray, ids: string[]): CellArray {
  return { ...arr, cells: arr.cells.map((c) => ({ ...c, payload_ids: [...ids] })) };
}

/**
 * The payload ids a robot's enabled slots take between them, or `null` when they take any.
 *
 * Mirrors the server's `CellArray::accepted_payloads`: an enabled slot naming none takes any
 * payload, a disabled slot takes nothing, and no enabled slot at all takes nothing.
 */
export function acceptedPayloads(arr: CellArray): string[] | null {
  const ids: string[] = [];
  for (const cell of arr.cells) {
    if (!cell.enabled) continue;
    const own = cell.payload_ids ?? [];
    if (own.length === 0) return null;
    for (const id of own) if (!ids.includes(id)) ids.push(id);
  }
  return ids;
}

/**
 * The one slot a model has with multi-load off.
 *
 * A single slot is kept as it is. Several collapse into `A1`, which takes what the model
 * took before so turning the switch off does not widen or empty what the robot may carry. Its
 * place and faces are left out: nothing says which of the former slots the one left stands for.
 */
export function singleLoadSlot(arr: CellArray): CellArray {
  if (arr.rows === 1 && arr.cols === 1 && arr.levels === 1 && arr.cells.length === 1) return arr;
  const one = fromDims(1, 1, 1);
  if (arr.cells.length === 0) return one;
  const accepted = acceptedPayloads(arr);
  return {
    ...one,
    cells: one.cells.map((cell) => ({
      ...cell,
      enabled: accepted === null || accepted.length > 0,
      payload_ids: accepted ?? [],
    })),
  };
}

/** A slot's faces as its field shows them: what is being typed, else the stored angles in degrees. */
export function slotFacesText(cell: Cell): string {
  return cell.faces_typed ?? facesText(cell.transfer_mrad ?? []);
}

/** Whether what was typed for a slot's faces cannot be saved. */
export function facesRefused(cell: Cell): boolean {
  return cell.faces_typed !== undefined && facesMrad(cell.faces_typed) === null;
}

export interface CellArraySummary {
  count: number;
  enabled: number;
  disabled: number;
}

export function summarizeCellArray(arr: CellArray): CellArraySummary {
  const enabled = arr.cells.filter((c) => c.enabled).length;
  return { count: arr.cells.length, enabled, disabled: arr.cells.length - enabled };
}

/** Cells per level in row-major order, the unit a grid thumbnail draws. */
export function cellsByLevel(arr: CellArray): Cell[][] {
  const out: Cell[][] = Array.from({ length: arr.levels }, () => []);
  const sorted = [...arr.cells].sort((a, b) => a.level - b.level || a.row - b.row || a.col - b.col);
  for (const cell of sorted) out[cell.level]?.push(cell);
  return out;
}

/**
 * JSON for the server. Empty labels, directions and offsets are omitted rather than sent
 * as `null`: the server reads a missing value as the canonical default (direction `Both`,
 * offset never measured), while `null` would pin "none" as a value. Grids omit `mode`.
 */
export function serializeCellArray(arr: CellArray): CellArrayJson {
  return {
    rows: arr.rows,
    cols: arr.cols,
    levels: arr.levels,
    ...(arr.mode === 'list' ? { mode: 'list' as const } : {}),
    cells: arr.cells.map(
      ({
        id,
        row,
        col,
        level,
        label,
        enabled,
        direction,
        contact_offset,
        senses_payload,
        payload_ids,
        body_offset,
        transfer_mrad,
      }) => ({
        id,
        row,
        col,
        level,
        ...(label ? { label } : {}),
        enabled,
        ...(direction ? { direction } : {}),
        ...(contact_offset ? { contact_offset } : {}),
        ...(senses_payload ? { senses_payload } : {}),
        ...(payload_ids && payload_ids.length > 0 ? { payload_ids } : {}),
        ...(body_offset ? { body_offset } : {}),
        ...(transfer_mrad && transfer_mrad.length > 0 ? { transfer_mrad } : {}),
      }),
    ),
  };
}

/** One matrix line for a (level, row) pair; `cells[c]` is column c+1 and may be empty. */
export interface CellMatrixRow {
  /** 0-based. */
  level: number;
  /** 0-based. */
  row: number;
  cells: (Cell | undefined)[];
}

/**
 * Flattens the grid into a single matrix instead of one board per level.
 *
 * Higher levels come first, as a shelf is seen; within a level rows run from A down.
 * The model has three axes but the matrix two, so each (level, row) pair is one line.
 */
export function cellMatrix(arr: CellArray): CellMatrixRow[] {
  const out: CellMatrixRow[] = [];
  for (let level = arr.levels - 1; level >= 0; level -= 1) {
    for (let row = 0; row < arr.rows; row += 1) {
      const cells: (Cell | undefined)[] = Array.from({ length: arr.cols }, (_, col) =>
        arr.cells.find((c) => c.level === level && c.row === row && c.col === col),
      );
      out.push({ level, row, cells });
    }
  }
  return out;
}

/** Keys inside the rectangle spanned by two matrix points; empty positions are skipped. */
export function rectCellIds(
  matrix: CellMatrixRow[],
  r0: number,
  c0: number,
  r1: number,
  c1: number,
): string[] {
  const ids: string[] = [];
  for (let r = Math.min(r0, r1); r <= Math.max(r0, r1); r += 1) {
    const line = matrix[r];
    if (!line) continue;
    for (let c = Math.min(c0, c1); c <= Math.max(c0, c1); c += 1) {
      const cell = line.cells[c];
      if (cell) ids.push(cell.id);
    }
  }
  return ids;
}

/**
 * Adds `next` to the current selection when `additive`, otherwise replaces it.
 * Earlier picks stay first because the property card treats the first key as representative.
 */
export function mergeSelection(current: string[], next: string[], additive: boolean): string[] {
  if (!additive) return next;
  return current.concat(next.filter((id) => !current.includes(id)));
}
