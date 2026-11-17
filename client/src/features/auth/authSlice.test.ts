import { describe, expect, it, vi } from 'vitest';
import reducer, { languageChosen, loggedOut, login, logout } from './authSlice';
import { normalizeRole } from './authTypes';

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

  it('login.rejected sets error with the failure kind, not the server message', () => {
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
