import { describe, expect, it, vi } from 'vitest';
import reducer, { languageChosen, loggedOut, login, logout } from './authSlice';
import { normalizeRole } from './authTypes';
import { ApiError } from '../../api/types';

const post = vi.hoisted(() => vi.fn<(path: string, body?: unknown, options?: unknown) => Promise<unknown>>());
vi.mock('../../api/client', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../api/client')>();
  return { ...actual, apiClient: { ...actual.apiClient, post } };
});

function initialState() {
  return reducer(undefined, { type: '@@INIT' });
}

const session = (role: 'operator' | 'developer') => ({
  token: 'acc',
  refreshToken: 'ref',
  fleetToken: 'flt',
  user: { id: 'u1', name: 'u1', role },
});

describe('auth slice', () => {
  it('starts anonymous', () => {
    const state = initialState();
    expect(state.status).toBe('anonymous');
    expect(state.token).toBeNull();
    expect(state.refreshToken).toBeNull();
  });

  it('login.pending moves to authenticating', () => {
    const state = reducer(initialState(), { type: login.pending.type });
    expect(state.status).toBe('authenticating');
  });

  it('login.fulfilled sets the access and refresh tokens and the user, and authenticates', () => {
    const state = reducer(initialState(), { type: login.fulfilled.type, payload: session('operator') });
    expect(state.status).toBe('authenticated');
    expect(state.token).toBe('acc');
    expect(state.refreshToken).toBe('ref');
    expect(state.fleetToken).toBe('flt');
    expect(state.user?.role).toBe('operator');
  });

  it('a language pick rides on the signed-in user and does nothing when signed out', () => {
    const signedIn = reducer(initialState(), { type: login.fulfilled.type, payload: session('operator') });
    expect(reducer(signedIn, languageChosen('en')).user?.language).toBe('en');
    expect(reducer(initialState(), languageChosen('en')).user).toBeNull();
  });

  it('a refused login keeps the reason the server gave a code', async () => {
    const attempt = async (error: unknown) => {
      post.mockReset().mockRejectedValue(error);
      const action = await login({ username: 'u1', password: 'x' })(vi.fn(), () => ({}), undefined);
      return reducer(initialState(), action);
    };
    const locked = await attempt(new ApiError(423, 'the account is locked', { reason_code: 'account.locked' }));
    expect(locked.status).toBe('error');
    expect(locked.error).toEqual({
      kind: 'refused',
      message: 'the account is locked',
      problem: { reason_code: 'account.locked' },
    });
    // A disabled account is a 401 too, and is not a wrong password.
    const disabled = await attempt(new ApiError(401, 'the account is off', { reason_code: 'auth.account_disabled' }));
    expect(disabled.error).toMatchObject({ kind: 'refused', message: 'the account is off' });
    expect((await attempt(new ApiError(502, '502 Bad Gateway'))).error).toEqual({
      kind: 'failed',
      message: '502 Bad Gateway',
    });
    expect((await attempt(new TypeError('Failed to fetch'))).error).toEqual({ kind: 'noAnswer' });
  });

  it('loggedOut clears the session', () => {
    const authed = reducer(initialState(), { type: login.fulfilled.type, payload: session('developer') });
    const state = reducer(authed, loggedOut());
    expect(state.status).toBe('anonymous');
    expect(state.token).toBeNull();
    expect(state.refreshToken).toBeNull();
    expect(state.fleetToken).toBeNull();
    expect(state.user).toBeNull();
  });
});

describe('normalizeRole', () => {
  it('normalizes a capitalized server role to a lowercase client Role', () => {
    expect(normalizeRole('Operator')).toBe('operator');
    expect(normalizeRole('Administrator')).toBe('administrator');
  });

  it('throws on an unknown role', () => {
    expect(() => normalizeRole('Wizard')).toThrow();
  });
});

describe('logout', () => {
  const signedIn = () => ({
    auth: reducer(initialState(), { type: login.fulfilled.type, payload: session('operator') }),
  });

  it('tells the server with the access token and clears the session without waiting for the answer', async () => {
    post.mockReset().mockReturnValue(new Promise(() => {}));
    const dispatch = vi.fn();
    await logout()(dispatch, signedIn, undefined);
    expect(post).toHaveBeenCalledWith('/auth/logout', undefined, { headers: { Authorization: 'Bearer acc' } });
    expect(dispatch).toHaveBeenCalledWith(loggedOut());
  });

  it('still clears the session when the server is down', async () => {
    post.mockReset().mockRejectedValue(new Error('down'));
    const dispatch = vi.fn();
    await logout()(dispatch, signedIn, undefined);
    expect(dispatch).toHaveBeenCalledWith(loggedOut());
  });
});
