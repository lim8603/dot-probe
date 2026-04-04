import { useState } from 'react';
import { Box, Button, IconButton, Toolbar, Typography } from '@mui/material';
import { Add as AddIcon, Edit as EditIcon, Delete as DeleteIcon } from '@mui/icons-material';
import { DataGrid, type GridColDef } from '@mui/x-data-grid';

export interface CrudTableProps {
  /** 테이블 제목 */
  title: string;
  /** DataGrid 컬럼 정의 */
  columns: GridColDef[];
  /** 데이터 행 */
  rows: Array<Record<string, unknown>>;
  /** 생성 버튼 클릭 */
  onAdd?: () => void;
  /** 편집 버튼 클릭 */
  onEdit?: (id: string | number) => void;
  /** 삭제 버튼 클릭 */
  onDelete?: (id: string | number) => void;
  /** 서버사이드 페이지네이션 총 행 수 */
  rowCount?: number;
  /** 로딩 상태 */
  loading?: boolean;
}

/**
 * CRUD 테이블 — ui_spec §3.1.1 기준정보 관리 공통 패턴
 *
 * MUI DataGrid + Toolbar (제목 + 생성 버튼)
 * 행 끝에 편집/삭제 아이콘 버튼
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
}: CrudTableProps) {
  const [paginationModel, setPaginationModel] = useState({
    page: 0,
    pageSize: 20,
  });

  const actionColumn: GridColDef = {
    field: '_actions',
    headerName: '',
    width: 100,
    sortable: false,
    filterable: false,
    disableColumnMenu: true,
    renderCell: (params) => (
      <Box>
        <IconButton size="small" onClick={() => onEdit?.(params.row.id)}>
          <EditIcon fontSize="small" />
        </IconButton>
        <IconButton size="small" onClick={() => onDelete?.(params.row.id)}>
          <DeleteIcon fontSize="small" />
        </IconButton>
      </Box>
    ),
  };

  return (
    <Box sx={{ width: '100%' }}>
      <Toolbar disableGutters sx={{ px: 1, justifyContent: 'space-between' }}>
        <Typography variant="h6">{title}</Typography>
        {onAdd && (
          <Button variant="contained" startIcon={<AddIcon />} onClick={onAdd}>
            추가
          </Button>
        )}
      </Toolbar>
      <DataGrid
        rows={rows}
        columns={[...columns, actionColumn]}
        paginationModel={paginationModel}
        onPaginationModelChange={setPaginationModel}
        pageSizeOptions={[10, 20, 50]}
        rowCount={rowCount}
        paginationMode={rowCount !== undefined ? 'server' : 'client'}
        loading={loading}
        disableRowSelectionOnClick
        autoHeight
        sx={{ border: 0 }}
      />
    </Box>
  );
}
