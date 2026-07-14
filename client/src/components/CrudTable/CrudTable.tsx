import { useMemo, useState, type ReactNode } from 'react';
import { Box, Button, IconButton, Toolbar, Typography } from '@mui/material';
import { Add as AddIcon, Edit as EditIcon, Delete as DeleteIcon } from '@mui/icons-material';
import {
  DataGrid,
  type GridColDef,
  type GridPaginationModel,
  type GridSortModel,
} from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';

export interface CrudTableProps {
  /** 테이블 제목 */
  title: string;
  /** DataGrid 컬럼 정의 */
  columns: GridColDef[];
  /** 데이터 행 */
  rows: Array<Record<string, unknown>>;
  /** 생성 버튼 클릭 — 미지정 시 버튼 숨김(RBAC 는 호출자가 판정) */
  onAdd?: () => void;
  /** 편집 버튼 클릭 — 미지정 시 액션 컬럼에서 숨김 */
  onEdit?: (id: string | number) => void;
  /** 삭제 버튼 클릭 — 미지정 시 액션 컬럼에서 숨김 */
  onDelete?: (id: string | number) => void;
  /** 서버사이드 페이지네이션 총 행 수 */
  rowCount?: number;
  /** 로딩 상태 */
  loading?: boolean;
  /** 서버 페이징 제어 (미지정 시 내부 상태로 동작) */
  paginationModel?: GridPaginationModel;
  onPaginationModelChange?: (model: GridPaginationModel) => void;
  /** 서버 정렬 제어 — 지정 시 sortingMode="server" (ui_spec §7.4) */
  sortModel?: GridSortModel;
  onSortModelChange?: (model: GridSortModel) => void;
  /** 툴바 우측(추가 버튼 왼쪽) 슬롯 — 필터 입력 등 */
  toolbarSlot?: ReactNode;
}

/**
 * CRUD 테이블 — ui_spec §3.1.1 기준정보 관리 공통 패턴
 *
 * MUI DataGrid + Toolbar (제목 + 필터 슬롯 + 생성 버튼).
 * 행 끝에 편집/삭제 아이콘 버튼. 서버 페이징/정렬은 controlled props 로 배선한다
 * (TASK-058A ④ — `useCrudResource` 와 연결).
 */
export default function CrudTable({
  title,
  columns,
  rows,
  onAdd,
  onEdit,
  onDelete,
  rowCount,
  loading = false,
  paginationModel,
  onPaginationModelChange,
  sortModel,
  onSortModelChange,
  toolbarSlot,
}: CrudTableProps) {
  const { t } = useTranslation('common');
  const [internalPagination, setInternalPagination] = useState<GridPaginationModel>({
    page: 0,
    pageSize: 20,
  });
  const controlledPagination = paginationModel !== undefined;
  const serverSorting = onSortModelChange !== undefined;

  // DataGrid requires a stable `columns` reference — a fresh array per render
  // forces it to re-initialize column state every state tick.
  const gridColumns: GridColDef[] = useMemo(() => {
    if (onEdit === undefined && onDelete === undefined) return columns;
    const actionColumn: GridColDef = {
      field: '_actions',
      headerName: '',
      width: 100,
      sortable: false,
      filterable: false,
      disableColumnMenu: true,
      renderCell: (params) => (
        <Box>
          {onEdit && (
            <IconButton
              size="small"
              onClick={() => onEdit(params.row.id)}
              aria-label={t('action.edit')}
            >
              <EditIcon fontSize="small" />
            </IconButton>
          )}
          {onDelete && (
            <IconButton
              size="small"
              onClick={() => onDelete(params.row.id)}
              aria-label={t('action.delete')}
            >
              <DeleteIcon fontSize="small" />
            </IconButton>
          )}
        </Box>
      ),
    };
    return [...columns, actionColumn];
  }, [columns, onEdit, onDelete, t]);

  return (
    <Box sx={{ width: '100%' }}>
      <Toolbar disableGutters sx={{ px: 1, justifyContent: 'space-between', gap: 2 }}>
        <Typography variant="h6">{title}</Typography>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
          {toolbarSlot}
          {onAdd && (
            <Button variant="contained" startIcon={<AddIcon />} onClick={onAdd}>
              {t('action.add')}
            </Button>
          )}
        </Box>
      </Toolbar>
      <DataGrid
        rows={rows}
        columns={gridColumns}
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
        autoHeight
        sx={{ border: 0 }}
      />
    </Box>
  );
}
