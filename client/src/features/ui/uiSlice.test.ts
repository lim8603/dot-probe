import { describe, expect, it } from 'vitest';
import reducer, {
  notificationDismissed,
  notificationEnqueued,
  sidebarToggled,
  themeModeSet,
  themeModeToggled,
  type UiState,
} from './uiSlice';

function initialState(): UiState {
  return reducer(undefined, { type: '@@INIT' });
}

describe('ui slice', () => {
  it('themeModeToggled switches between light and dark', () => {
    let state = initialState();
    const first = state.themeMode;
    state = reducer(state, themeModeToggled());
    expect(state.themeMode).toBe(first === 'light' ? 'dark' : 'light');
    state = reducer(state, themeModeToggled());
    expect(state.themeMode).toBe(first);
  });

  it('themeModeSet sets the given mode', () => {
    const state = reducer(initialState(), themeModeSet('dark'));
    expect(state.themeMode).toBe('dark');
  });

  it('sidebarToggled flips the sidebar state', () => {
    const state = reducer(initialState(), sidebarToggled());
    expect(state.sidebarOpen).toBe(!initialState().sidebarOpen);
  });

  it('notificationEnqueued queues with an id, and dismissed removes only that entry', () => {
    let state = reducer(initialState(), notificationEnqueued('저장됨', 'success'));
    state = reducer(state, notificationEnqueued('오류', 'error'));
    expect(state.notifications).toHaveLength(2);
    expect(state.notifications[0]).toMatchObject({ message: '저장됨', severity: 'success' });
    expect(state.notifications[0].id).toBeTruthy();

    const firstId = state.notifications[0].id;
    state = reducer(state, notificationDismissed(firstId));
    expect(state.notifications).toHaveLength(1);
    expect(state.notifications[0].message).toBe('오류');
  });

  it('notificationEnqueued defaults to info severity', () => {
    const state = reducer(initialState(), notificationEnqueued('안내'));
    expect(state.notifications[0].severity).toBe('info');
  });
});
