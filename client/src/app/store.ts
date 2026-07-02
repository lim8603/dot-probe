import { configureStore, createListenerMiddleware, isAnyOf } from '@reduxjs/toolkit';
import { setAuthTokenProvider } from '../api/client';
import fleetReducer from '../features/fleet/fleetSlice';
import uiReducer, {
  THEME_MODE_STORAGE_KEY,
  themeModeSet,
  themeModeToggled,
} from '../features/ui/uiSlice';
import authReducer, { AUTH_STORAGE_KEY, loggedOut, login } from '../features/auth/authSlice';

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

// 테마 모드 지속.
listenerMiddleware.startListening({
  matcher: isAnyOf(themeModeToggled, themeModeSet),
  effect: (_action, api) => {
    const { themeMode } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') localStorage.setItem(THEME_MODE_STORAGE_KEY, themeMode);
  },
});

// 인증 세션 지속(로그인 성공 시 저장, 로그아웃 시 제거).
listenerMiddleware.startListening({
  matcher: isAnyOf(login.fulfilled, loggedOut),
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
