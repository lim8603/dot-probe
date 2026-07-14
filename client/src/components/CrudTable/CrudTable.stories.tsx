import type { Meta, StoryObj } from '@storybook/react-vite';
import type { GridColDef } from '@mui/x-data-grid';
import CrudTable from './CrudTable';

const meta = {
  title: 'Patterns/CrudTable',
  component: CrudTable,
  parameters: {
    layout: 'padded',
    docs: {
      description: {
        component:
          'ui_spec §3.1.1 기준정보 관리 공통 CRUD 테이블 패턴.\n\n' +
          'MUI DataGrid + Toolbar(제목 + 추가 버튼) + 행별 편집/삭제 아이콘.',
      },
    },
  },
  tags: ['autodocs'],
} satisfies Meta<typeof CrudTable>;

export default meta;
type Story = StoryObj<typeof meta>;

// --- 로봇 모델 관리 (§3.1.1) ---

const robotModelColumns: GridColDef[] = [
  { field: 'name', headerName: '모델명', flex: 1 },
  { field: 'manufacturer', headerName: '제조사', flex: 1 },
  { field: 'capabilities', headerName: 'Capabilities', flex: 1.5 },
  { field: 'instanceCount', headerName: '인스턴스 수', width: 120, type: 'number' },
  { field: 'updatedAt', headerName: '수정일', width: 140 },
];

const robotModelRows = [
  { id: 1, name: 'AMR-100', manufacturer: 'ProbeBot', capabilities: 'navigate, pick, drop', instanceCount: 12, updatedAt: '2026-04-01' },
  { id: 2, name: 'AMR-200', manufacturer: 'ProbeBot', capabilities: 'navigate, pick, drop, charge', instanceCount: 8, updatedAt: '2026-04-02' },
  { id: 3, name: 'Forklift-A', manufacturer: 'HeavyLift', capabilities: 'navigate, lift, drop', instanceCount: 4, updatedAt: '2026-03-28' },
  { id: 4, name: 'Conveyor-Bot', manufacturer: 'LineMover', capabilities: 'navigate, convey', instanceCount: 20, updatedAt: '2026-04-03' },
  { id: 5, name: 'AGV-500', manufacturer: 'TrackStar', capabilities: 'navigate, tow', instanceCount: 6, updatedAt: '2026-03-30' },
];

export const RobotModels: Story = {
  args: {
    title: '로봇 모델 관리',
    columns: robotModelColumns,
    rows: robotModelRows,
    // 액션 컬럼은 onEdit/onDelete 가 주어질 때만 렌더된다(RBAC 게이팅은 호출자 몫).
    onAdd: () => {},
    onEdit: () => {},
    onDelete: () => {},
  },
};

// --- 장비 관리 (§3.1.1) ---

const equipmentColumns: GridColDef[] = [
  { field: 'name', headerName: '장비명', flex: 1 },
  { field: 'type', headerName: '타입', width: 140 },
  { field: 'zone', headerName: '위치 Zone', flex: 1 },
  { field: 'status', headerName: '상태', width: 120 },
  { field: 'updatedAt', headerName: '수정일', width: 140 },
];

const equipmentRows = [
  { id: 1, name: 'Charger-01', type: 'charger', zone: 'Zone-A', status: '가용', updatedAt: '2026-04-01' },
  { id: 2, name: 'Charger-02', type: 'charger', zone: 'Zone-A', status: '사용중', updatedAt: '2026-04-01' },
  { id: 3, name: 'Door-East', type: 'door', zone: 'Zone-B', status: '닫힘', updatedAt: '2026-03-29' },
  { id: 4, name: 'Elevator-1F', type: 'elevator', zone: 'Zone-C', status: '가용', updatedAt: '2026-04-02' },
  { id: 5, name: 'Conveyor-Line1', type: 'conveyor', zone: 'Zone-D', status: '가동중', updatedAt: '2026-04-03' },
];

export const Equipments: Story = {
  args: {
    title: '장비 관리',
    columns: equipmentColumns,
    rows: equipmentRows,
    onAdd: () => {},
    onEdit: () => {},
    onDelete: () => {},
  },
};

/** 조회 전용(쓰기 권한 없음) — 액션 컬럼과 추가 버튼이 숨는다. */
export const ReadOnly: Story = {
  args: {
    title: '장비 관리',
    columns: equipmentColumns,
    rows: equipmentRows,
  },
};

// --- 로딩 상태 ---

export const Loading: Story = {
  args: {
    title: '로봇 모델 관리',
    columns: robotModelColumns,
    rows: [],
    loading: true,
  },
};

// --- 서버사이드 페이지네이션 ---

export const ServerSidePagination: Story = {
  args: {
    title: '페이로드 관리',
    columns: [
      { field: 'name', headerName: '페이로드명', flex: 1 },
      { field: 'type', headerName: '타입', width: 140 },
      { field: 'weight', headerName: '중량 (kg)', width: 120, type: 'number' },
    ],
    rows: [
      { id: 1, name: 'Pallet-A', type: 'pallet', weight: 25 },
      { id: 2, name: 'Box-S', type: 'box', weight: 5 },
      { id: 3, name: 'Tray-01', type: 'tray', weight: 3 },
    ],
    rowCount: 150,
  },
};
