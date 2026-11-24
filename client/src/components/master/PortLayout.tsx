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
import { type PortDirection, type ContactOffset, directionOf, formatOffset } from './equipmentPortList';
import { fs } from '../../theme/tokens';

/** What one cell shows; the source differs by context (type cell, instance port, placement port). */
export interface PortView {
  label?: string | null;
  enabled: boolean;
  direction?: PortDirection | null;
  contact_offset?: ContactOffset | null;
}

/** Direction glyph (`dir-in`, `dir-out`, `dir-both` in icon-map). Shape and tooltip carry the meaning. */
export function PortDirectionGlyph({ direction }: { direction?: PortDirection | null }) {
  const { t } = useTranslation('solution');
  const d = directionOf(direction);
  const title = t(`port.directionOption.${d}`);
  const sx = { color: 'text.secondary', flex: 'none' } as const;
  if (d === 'In') return <DirIn fontSize="small" titleAccess={title} sx={sx} />;
  // `dir-out` mirrors `dir-in`: MUI draws the frame on the left, so flip it.
  if (d === 'Out') return <DirOut fontSize="small" titleAccess={title} sx={{ ...sx, transform: 'scaleX(-1)' }} />;
  return <SwapHoriz fontSize="small" titleAccess={title} sx={sx} />;
}

const HATCH = 'repeating-linear-gradient(135deg, transparent 0 4px, rgba(128,128,128,.25) 4px 6px)';

/**
 * The one port layout for every screen that shows ports, so a port looks the same everywhere.
 *
 * A `grid` cell array renders one board per level, a `list` renders rows. Screens differ
 * only in the row tail (`tailOf`).
 * Geometry always comes from the type's cell array: instance ports carry no position and
 * share keys with the type cells (ADR-066).
 *
 * Disabled cells: dashed border, hatching and a cross in the grid; dashed border,
 * strikethrough and "not used" in rows, never color alone. Selected cells are filled in the
 * grid and outlined in rows. Callers render the selected cells' properties directly below.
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
  /** Key to displayed values; falls back to the cell's own values (type editor). */
  viewOf?: (id: string) => PortView | undefined;
  /** Picked cells in pick order; callers treat the first key as representative. */
  selectedIds: string[];
  onSelectionChange: (ids: string[]) => void;
  /** Content at the end of a row; list mode only. */
  tailOf?: (id: string) => ReactNode;
  /** Cells filtered out; dimmed because grid cells cannot be hidden. */
  dimOf?: (id: string) => boolean;
  /** Turn off where direction has no meaning, such as robot load slots. */
  showDirection?: boolean;
  /** Selection gestures (shift range, ctrl multi-select) as a grid tooltip; only when editable. */
  showHelp?: boolean;
  testId?: string;
  rowTestId?: string;
}) {
  const { t } = useTranslation('solution');
  const levels = cellsByLevel(geometry);
  const matrix = cellMatrix(geometry);
  // Last directly clicked cell, the anchor for shift ranges. Header and drag picks do not move it.
  const anchor = useRef<{ r: number; c: number } | null>(null);
  // Drag start. A drag that moved swallows the following click, which would keep only the drop cell.
  const drag = useRef<{ r: number; c: number } | null>(null);
  const dragMoved = useRef(false);
  const isSelected = (id: string) => selectedIds.includes(id);
  const additive = (e: MouseEvent) => e.metaKey || e.ctrlKey;
  /** Handles a click on one cell; grid and list share the selection rules. */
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
    // Clicking the only picked cell again deselects it.
    onSelectionChange(selectedIds.length === 1 && isSelected(id) ? [] : [id]);
  };
  const tipOf = (id: string, view: PortView) =>
    [
      view.label ? `${id} · ${view.label}` : id,
      ...(showDirection ? [t(`port.directionOption.${directionOf(view.direction)}`)] : []),
      ...(showDirection && view.contact_offset ? [formatOffset(view.contact_offset) ?? ''] : []),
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
                  fontSize: fs.caption,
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
                <Typography variant="caption" color="probe.textFaint" sx={{ flex: 'none' }}>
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

  // Header cells select a whole level or row.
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
    fontSize: fs.micro,
    fontWeight: 700,
    color: on ? 'primary.main' : 'text.secondary',
    bgcolor: on ? 'action.selected' : 'transparent',
  });

  return (
    <Stack spacing={0.5} data-testid={testId} data-mode="grid">
      {/* A group of buttons, not a `grid`: a grid must hold rows of cells and move by arrow keys. */}
      <Box
        role="group"
        aria-label={t('cellArray.gridLabel')}
        title={showHelp ? t('cellArray.gridHelp') : undefined}
        onMouseLeave={() => {
          drag.current = null;
        }}
        sx={{ display: 'grid', gridTemplateColumns: template, gap: '2px', alignItems: 'center', width: 'fit-content' }}
      >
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
            sx={{ ...headSx(allOn(rowIds(r))), height: 26, justifyContent: 'flex-end', pr: '5px', fontSize: fs.micro }}
          >
            {rowLabel(line)}
          </ButtonBase>,
          ...line.cells.map((cell, col) => {
            if (!cell) {
              // Empty positions still take a cell so later columns stay aligned with the header.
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
                  fontSize: fs.badge,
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
    </Stack>
  );
}
