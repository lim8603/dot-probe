import { createSlice, nanoid, type PayloadAction } from '@reduxjs/toolkit';
import type { PaletteMode } from '@mui/material';

import { ROLE_LADDER, type Role } from '../auth/authTypes';

/** Toast severity. */
export type NotificationSeverity = 'success' | 'info' | 'warning' | 'error';

export interface Notification {
  id: string;
  message: string;
  severity: NotificationSeverity;
}

export interface UiState {
  themeMode: PaletteMode;
  sidebarOpen: boolean;
  /** Desktop SideNav collapsed to icons only. */
  navCollapsed: boolean;
  /** SideNav sections folded to their header, by role; a role that never folded one is absent. */
  navSectionsClosed: Partial<Record<Role, string[]>>;
  /** Fleet operations panel collapsed, giving the map the room. */
  opsPanelCollapsed: boolean;
  /** The app bar bell leaves out the alarms the console calls warnings; off by default. */
  bellExcludesWarnings: boolean;
  notifications: Notification[];
}

const THEME_STORAGE_KEY = 'probe.themeMode';
const NAV_COLLAPSED_STORAGE_KEY = 'probe.navCollapsed';
const NAV_SECTIONS_CLOSED_STORAGE_KEY = 'probe.navSectionsClosed';
const OPS_PANEL_COLLAPSED_STORAGE_KEY = 'probe.opsPanelCollapsed';
const BELL_EXCLUDES_WARNINGS_STORAGE_KEY = 'probe.bellExcludesWarnings';

function initialThemeMode(): PaletteMode {
  const saved = typeof localStorage !== 'undefined' ? localStorage.getItem(THEME_STORAGE_KEY) : null;
  return saved === 'dark' || saved === 'light' ? saved : 'light';
}

function readFlag(key: string): boolean {
  return typeof localStorage !== 'undefined' ? localStorage.getItem(key) === 'true' : false;
}

/** Saved lists of names by role; what cannot be read is left out. */
function readNamesByRole(key: string): Partial<Record<Role, string[]>> {
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? '{}') as Record<string, unknown> | null;
    return Object.fromEntries(
      ROLE_LADDER.flatMap((role) => {
        const names = saved?.[role];
        return Array.isArray(names) ? [[role, names.filter((v): v is string => typeof v === 'string')]] : [];
      }),
    );
  } catch {
    return {};
  }
}

const initialState: UiState = {
  themeMode: initialThemeMode(),
  // Collapse state is a working habit, so it persists across reloads like the theme.
  navCollapsed: readFlag(NAV_COLLAPSED_STORAGE_KEY),
  navSectionsClosed: readNamesByRole(NAV_SECTIONS_CLOSED_STORAGE_KEY),
  opsPanelCollapsed: readFlag(OPS_PANEL_COLLAPSED_STORAGE_KEY),
  bellExcludesWarnings: readFlag(BELL_EXCLUDES_WARNINGS_STORAGE_KEY),
  // Mobile temporary Drawer only (the desktop Drawer is permanent). Starting open would
  // leave an invisible MUI Modal setting aria-hidden on #root and hiding the whole
  // accessibility tree, so closed is the correct initial value.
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
    navSectionsClosedSet(state, action: PayloadAction<{ role: Role; closed: string[] }>) {
      state.navSectionsClosed[action.payload.role] = action.payload.closed;
    },
    opsPanelCollapseToggled(state) {
      state.opsPanelCollapsed = !state.opsPanelCollapsed;
    },
    bellWarningsToggled(state) {
      state.bellExcludesWarnings = !state.bellExcludesWarnings;
    },
    /** Adds a toast; the id comes from `nanoid` in `prepare` so the reducer stays pure. */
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
  navSectionsClosedSet,
  opsPanelCollapseToggled,
  bellWarningsToggled,
  notificationEnqueued,
  notificationDismissed,
} = uiSlice.actions;

export const THEME_MODE_STORAGE_KEY = THEME_STORAGE_KEY;
export const NAV_COLLAPSED_KEY = NAV_COLLAPSED_STORAGE_KEY;
export const NAV_SECTIONS_CLOSED_KEY = NAV_SECTIONS_CLOSED_STORAGE_KEY;
export const OPS_PANEL_COLLAPSED_KEY = OPS_PANEL_COLLAPSED_STORAGE_KEY;
export const BELL_EXCLUDES_WARNINGS_KEY = BELL_EXCLUDES_WARNINGS_STORAGE_KEY;
export default uiSlice.reducer;
