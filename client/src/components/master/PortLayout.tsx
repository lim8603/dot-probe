import { useRef, type MouseEvent, type ReactNode } from 'react';
import { Box, ButtonBase, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { DirIn, DirOut, SwapHoriz } from '../icons';
import {
  type CellArray,
  type CellMatrixRow,
  cellMatrix,
  cellsByLevel,
  mergeSelection,
  rectCellIds,
  rowLetters,
} from './cellArray';
import { type PortDirection, type PortOffset, directionOf, formatOffset } from './equipmentPortList';

/** 한 칸이 화면에 보이는 값 — 출처는 자리마다 다르다(타입 칸 · 개체 포트 · 배치 포트). */
export interface PortView {
  label?: string | null;
  enabled: boolean;
  direction?: PortDirection | null;
  offset?: PortOffset | null;
}

/** 방향 글리프 — `icon-map` §4 `dir-in` · `dir-out` · `dir-both`. 뜻은 도형과 툴팁이 든다. */
export function PortDirectionGlyph({ direction }: { direction?: PortDirection | null }) {
  const { t } = useTranslation('solution');
  const d = directionOf(direction);
  const title = t(`port.directionOption.${d}`);
  const sx = { color: 'text.secondary', flex: 'none' } as const;
  if (d === 'In') return <DirIn fontSize="small" titleAccess={title} sx={sx} />;
  // `dir-out` = `dir-in` 과 같은 오른쪽 틀 + 반대 화살표 — MUI 기본형은 틀이 왼쪽이라 뒤집는다.
  if (d === 'Out') return <DirOut fontSize="small" titleAccess={title} sx={{ ...sx, transform: 'scaleX(-1)' }} />;
  return <SwapHoriz fontSize="small" titleAccess={title} sx={sx} />;
}

const HATCH = 'repeating-linear-gradient(135deg, transparent 0 4px, rgba(128,128,128,.25) 4px 6px)';

/**
 * 포트 표시 조각 — 디자인 4차 M1 · M4 · M6 · M10 (P1 「같은 대상은 한 조각」).
 *
 * 모드 둘 · 자리 셋: 셀 배열이 `grid` 면 단마다 격자 한 판, `list` 면 행 목록이다. 타입 추가 ·
 * 설비 속성 · 편집기가 이 조각 하나를 쓰고, 자리마다 다른 것은 **꼬리**(행 끝 — 편집기 = 접점
 * 노드 · 설비 속성 = 규약)뿐이다. 기하는 늘 타입의 셀 배열에서 온다 — 개체 포트는 위치를
 * 들지 않고 키가 타입 칸과 같다(ADR-066 결정 4).
 *
 * 꺼진 칸 = 점선 + 빗금 + ✕(격자) / 점선 + 취소선 + 「사용 안 함」(행) — 색만으로 말하지 않는다.
 * 고른 칸 = 강조색 채움(격자) / 강조 테두리(행). 고른 칸의 속성은 부르는 쪽이 **바로 아래**에 둔다.
 */
export default function PortLayout({
  geometry,
  viewOf,
  selectedIds,
  onSelectionChange,
  tailOf,
  dimOf,
  showDirection = true,
  showHelp = false,
  testId,
  rowTestId,
}: {
  geometry: CellArray;
  /** 키 → 보이는 값. 없으면 칸 자체의 값(타입 추가)을 쓴다. */
  viewOf?: (id: string) => PortView | undefined;
  /** 고른 칸들 — 순서는 고른 차례다(부르는 쪽은 첫 키를 대표로 쓴다). */
  selectedIds: string[];
  onSelectionChange: (ids: string[]) => void;
  /** 행 끝에 붙는 것 — 행 목록에서만 선다. */
  tailOf?: (id: string) => ReactNode;
  /** 필터에 걸리지 않은 칸 — 흐리게(격자는 칸을 뺄 수 없다). */
  dimOf?: (id: string) => boolean;
  /** 로봇 적재 자리처럼 방향이 뜻이 없는 칸이면 끈다. */
  showDirection?: boolean;
  /**
   * 고르기 손짓을 적은 한 줄 — **고칠 수 있을 때만** 선다. 읽기 화면에서는 칸이 스스로
   * 말하고 안내 문장을 두지 않는다(디자인 4차 M1 · M6).
   */
  showHelp?: boolean;
  testId?: string;
  rowTestId?: string;
}) {
  const { t } = useTranslation('solution');
  const levels = cellsByLevel(geometry);
  const matrix = cellMatrix(geometry);
  // 마지막으로 **직접 고른** 칸 — shift 연속의 기준점이다. 머리칸 · 끌기로 고른 것은
  // 기준점을 옮기지 않는다(엑셀 계열의 관용구).
  const anchor = useRef<{ r: number; c: number } | null>(null);
  // 끌어서 고르는 동안의 시작점. 끌기가 실제로 움직였으면 뒤따르는 click 은 버린다
  // — 안 그러면 놓은 칸 하나만 남는다.
  const drag = useRef<{ r: number; c: number } | null>(null);
  const dragMoved = useRef(false);
  const isSelected = (id: string) => selectedIds.includes(id);
  const additive = (e: MouseEvent) => e.metaKey || e.ctrlKey;
  /** 한 칸을 누른 결과 — 고르기 규칙은 격자와 행 목록이 같다. */
  const clickCell = (id: string, at: { r: number; c: number } | null, e: MouseEvent) => {
    if (e.shiftKey && anchor.current && at) {
      onSelectionChange(rectCellIds(matrix, anchor.current.r, anchor.current.c, at.r, at.c));
      return;
    }
    if (at) anchor.current = at;
    if (additive(e)) {
      onSelectionChange(
        isSelected(id) ? selectedIds.filter((x) => x !== id) : selectedIds.concat(id),
      );
      return;
    }
    // 하나만 골라 둔 칸을 다시 누르면 닫힌다 — 선택 해제로 가는 길이 눈에 보이지 않았다.
    onSelectionChange(selectedIds.length === 1 && isSelected(id) ? [] : [id]);
  };
  const tipOf = (id: string, view: PortView) =>
    [
      view.label ? `${id} · ${view.label}` : id,
      ...(showDirection ? [t(`port.directionOption.${directionOf(view.direction)}`)] : []),
      ...(showDirection && view.offset ? [formatOffset(view.offset) ?? ''] : []),
      ...(view.enabled ? [] : [t('cellArray.disabledText')]),
    ].join(' · ');
  const nameOf = (id: string, off: boolean) => (off ? `${id} ${t('cellArray.disabledText')}` : id);

  if (geometry.mode === 'list') {
    return (
      <Stack spacing={0.5} data-testid={testId} data-mode="list">
        {levels.flat().map((cell) => {
          const view = viewOf?.(cell.id) ?? cell;
          const off = !view.enabled;
          const selected = isSelected(cell.id);
          const tail = tailOf?.(cell.id);
          return (
            <ButtonBase
              key={cell.id}
              data-testid={rowTestId}
              onClick={(e) => clickCell(cell.id, null, e)}
              aria-pressed={selected}
              aria-label={nameOf(cell.id, off)}
              title={tipOf(cell.id, view)}
              disableRipple
              sx={{
                height: 32,
                px: 1,
                gap: 1,
                width: '100%',
                justifyContent: 'flex-start',
                borderRadius: 1.5,
                border: 1,
                borderStyle: off ? 'dashed' : 'solid',
                borderColor: selected ? 'primary.main' : 'divider',
                bgcolor: selected ? 'action.selected' : 'transparent',
                opacity: dimOf?.(cell.id) ? 0.4 : 1,
              }}
            >
              {showDirection && <PortDirectionGlyph direction={view.direction} />}
              <Typography
                sx={{
                  fontFamily: 'monospace',
                  fontSize: 12,
                  fontWeight: 600,
                  flex: 'none',
                  textDecoration: off ? 'line-through' : 'none',
                }}
              >
                {cell.id}
              </Typography>
              <Typography variant="body2" color="text.secondary" noWrap sx={{ flex: 1, minWidth: 0, textAlign: 'left' }}>
                {view.label ?? ''}
              </Typography>
              {off && (
                <Typography variant="caption" color="text.disabled" sx={{ flex: 'none' }}>
                  {t('cellArray.disabledText')}
                </Typography>
              )}
              {tail != null && <Box sx={{ flex: 'none', display: 'flex', alignItems: 'center' }}>{tail}</Box>}
            </ButtonBase>
          );
        })}
      </Stack>
    );
  }

  // 머리칸 = 단 · 행을 고르는 손잡이다. 왼쪽 30px 는 시안 치수 그대로.
  const HEAD_W = 30;
  const template = `${HEAD_W}px repeat(${geometry.cols}, 46px)`;
  const rowLabel = (line: CellMatrixRow) =>
    geometry.rows > 1
      ? `${t('cellArray.levelLabel', { level: line.level + 1 })} ${rowLetters(line.row)}`
      : t('cellArray.levelLabel', { level: line.level + 1 });
  const colIds = (col: number) => rectCellIds(matrix, 0, col, matrix.length - 1, col);
  const rowIds = (r: number) => rectCellIds(matrix, r, 0, r, geometry.cols - 1);
  const allOn = (ids: string[]) => ids.length > 0 && ids.every(isSelected);
  const headSx = (on: boolean) => ({
    height: 18,
    minWidth: 0,
    borderRadius: '3px',
    fontSize: 9.5,
    fontWeight: 700,
    color: on ? 'primary.main' : 'text.secondary',
    bgcolor: on ? 'action.selected' : 'transparent',
  });

  return (
    <Stack spacing={0.5} data-testid={testId} data-mode="grid">
      <Box
        role="grid"
        aria-label={t('cellArray.gridLabel')}
        onMouseLeave={() => {
          drag.current = null;
        }}
        sx={{ display: 'grid', gridTemplateColumns: template, gap: '2px', alignItems: 'center', width: 'fit-content' }}
      >
        {/* 모서리 — 빈 칸이지만 자리를 지켜야 열이 머리와 맞는다. */}
        <Box sx={{ height: 18 }} />
        {Array.from({ length: geometry.cols }, (_, col) => (
          <ButtonBase
            key={`col-${col}`}
            data-testid="cell-col-head"
            onClick={(e) => onSelectionChange(mergeSelection(selectedIds, colIds(col), additive(e)))}
            title={t('cellArray.selectColumn', { col: col + 1 })}
            aria-label={t('cellArray.selectColumn', { col: col + 1 })}
            disableRipple
            sx={headSx(allOn(colIds(col)))}
          >
            {col + 1}
          </ButtonBase>
        ))}
        {matrix.map((line, r) => [
          <ButtonBase
            key={`head-${line.level}-${line.row}`}
            data-testid="cell-row-head"
            onClick={(e) => onSelectionChange(mergeSelection(selectedIds, rowIds(r), additive(e)))}
            title={t('cellArray.selectRow', { name: rowLabel(line) })}
            aria-label={t('cellArray.selectRow', { name: rowLabel(line) })}
            disableRipple
            sx={{ ...headSx(allOn(rowIds(r))), height: 26, justifyContent: 'flex-end', pr: '5px', fontSize: 10 }}
          >
            {rowLabel(line)}
          </ButtonBase>,
          ...line.cells.map((cell, col) => {
            if (!cell) {
              // 빈 자리도 칸을 차지한다 — 안 그러면 뒤 열이 머리와 어긋난다.
              return (
                <Box
                  key={`empty-${line.level}-${line.row}-${col}`}
                  sx={{ height: 26, borderRadius: '6px', border: 1, borderStyle: 'dashed', borderColor: 'divider', opacity: 0.4 }}
                />
              );
            }
            const view = viewOf?.(cell.id) ?? cell;
            const off = !view.enabled;
            const selected = isSelected(cell.id);
            return (
              <ButtonBase
                key={cell.id}
                data-testid={rowTestId}
                onClick={(e) => {
                  if (dragMoved.current) {
                    dragMoved.current = false;
                    return;
                  }
                  clickCell(cell.id, { r, c: col }, e);
                }}
                onMouseDown={(e) => {
                  if (e.shiftKey || additive(e)) return;
                  dragMoved.current = false;
                  drag.current = { r, c: col };
                }}
                onMouseEnter={() => {
                  if (!drag.current) return;
                  dragMoved.current = true;
                  onSelectionChange(rectCellIds(matrix, drag.current.r, drag.current.c, r, col));
                }}
                onMouseUp={() => {
                  drag.current = null;
                }}
                aria-pressed={selected}
                aria-label={nameOf(cell.id, off)}
                title={tipOf(cell.id, view)}
                sx={{
                  height: 26,
                  gap: 0.25,
                  borderRadius: '6px',
                  border: 1,
                  borderStyle: off ? 'dashed' : 'solid',
                  borderColor: selected ? 'primary.main' : 'divider',
                  bgcolor: selected ? 'primary.main' : off ? 'transparent' : 'background.paper',
                  color: selected ? 'primary.contrastText' : off ? 'text.disabled' : 'text.primary',
                  backgroundImage: off && !selected ? HATCH : 'none',
                  fontSize: 10.5,
                  fontFamily: 'monospace',
                  opacity: dimOf?.(cell.id) ? 0.4 : 1,
                }}
              >
                {off && <span aria-hidden>✕</span>}
                {cell.id}
              </ButtonBase>
            );
          }),
        ])}
      </Box>
      {showHelp && (
        <Typography variant="caption" color="text.disabled">
          {t('cellArray.gridHelp')}
        </Typography>
      )}
    </Stack>
  );
}
