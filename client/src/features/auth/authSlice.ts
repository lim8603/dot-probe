import { createAsyncThunk, createSlice } from '@reduxjs/toolkit';
import { apiClient } from '../../api/client';
import { ApiError } from '../../api/types';
import {
  normalizeRole,
  type AuthResult,
  type AuthStatus,
  type LoginCredentials,
  type TokenResponse,
  type User,
} from './authTypes';

/**
 * auth slice (ui_spec §7.1) — JWT access/refresh 토큰 + 사용자/역할.
 * 토큰/사용자는 localStorage 에 지속(초기 복원은 여기서, 저장은 store 리스너에서).
 */

export const AUTH_STORAGE_KEY = 'probe.auth';

interface AuthState {
  token: string | null;
  refreshToken: string | null;
  user: User | null;
  status: AuthStatus;
  error: LoginError | null;
}

/** 로그인 실패의 종류 — 화면 문구는 로케일이 정한다(서버 영문 메시지를 그대로 띄우지 않는다). */
export type LoginError = 'invalidCredentials' | 'failed';

function restore(): Pick<AuthState, 'token' | 'refreshToken' | 'user'> {
  const empty = { token: null, refreshToken: null, user: null };
  if (typeof localStorage === 'undefined') return empty;
  try {
    const raw = localStorage.getItem(AUTH_STORAGE_KEY);
    if (!raw) return empty;
    const parsed = JSON.parse(raw) as AuthResult;
    // Older persisted sessions predate refreshToken — coerce missing to null so
    // AuthState's `string | null` invariant holds.
    return { token: parsed.token, refreshToken: parsed.refreshToken ?? null, user: parsed.user };
  } catch {
    return empty;
  }
}

const restored = restore();

const initialState: AuthState = {
  token: restored.token,
  refreshToken: restored.refreshToken,
  user: restored.user,
  status: restored.token ? 'authenticated' : 'anonymous',
  error: null,
};

/**
 * 로그인 — Solution 서버 `/auth/login` 으로 자격증명을 검증하고 access/refresh 토큰과
 * 본인 식별(user_id/role)을 한 번에 받아 세션을 구성한다(TASK-136). 서버가 역할을
 * 응답에 실어주므로 별도 `/auth/me` 왕복은 없다. 서버엔 표시명이 없어 name 은 입력한
 * username 을 사용한다.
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
      return rejectWithValue(
        error instanceof ApiError && error.status === 401 ? 'invalidCredentials' : 'failed',
      );
    }
    return {
      token: tokens.access_token,
      refreshToken: tokens.refresh_token,
      user: { id: tokens.user_id, name: creds.username, role: normalizeRole(tokens.role) },
    };
  },
);

/**
 * 만료된 액세스 토큰 재발급 (#109).
 *
 * 서버는 refresh 토큰을 **회전**시킨다 — 응답의 새 refresh 토큰을 반드시
 * 저장해야 다음 재발급이 성립한다. 실패는 던지지 않고 `null` 로 접는다:
 * 호출자(api 클라이언트)는 "살렸다/못 살렸다"만 알면 되고, 못 살렸을 때의
 * 처리는 로그아웃 하나뿐이다.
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
        // 재발급 요청의 401 은 곧 '세션 끝'이다 — 복구 절차를 다시 타면 교착.
        { skipSessionRecovery: true },
      );
      return {
        token: tokens.access_token,
        refreshToken: tokens.refresh_token,
        user: { ...user, role: normalizeRole(tokens.role) },
      };
    } catch {
      return null;
    }
  },
);

const authSlice = createSlice({
  name: 'auth',
  initialState,
  reducers: {
    loggedOut(state) {
      state.token = null;
      state.refreshToken = null;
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
        state.user = action.payload.user;
        state.status = 'authenticated';
      })
      .addCase(login.rejected, (state, action) => {
        state.status = 'error';
        state.error = action.payload ?? 'failed';
      })
      .addCase(refreshSession.fulfilled, (state, action) => {
        // 재발급 실패는 여기서 세션을 건드리지 않는다 — 로그아웃은 api
        // 클라이언트가 `expire()` 로 한 번만 부른다(두 곳에서 지우면 경합).
        if (!action.payload) return;
        state.token = action.payload.token;
        state.refreshToken = action.payload.refreshToken;
        state.user = action.payload.user;
        state.status = 'authenticated';
      });
  },
});

export const { loggedOut } = authSlice.actions;
export default authSlice.reducer;
