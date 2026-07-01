import { configureStore, createListenerMiddleware } from '@reduxjs/toolkit';
import fleetReducer from '../features/fleet/fleetSlice';
import uiReducer, {
  THEME_MODE_STORAGE_KEY,
  themeModeSet,
  themeModeToggled,
} from '../features/ui/uiSlice';

/**
 * Redux store (ui_spec §2.4).
 *
 * listenerMiddleware 는 WebSocket 등 부수효과 확장 지점이며, 여기서는 테마 모드를
 * localStorage 에 지속하는 데도 사용한다.
 */
export const listenerMiddleware = createListenerMiddleware();

export const store = configureStore({
  reducer: {
    fleet: fleetReducer,
    ui: uiReducer,
  },
  middleware: (getDefaultMiddleware) =>
    getDefaultMiddleware().prepend(listenerMiddleware.middleware),
});

// 테마 모드 변경 시 localStorage 에 저장.
listenerMiddleware.startListening({
  matcher: (action) => themeModeToggled.match(action) || themeModeSet.match(action),
  effect: (_action, api) => {
    const { themeMode } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') localStorage.setItem(THEME_MODE_STORAGE_KEY, themeMode);
  },
});

export type RootState = ReturnType<typeof store.getState>;
export type AppDispatch = typeof store.dispatch;
