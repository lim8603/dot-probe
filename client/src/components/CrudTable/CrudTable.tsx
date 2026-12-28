import { createContext, useContext, useMemo, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { Alert, Box, Button, Toolbar, Typography } from '@mui/material';
import { Add as AddIcon, DeleteOutline as DeleteIcon, Edit as EditIcon } from '../icons';
import RowIconButton from './RowIconButton';
import {
  DataGrid,
  type GridColDef,
  type GridPaginationModel,
  type GridSortModel,
} from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CountChip from '../CountChip';

// DataGrid slotProps accept no extra overlay props by default; module augmentation registers the
// props our overlay takes (safer than a cast).
declare module '@mui/x-data-grid' {
  interface NoRowsOverlayPropsOverrides {
    title?: string;
  }
}

/** Latest handlers and row predicates the action cell reads, kept apart from the column array identity. */
interface RowActions {
  onEdit?: (id: string | number) => void;
  onDelete?: (id: string | number) => void;
  rowActions?: (row: Record<string, unknown>) => ReactNode;
  editableRow?: (row: Record<string, unknown>) => boolean;
  deletableRow?: (row: Record<string, unknown>) => boolean;
  deleteBlockedReason?: (row: Record<string, unknown>) => string | null | undefined;
}

const RowActionsContext = createContext<RowActions>({});

/**
 * Edit/delete icon cell. Handlers come through context so the column definition (renderCell)
 * does not depend on handler identity: inline lambdas passed as props still leave the column
 * array stable, and DataGrid does not reinitialise its column state.
 *
 * Clicks do not propagate to the row, so in a master-detail (`onRowClick`) the edit and delete
 * icons do not also toggle the selection and close the detail panel.
 */
function RowActionsCell({ id, row }: { id: string | number; row: Record<string, unknown> }) {
  const { t } = useTranslation('common');
  const actions = useContext(RowActionsContext);
  // A blocked delete drops its colour and the **tooltip carries the reason** (never colour alone).
  // Kinds that can never be deleted (system-provided, "All") are disabled the same way rather than
  // leaving an empty slot, because an empty slot cannot say why. A disabled button fires no
  // events, so the tooltip wraps a `span`.
  const deleteReason = actions.deleteBlockedReason?.(row) ?? null;
  const deleteDisabled =
    deleteReason !== null || (actions.deletableRow ? !actions.deletableRow(row) : false);
  return (
    <Box
      className="crud-row-actions"
      sx={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 0.5, height: '100%' }}
    >
      {actions.rowActions?.(row)}
      {actions.onEdit && (
        <RowIconButton
          title={t('action.edit')}
          disabled={actions.editableRow ? !actions.editableRow(row) : false}
          onClick={(e) => {
            e.stopPropagation();
            actions.onEdit?.(id);
          }}
        >
          <EditIcon />
        </RowIconButton>
      )}
      {actions.onDelete && (
        <RowIconButton
          title={t('action.delete')}
          tooltip={deleteReason ?? undefined}
          color="error"
          disabled={deleteDisabled}
          onClick={(e) => {
            e.stopPropagation();
            actions.onDelete?.(id);
          }}
        >
          <DeleteIcon />
        </RowIconButton>
      )}
    </Box>
  );
}

export interface CrudTableProps<T extends { id: string | number }> {
  /** Table title. When omitted no title element renders (a sub-list whose parent already has a title). */
  title?: string;
  /** DataGrid column definitions. */
  columns: GridColDef[];
  /** Data rows, in the view's own domain type. */
  rows: readonly T[];
  /** Create button click; the button is hidden when not given (the caller decides RBAC). */
  onAdd?: () => void;
  /** Edit button click; hidden from the action column when not given. */
  onEdit?: (id: string | number) => void;
  /** Delete button click; hidden from the action column when not given. */
  onDelete?: (id: string | number) => void;
  /**
   * Row actions shown before edit and delete (such as "Swap"), built with `RowIconButton`. Actions
   * gather in one "Actions" column so rows do not wobble.
   */
  rowActions?: (row: T) => ReactNode;
  /** Number of icons `rowActions` renders; sets the action column width (default 1). */
  rowActionCount?: number;
  /** Per-row edit permission; false disables the edit icon (for example a soft-deleted row). */
  editableRow?: (row: T) => boolean;
  /** Per-row delete permission; false disables the delete icon (for example your own account). */
  deletableRow?: (row: T) => boolean;
  /** Why a delete is blocked. A value disables the button and becomes its tooltip. */
  deleteBlockedReason?: (row: T) => string | null | undefined;
  /** Total row count for server-side pagination; when given, pagination runs on the server. */
  rowCount?: number;
  /** Loading state. */
  loading?: boolean;
  /** Controlled pagination; internal state when not given. */
  paginationModel?: GridPaginationModel;
  onPaginationModelChange?: (model: GridPaginationModel) => void;
  /**
   * Controlled sort. Giving `onSortModelChange` switches the grid to server sorting, which orders the
   * whole list across pages, the numbers inside text by value. The grid then skips its own sort, so
   * a column `sortComparator` has no effect on a server-sorted list.
   */
  sortModel?: GridSortModel;
  onSortModelChange?: (model: GridSortModel) => void;
  /** Toolbar slot for filter inputs and the like. */
  toolbarSlot?: ReactNode;
  /**
   * Where the create button goes instead of the toolbar: the tab row of a detail card, when a tab
   * names this list. `null` while that place is not mounted yet, so the button does not show in the
   * toolbar first and then jump. A toolbar left with nothing to show is not drawn.
   */
  addSlot?: HTMLElement | null;
  /** Row click; when given, rows become clickable (master-detail reference selection). */
  onRowClick?: (id: string | number) => void;
  /** Currently selected row id; highlights that row (use with `onRowClick`). */
  selectedRowId?: string | number | null;
  /** Empty-state title; a shared default when omitted. Each list says **what** is missing. */
  emptyTitle?: string;
  /**
   * A person narrowed the list with a filter: an empty list then says nothing matches the filter
   * (`useCrudGridModels` fills this in).
   */
  narrowed?: boolean;
  /**
   * Why the read behind `rows` failed. The table then says so above the rows, with a retry, and
   * claims neither a count nor an empty list: a list that could not be read is not an empty one.
   */
  failure?: string | null;
  onRetry?: () => void;
  /** Count badge next to the title: how big the list is has to sit next to the title to be read. */
  titleBadge?: number;
  /** One slot right of the title, where the page guide "?" (`PageGuide`) goes. */
  titleAdornment?: ReactNode;
  /**
   * Header of an untitled sub-list (an instance table): title, count and narrowing chips share **one
   * line** with "+ Add".
   */
  header?: ReactNode;
  /**
   * Fills the height the parent gives (the left list of a two-column master-detail). Defaults to
   * `autoHeight`, taking only as much as its rows, which fits the page flow.
   */
  fillHeight?: boolean;
}

/**
 * Shown instead of blank DataGrid space when the list has no rows.
 *
 * Having it in this one place gives **every master data screen** the same empty state right
 * after installation; attached per view, some would always be left blank. It is a single faint
 * line; the "+ Add" next to it says what to do next.
 */
function CrudNoRows({ title }: { title?: string }) {
  const { t } = useTranslation('common');
  return (
    <Typography variant="body2" sx={{ p: 3, textAlign: 'center', fontWeight: 600, color: 'probe.textFaint' }}>
      {title ?? t('empty.title')}
    </Typography>
  );
}

/**
 * CRUD table: MUI DataGrid plus a toolbar (title, filter slot, create button) and edit/delete
 * icon buttons at the end of each row. Server paging and sorting are wired through controlled
 * props, typically from `useCrudResource`.
 */
export default function CrudTable<T extends { id: string | number }>({
  title,
  columns,
  rows,
  onAdd,
  onEdit,
  onDelete,
  rowActions,
  rowActionCount = 1,
  editableRow,
  deletableRow,
  deleteBlockedReason,
  rowCount,
  loading = false,
  paginationModel,
  onPaginationModelChange,
  sortModel,
  onSortModelChange,
  toolbarSlot,
  addSlot,
  onRowClick,
  selectedRowId,
  emptyTitle,
  narrowed = false,
  failure = null,
  onRetry,
  titleBadge,
  titleAdornment,
  header,
  fillHeight = false,
}: CrudTableProps<T>) {
  const { t } = useTranslation('common');
  const [internalPagination, setInternalPagination] = useState<GridPaginationModel>({
    page: 0,
    pageSize: 20,
  });
  const controlledPagination = paginationModel !== undefined;
  const serverSorting = onSortModelChange !== undefined;

  // DataGrid requires a stable `columns` reference: a fresh array per render forces it to
  // re-initialize column state every state tick. Handlers and row predicates travel through context
  // even as inline lambdas, so the memo depends only on whether they exist.
  const hasEdit = onEdit !== undefined;
  const hasDelete = onDelete !== undefined;
  const hasRowActions = rowActions !== undefined;
  const gridColumns: GridColDef[] = useMemo(() => {
    if (!hasEdit && !hasDelete && !hasRowActions) return columns;
    const actionColumn: GridColDef = {
      // The last column has a name, not an empty header over the trash icons.
      field: '_actions',
      headerName: t('action.actions'),
      // Header and icons centred, the same in every list.
      align: 'center',
      headerAlign: 'center',
      // 28 px per icon plus a 4 px gap; 24 px of cell padding.
      width: 24 + 32 * ((hasRowActions ? rowActionCount : 0) + (hasEdit ? 1 : 0) + (hasDelete ? 1 : 0)),
      sortable: false,
      filterable: false,
      disableColumnMenu: true,
      renderCell: (params) => (
        <RowActionsCell id={params.row.id} row={params.row as Record<string, unknown>} />
      ),
    };
    return [...columns, actionColumn];
  }, [columns, hasEdit, hasDelete, hasRowActions, rowActionCount, t]);

  // The generic stops here: DataGrid and the context get a non-generic Record, narrowed once here
  // instead of making every caller double-cast.
  const actionsValue: RowActions = {
    onEdit,
    onDelete,
    rowActions: rowActions as RowActions['rowActions'],
    editableRow: editableRow as RowActions['editableRow'],
    deletableRow: deletableRow as RowActions['deletableRow'],
    deleteBlockedReason: deleteBlockedReason as RowActions['deleteBlockedReason'],
  };

  const addButton = onAdd && (
    <Button variant="contained" startIcon={<AddIcon />} onClick={onAdd} sx={{ flex: 'none', whiteSpace: 'nowrap' }}>
      {t('action.add')}
    </Button>
  );
  const unread = failure !== null && rows.length === 0;
  const addElsewhere = addSlot !== undefined;
  const showToolbar = !addElsewhere || Boolean(title || header || toolbarSlot);

  return (
    <RowActionsContext.Provider value={actionsValue}>
      <Box
        sx={
          fillHeight
            ? { width: '100%', height: '100%', display: 'flex', flexDirection: 'column', minHeight: 0 }
            : { width: '100%' }
        }
      >
        {/*
         * In a narrow list (the 452 px left column) title, filters and add do not fit one line: the
         * title wrapped per character and buttons were squashed vertically. There the header (title,
         * count, add) and the filters split into two lines.
         */}
        {showToolbar && (
          <Toolbar
            disableGutters
            sx={{
              // A sub-list inside a detail card aligns with the section title, no indent, whether or not
              // it has a header (a tab may name it). The left list card (fillHeight) keeps its padding.
              px: fillHeight ? 1 : 0,
              justifyContent: 'space-between',
              gap: 2,
              ...(fillHeight && {
                flexWrap: 'wrap',
                rowGap: 1,
                minHeight: 'unset',
                py: 1,
              }),
            }}
          >
            {/* An empty cell keeps space-between right alignment for an untitled sub-list. */}
            {title ? (
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, minWidth: 0 }}>
                <Typography variant="h6" noWrap>
                  {title}
                </Typography>
                {titleBadge !== undefined && !unread && (
                  <CountChip count={titleBadge} />
                )}
                {titleAdornment}
              </Box>
            ) : header ? (
              <Box sx={{ flex: 1, minWidth: 0 }}>{header}</Box>
            ) : (
              <Box />
            )}
            {!addElsewhere && addButton}
            {toolbarSlot && (
              <Box
                sx={
                  fillHeight
                    ? {
                        // Filters are **one line** under the header, never wrapped: the search field takes the leftover
                        // width and combos shrink with an ellipsis (`FilterField` owns its width rules).
                        order: 1,
                        flexBasis: '100%',
                        minWidth: 0,
                        display: 'flex',
                        alignItems: 'center',
                        gap: 1,
                        flexWrap: 'nowrap',
                        // Buttons never shrink. When flex squeezes a button in a narrow panel the label splits vertically
                        // per character, and since the screen is still "drawn" tests do not catch it.
                        '& .MuiButton-root': { flex: 'none', whiteSpace: 'nowrap' },
                      }
                    : { display: 'flex', alignItems: 'center', gap: 1.5, order: -1 }
                }
              >
                {toolbarSlot}
              </Box>
            )}
          </Toolbar>
        )}
        {addSlot && addButton && createPortal(addButton, addSlot)}
        {failure !== null && (
          <Alert
            severity="error"
            data-testid="crud-list-failed"
            sx={{ mx: fillHeight ? 1 : 0, mb: 1, flex: 'none' }}
            action={
              onRetry && (
                <Button color="inherit" size="small" onClick={onRetry} disabled={loading} sx={{ whiteSpace: 'nowrap' }}>
                  {t('error.retry')}
                </Button>
              )
            }
          >
            {t('crud.listFailed', { detail: failure })}
          </Alert>
        )}
        <DataGrid
          rows={rows as unknown as ReadonlyArray<Record<string, unknown> & { id: string | number }>}
          columns={gridColumns}
          // In a narrow detail panel column virtualisation sometimes skips rendering the trailing action
          // column. A wider buffer keeps the row-end edit and delete in the DOM.
          columnBufferPx={480}
          paginationModel={controlledPagination ? paginationModel : internalPagination}
          onPaginationModelChange={
            controlledPagination ? onPaginationModelChange : setInternalPagination
          }
          pageSizeOptions={[10, 20, 50]}
          rowCount={rowCount}
          paginationMode={rowCount !== undefined ? 'server' : 'client'}
          sortingMode={serverSorting ? 'server' : 'client'}
          sortModel={serverSorting ? sortModel : undefined}
          onSortModelChange={serverSorting ? onSortModelChange : undefined}
          loading={loading}
          disableRowSelectionOnClick
          autoHeight={!fillHeight}
          hideFooter={unread}
          slots={{ noRowsOverlay: CrudNoRows }}
          slotProps={{ noRowsOverlay: { title: unread ? t('empty.unread') : narrowed ? t('empty.filtered') : emptyTitle } }}
          onRowClick={onRowClick ? (params) => onRowClick(params.id) : undefined}
          getRowClassName={(params) =>
            selectedRowId != null && params.id === selectedRowId ? 'crud-row--selected' : ''
          }
          sx={{
            border: 0,
            ...(fillHeight && { flex: 1, minHeight: 0 }),
            // With no rows autoHeight collapses the overlay to almost nothing; give it the height of the
            // one-line empty state (MUI X v8 CSS variable).
            '--DataGrid-overlayHeight': '72px',
            ...(onRowClick && {
              '& .MuiDataGrid-row': { cursor: 'pointer' },
            }),
            // Selected row: a light primary background with a 3px bar on the left, the same look as the
            // theme's Mui-selected.
            '& .crud-row--selected, & .crud-row--selected:hover': {
              bgcolor: 'probe.bgSelected',
              boxShadow: (theme) => `inset 3px 0 0 ${theme.palette.primary.main}`,
            },
          }}
        />
      </Box>
    </RowActionsContext.Provider>
  );
}
