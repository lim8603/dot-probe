import { createAsyncThunk, createSlice } from '@reduxjs/toolkit';
import { apiClient } from '../../api/client';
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
  error: string | null;
}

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
export const login = createAsyncThunk<AuthResult, LoginCredentials>(
  'auth/login',
  async (creds) => {
    const tokens = await apiClient.post<TokenResponse>('/auth/login', {
      username: creds.username,
      password: creds.password,
    });
    return {
      token: tokens.access_token,
      refreshToken: tokens.refresh_token,
      user: { id: tokens.user_id, name: creds.username, role: normalizeRole(tokens.role) },
    };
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
        state.error = action.error.message ?? 'login failed';
      });
  },
});

export const { loggedOut } = authSlice.actions;
export default authSlice.reducer;
