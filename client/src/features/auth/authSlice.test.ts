import { describe, expect, it } from 'vitest';
import reducer, { loggedOut, login } from './authSlice';

function initialState() {
  return reducer(undefined, { type: '@@INIT' });
}

describe('auth slice', () => {
  it('초기 상태는 anonymous', () => {
    const state = initialState();
    expect(state.status).toBe('anonymous');
    expect(state.token).toBeNull();
  });

  it('login.pending 은 authenticating 으로 전환', () => {
    const state = reducer(initialState(), { type: login.pending.type });
    expect(state.status).toBe('authenticating');
  });

  it('login.fulfilled 는 토큰/사용자를 설정하고 authenticated', () => {
    const payload = { token: 'tok', user: { id: 'u1', name: 'u1', role: 'operator' as const } };
    const state = reducer(initialState(), { type: login.fulfilled.type, payload });
    expect(state.status).toBe('authenticated');
    expect(state.token).toBe('tok');
    expect(state.user?.role).toBe('operator');
  });

  it('login.rejected 는 error 상태 + 메시지', () => {
    const state = reducer(initialState(), { type: login.rejected.type, error: { message: 'nope' } });
    expect(state.status).toBe('error');
    expect(state.error).toBe('nope');
  });

  it('loggedOut 은 세션을 비운다', () => {
    const authed = reducer(initialState(), {
      type: login.fulfilled.type,
      payload: { token: 'tok', user: { id: 'u1', name: 'u1', role: 'developer' as const } },
    });
    const state = reducer(authed, loggedOut());
    expect(state.status).toBe('anonymous');
    expect(state.token).toBeNull();
    expect(state.user).toBeNull();
  });
});
