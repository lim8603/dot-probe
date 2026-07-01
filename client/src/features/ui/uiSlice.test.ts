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
  it('themeModeToggled 는 light↔dark 를 전환한다', () => {
    let state = initialState();
    const first = state.themeMode;
    state = reducer(state, themeModeToggled());
    expect(state.themeMode).toBe(first === 'light' ? 'dark' : 'light');
    state = reducer(state, themeModeToggled());
    expect(state.themeMode).toBe(first);
  });

  it('themeModeSet 은 지정 모드로 설정한다', () => {
    const state = reducer(initialState(), themeModeSet('dark'));
    expect(state.themeMode).toBe('dark');
  });

  it('sidebarToggled 는 사이드바 상태를 뒤집는다', () => {
    const state = reducer(initialState(), sidebarToggled());
    expect(state.sidebarOpen).toBe(!initialState().sidebarOpen);
  });

  it('notificationEnqueued 는 id 를 부여해 큐에 추가하고, dismissed 는 해당 항목만 제거한다', () => {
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

  it('notificationEnqueued 의 기본 심각도는 info', () => {
    const state = reducer(initialState(), notificationEnqueued('안내'));
    expect(state.notifications[0].severity).toBe('info');
  });
});
