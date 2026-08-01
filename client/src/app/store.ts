import { configureStore, createListenerMiddleware, isAnyOf } from '@reduxjs/toolkit';
import { setAuthTokenProvider, setSessionHandlers } from '../api/client';
import fleetReducer from '../features/fleet/fleetSlice';
import uiReducer, {
  NAV_COLLAPSED_KEY,
  OPS_PANEL_COLLAPSED_KEY,
  THEME_MODE_STORAGE_KEY,
  navCollapseToggled,
  opsPanelCollapseToggled,
  themeModeSet,
  themeModeToggled,
} from '../features/ui/uiSlice';
import authReducer, {
  AUTH_STORAGE_KEY,
  loggedOut,
  login,
  refreshSession,
} from '../features/auth/authSlice';

/**
 * Redux store (ui_spec §2.4).
 *
 * listenerMiddleware 는 WS 등 부수효과 확장 지점이자, 테마 모드/인증 세션을
 * localStorage 에 지속하는 데도 사용한다.
 */
export const listenerMiddleware = createListenerMiddleware();

export const store = configureStore({
  reducer: {
    fleet: fleetReducer,
    ui: uiReducer,
    auth: authReducer,
  },
  middleware: (getDefaultMiddleware) =>
    getDefaultMiddleware().prepend(listenerMiddleware.middleware),
});

export type RootState = ReturnType<typeof store.getState>;
export type AppDispatch = typeof store.dispatch;

// API 클라이언트에 현재 인증 토큰을 공급(P2 ↔ P3 연결).
setAuthTokenProvider(() => store.getState().auth.token);

// 세션 만료 처리(#109) — 401 이 오면 한 번 재발급하고, 안 되면 세션을 접는다.
// 이걸 달기 전에는 만료된 세션이 **빈 목록**으로 보였다: 라이브가 DB 에 있는데도
// 관제 화면이 "가동 중인 라이브가 없습니다"를 띄웠다.
setSessionHandlers({
  refresh: async () => {
    const result = await store.dispatch(refreshSession());
    return refreshSession.fulfilled.match(result) && result.payload
      ? result.payload.token
      : null;
  },
  expire: () => {
    if (store.getState().auth.token !== null) store.dispatch(loggedOut());
  },
});

// 테마 모드 지속.
listenerMiddleware.startListening({
  matcher: isAnyOf(themeModeToggled, themeModeSet),
  effect: (_action, api) => {
    const { themeMode } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') localStorage.setItem(THEME_MODE_STORAGE_KEY, themeMode);
  },
});

// SideNav 접힘 지속.
listenerMiddleware.startListening({
  actionCreator: navCollapseToggled,
  effect: (_action, api) => {
    const { navCollapsed } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(NAV_COLLAPSED_KEY, String(navCollapsed));
    }
  },
});

// 관제 운영 현황 패널 접힘 지속 (#122).
listenerMiddleware.startListening({
  actionCreator: opsPanelCollapseToggled,
  effect: (_action, api) => {
    const { opsPanelCollapsed } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(OPS_PANEL_COLLAPSED_KEY, String(opsPanelCollapsed));
    }
  },
});

// 인증 세션 지속(로그인 성공 시 저장, 로그아웃 시 제거).
listenerMiddleware.startListening({
  matcher: isAnyOf(login.fulfilled, loggedOut, refreshSession.fulfilled),
  effect: (_action, api) => {
    if (typeof localStorage === 'undefined') return;
    const { token, refreshToken, user } = (api.getState() as RootState).auth;
    if (token && user) {
      localStorage.setItem(AUTH_STORAGE_KEY, JSON.stringify({ token, refreshToken, user }));
    } else {
      localStorage.removeItem(AUTH_STORAGE_KEY);
    }
  },
});
