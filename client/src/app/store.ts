import { configureStore, createListenerMiddleware } from '@reduxjs/toolkit';
import fleetReducer from '../features/fleet/fleetSlice';

/**
 * Redux store (ui_spec §2.4).
 *
 * listenerMiddleware 는 WebSocket 등 부수효과 확장 지점으로 미리 배선해 둔다.
 * (현재 WS 소켓 자체는 features/fleet/fleetSocket.ts 에서 관리)
 */
export const listenerMiddleware = createListenerMiddleware();

export const store = configureStore({
  reducer: {
    fleet: fleetReducer,
  },
  middleware: (getDefaultMiddleware) =>
    getDefaultMiddleware().prepend(listenerMiddleware.middleware),
});

export type RootState = ReturnType<typeof store.getState>;
export type AppDispatch = typeof store.dispatch;
