/**
 * 셀 배열(ADR-066 · Amendment 1) — 로봇 모델 「적재 자리」와 설비 타입 「포트 배열」이
 * 같이 쓰는 값의 순수 계산.
 *
 * 서버 probe-world `CellArray` 와 같은 규칙이다: 키는 `A1`(행 = 글자 · 열 = 1-based
 * 숫자), 단이 둘 이상이면 `A1-L2`. **셀은 지우지 않는다** — 배열은 늘 행 × 열 × 단
 * 전부를 들고, 못 쓰는 자리는 `enabled: false` 다(Master #190). 가감은 행 · 열 · 단
 * 단위뿐이고, 줄어들 때 사라지는 셀은 위치로 정해진다.
 *
 * 모드는 둘이다(TASK-187 S1): `grid` = 행 × 열 × 단 · `list` = 하나씩(키 `P1` …). `list`
 * 도 1행 × n열 × 1단으로 저장되므로 위치 규칙은 같고, 키와 화면만 다르다.
 */

import { type PortDirection, type PortOffset, isPortDirection, offsetOf } from './equipmentPortList';

export interface Cell {
  id: string;
  row: number;
  col: number;
  level: number;
  label?: string | null;
  enabled: boolean;
  /**
   * 설비 포트 칸만 드는 값 — 짐이 지나는 쪽. 개체 등록이 이 값을 그 개체의 포트로
   * 복사하고, 그 뒤로는 개체가 정본이다(ADR-066 Amendment 4 결정 24). 로봇 「적재
   * 자리」에는 뜻이 없어 화면에도 서지 않는다.
   */
  direction?: PortDirection | null;
  /** 설비 원점 기준 포트 위치(mm) — 위와 같이 설비 포트 칸만 든다. */
  offset?: PortOffset | null;
}

/** 칸이 드는 포트 값 — `updateCell` 이 고칠 수 있는 것과 같은 집합. */
export type CellPortValues = Pick<Cell, 'label' | 'enabled' | 'direction' | 'offset'>;

/** `grid` = 행 × 열 × 단 · `list` = 하나씩. */
export type CellMode = 'grid' | 'list';

export interface CellArray {
  rows: number;
  cols: number;
  levels: number;
  mode: CellMode;
  cells: Cell[];
}

/** 서버로 보내는 모양 — 격자면 `mode` 를 뺀다(서버의 캐노니컬과 같다). */
export type CellArrayJson = Omit<CellArray, 'mode'> & { mode?: CellMode };

const EMPTY_PORT_VALUES: Pick<Cell, 'direction' | 'offset'> = { direction: null, offset: null };

export const EMPTY_CELL_ARRAY: CellArray = { rows: 0, cols: 0, levels: 0, mode: 'grid', cells: [] };

/** 서버 `MAX` 는 없지만 화면이 그릴 수 있는 상한 — 격자 썸네일이 읽히는 크기. */
export const MAX_DIM = 26;

/** `0 → A`, `25 → Z`, `26 → AA` — 행 글자(스프레드시트 열 규칙). */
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

/** 서버 `CellArray::default_id` 와 같은 규칙. */
export function defaultCellId(row: number, col: number, level: number, levels: number): string {
  const base = `${rowLetters(row)}${col + 1}`;
  return levels > 1 ? `${base}-L${level + 1}` : base;
}

/** 서버 `CellArray::list_id` 와 같은 규칙 — `P1`, `P2` …. */
export function listCellId(col: number): string {
  return `P${col + 1}`;
}

function cellIdFor(mode: CellMode, row: number, col: number, level: number, levels: number): string {
  return mode === 'list' ? listCellId(col) : defaultCellId(row, col, level, levels);
}

/** 정규 배열 — 기본 키 · 전부 사용. */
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

/** 기하를 모를 때(타입을 못 읽었다) 키 순서대로 선 행 목록 — 칸 값은 부르는 쪽이 든다. */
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

/** 하나씩 `count` 칸 — 서버 `CellArray::from_list` 와 같다. */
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

/**
 * 서버 JSON → 배열. 모양이 어긋나면 빈 배열로 읽고, 옛 행(`enabled` 없음 · 셀 누락)은
 * **고쳐서** 읽는다 — 누락 자리는 기본 키로 채운다(저장 시 서버가 전수를 요구한다).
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
        offset: offsetOf(c.offset),
      });
    }
  }
  const base = fromDims(rows, cols, levels, mode);
  return {
    ...base,
    cells: base.cells.map((cell) => given.get(positionKey(cell.row, cell.col, cell.level)) ?? cell),
  };
}

function carry(cell: Cell, old: Cell, keepId: boolean): Cell {
  return {
    ...cell,
    id: keepId ? old.id : cell.id,
    label: old.label ?? null,
    enabled: old.enabled,
    direction: old.direction ?? null,
    offset: old.offset ?? null,
  };
}

/**
 * 행 · 열 · 단을 바꾼다. 남는 자리는 별칭 · 사용 여부 · 키를 지키고, 새 자리는 기본값이다.
 * 단이 1 ↔ 2 이상을 넘나들면 키 규칙(`-L{n}`)이 바뀌므로 **키만** 전부 다시 만든다.
 * 하나씩 배열은 늘 1행 · 1단이다 — 열(= 포트 수)만 움직인다.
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

/** 하나씩 배열의 포트 수를 바꾼다. */
export function resizeList(prev: CellArray, count: number): CellArray {
  return resizeCellArray({ ...prev, mode: 'list' }, 1, count, 1);
}

/**
 * 모드를 바꾼다 — 칸 수는 그대로이고 칸 값(별칭 · 사용 · 방향 · 오프셋)은 순서대로 옮긴다.
 * 키는 새 모드의 규칙으로 다시 난다(격자로 갈 때는 1행 × n열로 선다).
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

/** 한 셀의 별칭 · 사용 여부 · 방향 · 오프셋을 고친다(키 · 위치는 그대로). */
export function updateCell(arr: CellArray, id: string, patch: Partial<CellPortValues>): CellArray {
  return {
    ...arr,
    cells: arr.cells.map((c) => (c.id === id ? { ...c, ...patch } : c)),
  };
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

/** 단마다 행-우선 순서의 셀 — 격자 썸네일이 그리는 단위. */
export function cellsByLevel(arr: CellArray): Cell[][] {
  const out: Cell[][] = Array.from({ length: arr.levels }, () => []);
  const sorted = [...arr.cells].sort((a, b) => a.level - b.level || a.row - b.row || a.col - b.col);
  for (const cell of sorted) out[cell.level]?.push(cell);
  return out;
}

/**
 * 서버에 보낼 JSON — 비어 있는 별칭 · 방향 · 오프셋은 **키째로 뺀다**. 서버가 빈 값을
 * 캐노니컬 기본(방향 = `Both` · 오프셋 = 재본 적 없음)으로 읽으므로, `null` 을 실어
 * 보내면 「없음」을 값으로 굳히는 셈이 된다. 격자는 `mode` 도 뺀다.
 */
export function serializeCellArray(arr: CellArray): CellArrayJson {
  return {
    rows: arr.rows,
    cols: arr.cols,
    levels: arr.levels,
    ...(arr.mode === 'list' ? { mode: 'list' as const } : {}),
    cells: arr.cells.map(({ id, row, col, level, label, enabled, direction, offset }) => ({
      id,
      row,
      col,
      level,
      ...(label ? { label } : {}),
      enabled,
      ...(direction ? { direction } : {}),
      ...(offset ? { offset } : {}),
    })),
  };
}

/** 행렬 한 줄 — 한 (단, 행) 쌍이다. `cells[c]` 는 c+1 열이고, 비어 있을 수 있다. */
export interface CellMatrixRow {
  /** 0-based */
  level: number;
  /** 0-based */
  row: number;
  cells: (Cell | undefined)[];
}

/**
 * 격자를 **한 행렬**로 편다 — 단마다 판을 따로 두지 않는다(🧭 2026-09-20).
 *
 * 줄 순서는 **높은 단이 위**다(선반을 보는 대로). 한 단 안에서는 행이 A부터 내려간다 —
 * 모델은 행 · 열 · 단 셋인데 화면의 행렬은 둘이므로, (단, 행) 쌍 하나가 한 줄이 된다.
 * 시안도 같은 방식으로 편다(`mRowDefs`).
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

/** 행렬 좌표 두 점이 만드는 사각형 안의 칸 키 — 빈 자리는 건너뛴다. */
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
 * 고른 것에 새 키를 얹는다 — `additive` 면 없는 것만 더하고, 아니면 통째로 바꾼다.
 * 더하기에서 순서는 먼저 고른 것이 앞이다(속성 카드가 대표를 첫 키로 잡는다).
 */
export function mergeSelection(current: string[], next: string[], additive: boolean): string[] {
  if (!additive) return next;
  return current.concat(next.filter((id) => !current.includes(id)));
}
