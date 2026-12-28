import { createAsyncThunk, createSlice, type PayloadAction } from '@reduxjs/toolkit';
import { apiClient } from '../../api/client';
import { ApiError, type ProblemDetail } from '../../api/types';
import { forgetUserNames } from './userNames';
import { isSupportedLanguage, type SupportedLanguage } from '../../i18n';
import {
  normalizeRole,
  type AuthResult,
  type AuthStatus,
  type LoginCredentials,
  type TokenResponse,
  type User,
} from './authTypes';

/**
 * Auth slice: JWT access and refresh tokens plus the user and role.
 * Tokens and user persist in `localStorage`; restored here, saved by a store listener.
 */

export const AUTH_STORAGE_KEY = 'probe.auth';

interface AuthState {
  token: string | null;
  refreshToken: string | null;
  fleetToken: string | null;
  user: User | null;
  status: AuthStatus;
  error: LoginError | null;
}

/**
 * Why a login failed, or another request made before signing in.
 *
 * - `refused`: the server gave the reason a code (a wrong password, a locked or disabled account).
 *   The `problem` is kept to be worded where it is shown, as the language can be switched there;
 *   `message` is what to say of a code the console has no words for.
 * - `failed`: any other answer; `message` is what is known of it.
 * - `noAnswer`: nothing answered.
 */
export type LoginError =
  | { kind: 'refused'; message: string; problem: ProblemDetail }
  | { kind: 'failed'; message: string }
  | { kind: 'noAnswer' };

/** Sorts the failure of a request made before signing in. */
export function loginErrorOf(error: unknown): LoginError {
  if (!(error instanceof ApiError)) return { kind: 'noAnswer' };
  const { message, problem } = error;
  return problem?.reason_code ? { kind: 'refused', message, problem } : { kind: 'failed', message };
}

function restore(): Pick<AuthState, 'token' | 'refreshToken' | 'fleetToken' | 'user'> {
  const empty = { token: null, refreshToken: null, fleetToken: null, user: null };
  if (typeof localStorage === 'undefined') return empty;
  try {
    const raw = localStorage.getItem(AUTH_STORAGE_KEY);
    if (!raw) return empty;
    // The store's session listener writes exactly these four fields together.
    const { token, refreshToken, fleetToken, user } = JSON.parse(raw) as AuthResult;
    return { token, refreshToken, fleetToken, user };
  } catch {
    return empty;
  }
}

const restored = restore();

const initialState: AuthState = {
  token: restored.token,
  refreshToken: restored.refreshToken,
  fleetToken: restored.fleetToken,
  user: restored.user,
  status: restored.token ? 'authenticated' : 'anonymous',
  error: null,
};

/**
 * Logs in against the Solution server's `/auth/login`, receiving the access and refresh
 * tokens and the caller's `user_id` and role in one response, so there is no `/auth/me`
 * round trip. The server has no display name, so `name` is the entered username.
 */
export const login = createAsyncThunk<AuthResult, LoginCredentials, { rejectValue: LoginError }>(
  'auth/login',
  async (creds, { rejectWithValue }) => {
    let tokens: TokenResponse;
    try {
      tokens = await apiClient.post<TokenResponse>('/auth/login', {
        username: creds.username,
        password: creds.password,
      });
    } catch (error) {
      return rejectWithValue(loginErrorOf(error));
    }
    return {
      token: tokens.access_token,
      refreshToken: tokens.refresh_token,
      fleetToken: tokens.fleet_token,
      user: {
        id: tokens.user_id,
        name: creds.username,
        role: normalizeRole(tokens.role),
        ...(isSupportedLanguage(tokens.language) ? { language: tokens.language } : {}),
      },
    };
  },
);

/**
 * The statuses with which `/auth/refresh` rules against the session: the token is invalid or
 * expired or its account is gone (401), or the account is locked (423). Any other failure is not a
 * ruling.
 */
const REFUSAL_STATUSES: readonly number[] = [401, 423];

/**
 * How long a refresh may stay open before the server is taken as not answering. Every recovery
 * waits on the one refresh in flight, so a connection that never answers must not hold it; the
 * bound is wide so that a busy server's late answer still counts.
 */
const REFRESH_DEADLINE_MS = 30_000;

/**
 * Refreshes an expired access token.
 *
 * The server rotates the refresh token, so the new one in the response must be stored or
 * the next refresh fails. The two failures end differently:
 *
 * - Refused (see {@link REFUSAL_STATUSES}), or nothing to refresh with: resolves to `null`, and
 *   the session is over.
 * - Unanswered (no connection, the deadline, a server or proxy error, an answer that is not a
 *   token pair): the thunk is rejected, and the session is kept as it is.
 */
export const refreshSession = createAsyncThunk<AuthResult | null, void, { state: { auth: AuthState } }>(
  'auth/refresh',
  async (_arg, { getState }) => {
    const { refreshToken, user } = getState().auth;
    if (!refreshToken || !user) return null;
    try {
      const tokens = await apiClient.post<TokenResponse>(
        '/auth/refresh',
        { refresh_token: refreshToken },
        // A 401 on the refresh request means the session is over; re-entering recovery would deadlock.
        { skipSessionRecovery: true, signal: AbortSignal.timeout(REFRESH_DEADLINE_MS) },
      );
      return {
        token: tokens.access_token,
        refreshToken: tokens.refresh_token,
        fleetToken: tokens.fleet_token,
        user: { ...user, role: normalizeRole(tokens.role) },
      };
    } catch (error) {
      if (error instanceof ApiError && REFUSAL_STATUSES.includes(error.status)) return null;
      throw error;
    }
  },
);

/**
 * Logs out: tells the server (`POST /auth/logout`) and clears the local session at once, without
 * waiting for the answer. The server keeps no session, so the call only lets it see the logout; a
 * server that is down or a token that has expired must never keep a person signed in.
 *
 * The access token goes in an explicit header: the local session is cleared in the same tick, and
 * a caller-set header also keeps a 401 from starting a token refresh for a session being ended.
 */
export const logout = createAsyncThunk<void, void, { state: { auth: AuthState } }>(
  'auth/logout',
  (_arg, { getState, dispatch }) => {
    const { token } = getState().auth;
    if (token) {
      void apiClient
        .post('/auth/logout', undefined, { headers: { Authorization: `Bearer ${token}` } })
        .catch(() => undefined);
    }
    forgetUserNames();
    dispatch(authSlice.actions.loggedOut());
  },
);

const authSlice = createSlice({
  name: 'auth',
  initialState,
  reducers: {
    /** The person picked a console language; it rides in the saved session. */
    languageChosen(state, action: PayloadAction<SupportedLanguage>) {
      if (state.user) state.user.language = action.payload;
    },
    /** The sign-in page is left, and with it why the last sign-in failed. */
    loginErrorCleared(state) {
      if (state.status !== 'error') return;
      state.status = 'anonymous';
      state.error = null;
    },
    loggedOut(state) {
      state.token = null;
      state.refreshToken = null;
      state.fleetToken = null;
      state.user = null;
      state.status = 'anonymous';
      state.error = null;
    },
  },
  extraReducers: (builder) => {
    builder
      .addCase(login.pending, (state) => {
        state.status = 'authenticating';
        state.error = null;
      })
      .addCase(login.fulfilled, (state, action) => {
        state.token = action.payload.token;
        state.refreshToken = action.payload.refreshToken;
        state.fleetToken = action.payload.fleetToken;
        state.user = action.payload.user;
        state.status = 'authenticated';
      })
      .addCase(login.rejected, (state, action) => {
        state.status = 'error';
        state.error = action.payload ?? { kind: 'failed', message: action.error.message ?? '' };
      })
      .addCase(refreshSession.fulfilled, (state, action) => {
        // A refused refresh leaves the session alone here: the API client calls `expire()` once to
        // log out, and clearing it in two places would race.
        if (!action.payload) return;
        state.token = action.payload.token;
        state.refreshToken = action.payload.refreshToken;
        state.fleetToken = action.payload.fleetToken;
        state.user = action.payload.user;
        state.status = 'authenticated';
      });
  },
});

export const { languageChosen, loggedOut, loginErrorCleared } = authSlice.actions;
export default authSlice.reducer;
