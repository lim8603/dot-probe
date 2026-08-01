import { createSlice, nanoid, type PayloadAction } from '@reduxjs/toolkit';
import type { PaletteMode } from '@mui/material';

/** 토스트/알림 심각도 (ui_spec §7.3). */
export type NotificationSeverity = 'success' | 'info' | 'warning' | 'error';

export interface Notification {
  id: string;
  message: string;
  severity: NotificationSeverity;
}

export interface UiState {
  themeMode: PaletteMode;
  sidebarOpen: boolean;
  /** 데스크톱 SideNav 접힘(아이콘만) — 시안 `navCollapsed`. */
  navCollapsed: boolean;
  /** 관제 운영 현황 패널 접힘 — 맵에 자리를 내준다 (#122). */
  opsPanelCollapsed: boolean;
  notifications: Notification[];
}

const THEME_STORAGE_KEY = 'probe.themeMode';
const NAV_COLLAPSED_STORAGE_KEY = 'probe.navCollapsed';
const OPS_PANEL_COLLAPSED_STORAGE_KEY = 'probe.opsPanelCollapsed';

function initialThemeMode(): PaletteMode {
  const saved = typeof localStorage !== 'undefined' ? localStorage.getItem(THEME_STORAGE_KEY) : null;
  return saved === 'dark' || saved === 'light' ? saved : 'light';
}

function readFlag(key: string): boolean {
  return typeof localStorage !== 'undefined' ? localStorage.getItem(key) === 'true' : false;
}

const initialState: UiState = {
  themeMode: initialThemeMode(),
  // 접힘은 작업 습관이라 새로고침마다 되돌아오면 안 된다 — 테마와 같이 지속한다.
  navCollapsed: readFlag(NAV_COLLAPSED_STORAGE_KEY),
  opsPanelCollapsed: readFlag(OPS_PANEL_COLLAPSED_STORAGE_KEY),
  // 모바일 임시 Drawer 전용 상태(데스크톱 Drawer 는 상시) — 열림으로 시작하면
  // 안 보이는 MUI Modal 이 #root 에 aria-hidden 을 걸어 접근성 트리 전체를
  // 가린다 (TASK-058B E2E 에서 발견). 닫힘이 올바른 초기값.
  sidebarOpen: false,
  notifications: [],
};

const uiSlice = createSlice({
  name: 'ui',
  initialState,
  reducers: {
    themeModeToggled(state) {
      state.themeMode = state.themeMode === 'light' ? 'dark' : 'light';
    },
    themeModeSet(state, action: PayloadAction<PaletteMode>) {
      state.themeMode = action.payload;
    },
    sidebarToggled(state) {
      state.sidebarOpen = !state.sidebarOpen;
    },
    sidebarSet(state, action: PayloadAction<boolean>) {
      state.sidebarOpen = action.payload;
    },
    navCollapseToggled(state) {
      state.navCollapsed = !state.navCollapsed;
    },
    opsPanelCollapseToggled(state) {
      state.opsPanelCollapsed = !state.opsPanelCollapsed;
    },
    /** 토스트 추가 — id 는 nanoid prepare 로 생성(리듀서 순수성 유지). */
    notificationEnqueued: {
      reducer(state, action: PayloadAction<Notification>) {
        state.notifications.push(action.payload);
      },
      prepare(message: string, severity: NotificationSeverity = 'info') {
        return { payload: { id: nanoid(), message, severity } };
      },
    },
    notificationDismissed(state, action: PayloadAction<string>) {
      state.notifications = state.notifications.filter((n) => n.id !== action.payload);
    },
  },
});

export const {
  themeModeToggled,
  themeModeSet,
  sidebarToggled,
  sidebarSet,
  navCollapseToggled,
  opsPanelCollapseToggled,
  notificationEnqueued,
  notificationDismissed,
} = uiSlice.actions;

export const THEME_MODE_STORAGE_KEY = THEME_STORAGE_KEY;
export const NAV_COLLAPSED_KEY = NAV_COLLAPSED_STORAGE_KEY;
export const OPS_PANEL_COLLAPSED_KEY = OPS_PANEL_COLLAPSED_STORAGE_KEY;
export default uiSlice.reducer;
