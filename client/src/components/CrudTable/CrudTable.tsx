import { createContext, useContext, useMemo, useState, type ReactNode } from 'react';
import { Box, Button, Chip, Toolbar, Typography } from '@mui/material';
import { Add as AddIcon, DeleteOutline as DeleteIcon, Edit as EditIcon } from '../icons';
import RowIconButton from './RowIconButton';
import {
  DataGrid,
  type GridColDef,
  type GridPaginationModel,
  type GridSortModel,
} from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';

// DataGrid 의 slotProps 는 기본적으로 오버레이에 추가 prop 을 허용하지 않는다 —
// 모듈 보강으로 우리 오버레이가 받는 prop 을 계약에 등록한다(캐스트보다 안전).
declare module '@mui/x-data-grid' {
  interface NoRowsOverlayPropsOverrides {
    title?: string;
    description?: ReactNode;
  }
}

/** 액션 셀이 읽는 최신 핸들러/행 판정자 — 컬럼 배열 아이덴티티와 분리한다. */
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
 * 편집/삭제 아이콘 셀. 핸들러는 컨텍스트로 받아 컬럼 정의(renderCell)가
 * 핸들러 아이덴티티에 의존하지 않게 한다 — 인라인 람다를 props 로 넘겨도
 * 컬럼 배열은 안정적으로 유지된다 (DataGrid 컬럼 상태 재초기화 방지).
 *
 * 클릭은 행까지 전파시키지 않는다 — 마스터-디테일(`onRowClick`)에서 편집·삭제
 * 아이콘이 선택 토글까지 일으켜 상세 패널이 닫히는 것을 막는다(058D 리뷰).
 */
function RowActionsCell({ id, row }: { id: string | number; row: Record<string, unknown> }) {
  const { t } = useTranslation('common');
  const actions = useContext(RowActionsContext);
  // 원장 삭제 규칙(icon-map §19): 막힌 삭제는 색을 걷고 **사유를 툴팁**이 든다(색 단독 금지) —
  // 지울 수 없는 종류(시스템 제공 · 「전체」)도 자리를 비우지 않고 같은 꼴로 꺼진다(🧭 6차 8 이
  // §18 의 「자리만 비운다」를 되돌렸다: 빈 자리는 왜 못 지우는지 말하지 못한다). 비활성 버튼에는
  // 이벤트가 없어 툴팁이 `span` 을 감싼다.
  const deleteReason = actions.deleteBlockedReason?.(row) ?? null;
  const deleteDisabled =
    deleteReason !== null || (actions.deletableRow ? !actions.deletableRow(row) : false);
  return (
    <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 0.5, height: '100%' }}>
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
  /** 테이블 제목 — 생략하면 제목 요소를 렌더하지 않는다(상위가 이미 제목을 가진 하위 목록). */
  title?: string;
  /** DataGrid 컬럼 정의 */
  columns: GridColDef[];
  /** 데이터 행 — 뷰의 도메인 타입 그대로 받는다(#097 C3: 호출부 이중캐스트 제거). */
  rows: readonly T[];
  /** 생성 버튼 클릭 — 미지정 시 버튼 숨김(RBAC 는 호출자가 판정) */
  onAdd?: () => void;
  /** 편집 버튼 클릭 — 미지정 시 액션 컬럼에서 숨김 */
  onEdit?: (id: string | number) => void;
  /** 삭제 버튼 클릭 — 미지정 시 액션 컬럼에서 숨김 */
  onDelete?: (id: string | number) => void;
  /**
   * 편집 · 삭제 앞에 서는 행 액션(「교체」 등) — `RowIconButton` 으로 세운다. 액션은 한 열
   * 「액션」에 모여야 줄이 흔들리지 않는다(icon-map §15).
   */
  rowActions?: (row: T) => ReactNode;
  /** `rowActions` 가 세우는 아이콘 수 — 액션 열 폭을 정한다(기본 1). */
  rowActionCount?: number;
  /** 행별 편집 가능 여부 — false 면 편집 아이콘 비활성 (예: 논리삭제된 행) */
  editableRow?: (row: T) => boolean;
  /** 행별 삭제 가능 여부 — false 면 삭제 아이콘 비활성 (예: 자기 계정) */
  deletableRow?: (row: T) => boolean;
  /** 막힌 삭제의 사유 — 값이 있으면 버튼이 비활성이 되고 툴팁이 이 문장을 든다. */
  deleteBlockedReason?: (row: T) => string | null | undefined;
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
  /** 행 클릭 — 지정 시 행이 클릭 가능해진다(마스터-디테일 레퍼런스 선택, Pattern B). */
  onRowClick?: (id: string | number) => void;
  /** 현재 선택된 행 id — 지정 시 해당 행을 강조한다(`onRowClick` 과 함께 사용). */
  selectedRowId?: string | number | null;
  /** 빈 상태 제목 — 미지정 시 공통 문구. 목록마다 "무엇이" 없는지 말해 준다. */
  emptyTitle?: string;
  /** 사람이 건 필터가 있다 — 빈 목록이면 「조건에 맞는 항목이 없습니다」(`useCrudGridModels` 가 채운다). */
  narrowed?: boolean;
  /** 빈 상태 설명 — 미지정 시 추가 버튼 유무에 따른 공통 문구. */
  emptyDescription?: ReactNode;
  /** 제목 옆 건수 배지 (시안 `countBadge`) — 목록이 얼마나 큰지가 제목 옆에 있어야 읽힌다. */
  titleBadge?: number;
  /** 제목 오른쪽 한 자리 — 페이지 안내 「?」(`PageGuide`)가 선다. */
  titleAdornment?: ReactNode;
  /**
   * 제목 없는 하위 목록(개체 표)의 머리 — 제목 · 건수 · 좁힘 칩이 「+ 추가」와 **한 줄**에 선다
   * (TASK-189 A2 · 시안 `instHead`). 두 줄로 쌓던 자리다.
   */
  header?: ReactNode;
  /**
   * 부모가 준 높이를 채운다(2단 마스터-디테일의 좌측 목록). 기본은 `autoHeight` —
   * 행 수만큼만 차지하므로 페이지 흐름 안에서 자연스럽다.
   */
  fillHeight?: boolean;
}

/**
 * 목록이 0건일 때 DataGrid 여백 대신 세우는 표면.
 *
 * 여기 한 곳에 두면 설치 직후의 **모든 기준정보 화면**이 같은 빈 상태를 얻는다 —
 * 뷰마다 따로 붙이면 반드시 몇 개는 빈 여백으로 남는다.
 */
function CrudNoRows({ title }: { title?: string; description?: ReactNode }) {
  const { t } = useTranslation('common');
  // 시안 `emptyBox` — 글 한 줄(24 px 여백 · 흐린 글자). 다음 행동은 옆의 「+ 추가」가 말한다.
  return (
    <Typography variant="body2" sx={{ p: 3, textAlign: 'center', fontWeight: 600, color: 'probe.textFaint' }}>
      {title ?? t('empty.title')}
    </Typography>
  );
}

/**
 * CRUD 테이블 — ui_spec §3.1.1 기준정보 관리 공통 패턴
 *
 * MUI DataGrid + Toolbar (제목 + 필터 슬롯 + 생성 버튼).
 * 행 끝에 편집/삭제 아이콘 버튼. 서버 페이징/정렬은 controlled props 로 배선한다
 * (TASK-058A ④ — `useCrudResource` 와 연결).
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
  onRowClick,
  selectedRowId,
  emptyTitle,
  emptyDescription,
  narrowed = false,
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

  // DataGrid requires a stable `columns` reference — a fresh array per render
  // forces it to re-initialize column state every state tick. 핸들러/행
  // 판정자는 인라인 람다(매 렌더 새 아이덴티티)여도 컨텍스트로 전달되므로
  // 메모는 존재 여부(불리언)에만 의존한다.
  const hasEdit = onEdit !== undefined;
  const hasDelete = onDelete !== undefined;
  const hasRowActions = rowActions !== undefined;
  const gridColumns: GridColDef[] = useMemo(() => {
    if (!hasEdit && !hasDelete && !hasRowActions) return columns;
    const actionColumn: GridColDef = {
      // 마지막 열에는 이름이 선다(🧭 6차 규칙 1) — 휴지통만 있고 머리가 비어 있던 자리.
      field: '_actions',
      headerName: t('action.actions'),
      // 제목 · 아이콘 가운데 정렬(🧭 운반물 원장 #204 — 전 목록 공통).
      align: 'center',
      headerAlign: 'center',
      // 아이콘 28 + 간격 4 씩 — 셀 여백 24.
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

  // 제네릭은 여기서 끝난다 — DataGrid/컨텍스트로는 비제네릭 Record 로 한 번만
  // 좁혀 넘긴다(구 계약이 12개 호출부에 강요하던 이중캐스트의 자리).
  const actionsValue: RowActions = {
    onEdit,
    onDelete,
    rowActions: rowActions as RowActions['rowActions'],
    editableRow: editableRow as RowActions['editableRow'],
    deletableRow: deletableRow as RowActions['deletableRow'],
    deleteBlockedReason: deleteBlockedReason as RowActions['deleteBlockedReason'],
  };

  return (
    <RowActionsContext.Provider value={actionsValue}>
      <Box
        sx={
          fillHeight
            ? { width: '100%', height: '100%', display: 'flex', flexDirection: 'column', minHeight: 0 }
            : { width: '100%' }
        }
      >
        {/* 좁은 목록(2단 좌측 452 px)에서는 제목·필터·추가가 한 줄에 못 들어간다 —
            제목이 글자 단위로 접히고 버튼이 세로로 찌그러졌다. 그럴 땐 헤더(제목 +
            건수 + 추가)와 필터를 두 줄로 나눈다(시안도 헤더와 필터가 분리다). */}
        <Toolbar
          disableGutters
          sx={{
            // 상세 카드 안 하위 목록 머리(`header`)는 절 제목과 같은 선 — 들여쓰기 없음. 좌측 목록 카드(fillHeight)는 그대로.
            px: header && !fillHeight ? 0 : 1,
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
          {/* 제목 없는 하위 목록도 우측 정렬(space-between)을 유지하도록 빈 칸을 둔다. */}
          {title ? (
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, minWidth: 0 }}>
              <Typography variant="h6" noWrap>
                {title}
              </Typography>
              {titleBadge !== undefined && (
                <Chip label={titleBadge} color="primary" variant="outlined" sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }} />
              )}
              {titleAdornment}
            </Box>
          ) : header ? (
            <Box sx={{ flex: 1, minWidth: 0 }}>{header}</Box>
          ) : (
            <Box />
          )}
          {onAdd && (
            <Button
              variant="contained"
              startIcon={<AddIcon />}
              onClick={onAdd}
              sx={{ flex: 'none', whiteSpace: 'nowrap' }}
            >
              {t('action.add')}
            </Button>
          )}
          {toolbarSlot && (
            <Box
              sx={
                fillHeight
                  ? {
                      // 필터는 헤더 아래 **한 줄**이다(TASK-189 A1 · 꺾지 않는다) — 검색 칸이 남는 폭을
                      // 먹고 콤보는 줄임표로 줄어든다(`FilterField` 가 제 폭 규칙을 든다).
                      order: 1,
                      flexBasis: '100%',
                      minWidth: 0,
                      display: 'flex',
                      alignItems: 'center',
                      gap: 1,
                      flexWrap: 'nowrap',
                      // 버튼은 절대 줄어들지 않는다. 좁은 패널에서 flex 가
                      // 버튼을 짜내면 라벨이 글자 단위로 세로로 쪼개지는데,
                      // 화면은 여전히 "그려져" 있어 테스트로는 안 잡힌다(#113).
                      '& .MuiButton-root': { flex: 'none', whiteSpace: 'nowrap' },
                    }
                  : { display: 'flex', alignItems: 'center', gap: 1.5, order: -1 }
              }
            >
              {toolbarSlot}
            </Box>
          )}
        </Toolbar>
        <DataGrid
          rows={rows as unknown as ReadonlyArray<Record<string, unknown> & { id: string | number }>}
          columns={gridColumns}
          // 좁은 디테일 패널에서 열 가상화가 맨 끝 액션 열을 렌더하지 않는 일이 있다
          // (#195 설비 개체 표 · 「포트」 열 추가 뒤) — 버퍼를 넓혀 행 끝 편집·삭제가 늘 DOM 에 있게 한다.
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
          slots={{ noRowsOverlay: CrudNoRows }}
          slotProps={{ noRowsOverlay: { title: narrowed ? t('empty.filtered') : emptyTitle, description: emptyDescription } }}
          onRowClick={onRowClick ? (params) => onRowClick(params.id) : undefined}
          getRowClassName={(params) =>
            selectedRowId != null && params.id === selectedRowId ? 'crud-row--selected' : ''
          }
          sx={{
            border: 0,
            ...(fillHeight && { flex: 1, minHeight: 0 }),
            // autoHeight 는 행이 0건이면 오버레이 영역을 거의 0으로 접는다 — 빈 상태 한 줄(24 px 여백)이
            // 들어갈 높이를 명시한다(MUI X v8 CSS 변수).
            '--DataGrid-overlayHeight': '72px',
            ...(onRowClick && {
              '& .MuiDataGrid-row': { cursor: 'pointer' },
            }),
            // 선택 행 = 옅은 primary 바탕 + 왼쪽 3px 막대(디자인 시스템 `row-select-bar` · 테마의 Mui-selected 와 같은 꼴).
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
