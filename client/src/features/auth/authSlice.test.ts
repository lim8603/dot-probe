import { describe, expect, it } from 'vitest';
import reducer, { loggedOut, login } from './authSlice';
import { normalizeRole } from './authTypes';

function initialState() {
  return reducer(undefined, { type: '@@INIT' });
}

const session = (role: 'operator' | 'developer') => ({
  token: 'acc',
  refreshToken: 'ref',
  user: { id: 'u1', name: 'u1', role },
});

describe('auth slice', () => {
  it('초기 상태는 anonymous', () => {
    const state = initialState();
    expect(state.status).toBe('anonymous');
    expect(state.token).toBeNull();
    expect(state.refreshToken).toBeNull();
  });

  it('login.pending 은 authenticating 으로 전환', () => {
    const state = reducer(initialState(), { type: login.pending.type });
    expect(state.status).toBe('authenticating');
  });

  it('login.fulfilled 는 access/refresh 토큰과 사용자를 설정하고 authenticated', () => {
    const state = reducer(initialState(), { type: login.fulfilled.type, payload: session('operator') });
    expect(state.status).toBe('authenticated');
    expect(state.token).toBe('acc');
    expect(state.refreshToken).toBe('ref');
    expect(state.user?.role).toBe('operator');
  });

  it('login.rejected 는 error 상태 + 실패 종류(서버 문구는 싣지 않는다)', () => {
    const wrong = reducer(initialState(), {
      type: login.rejected.type,
      payload: 'invalidCredentials',
      error: { message: 'invalid username or password' },
    });
    expect(wrong.status).toBe('error');
    expect(wrong.error).toBe('invalidCredentials');
    const down = reducer(initialState(), { type: login.rejected.type, error: { message: 'boom' } });
    expect(down.error).toBe('failed');
  });

  it('loggedOut 은 세션을 비운다', () => {
    const authed = reducer(initialState(), { type: login.fulfilled.type, payload: session('developer') });
    const state = reducer(authed, loggedOut());
    expect(state.status).toBe('anonymous');
    expect(state.token).toBeNull();
    expect(state.refreshToken).toBeNull();
    expect(state.user).toBeNull();
  });
});

describe('normalizeRole', () => {
  it('서버 대문자 역할을 클라이언트 소문자 Role 로 정규화', () => {
    expect(normalizeRole('Operator')).toBe('operator');
    expect(normalizeRole('Administrator')).toBe('administrator');
  });

  it('알 수 없는 역할은 예외', () => {
    expect(() => normalizeRole('Wizard')).toThrow();
  });
});
