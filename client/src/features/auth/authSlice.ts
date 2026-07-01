import { createAsyncThunk, createSlice } from '@reduxjs/toolkit';
import type { AuthResult, AuthStatus, LoginCredentials, User } from './authTypes';

/**
 * auth slice (ui_spec §7.1) — JWT 토큰 + 사용자/역할.
 * 토큰/사용자는 localStorage 에 지속(초기 복원은 여기서, 저장은 store 리스너에서).
 */

export const AUTH_STORAGE_KEY = 'probe.auth';

interface AuthState {
  token: string | null;
  user: User | null;
  status: AuthStatus;
  error: string | null;
}

function restore(): Pick<AuthState, 'token' | 'user'> {
  if (typeof localStorage === 'undefined') return { token: null, user: null };
  try {
    const raw = localStorage.getItem(AUTH_STORAGE_KEY);
    if (!raw) return { token: null, user: null };
    const parsed = JSON.parse(raw) as AuthResult;
    return { token: parsed.token, user: parsed.user };
  } catch {
    return { token: null, user: null };
  }
}

const restored = restore();

const initialState: AuthState = {
  token: restored.token,
  user: restored.user,
  status: restored.token ? 'authenticated' : 'anonymous',
  error: null,
};

/**
 * 개발용 스텁 로그인 — 백엔드 미비 동안 자격증명 검증 없이 선택 역할로 세션 생성.
 * TODO(백엔드 연결): `apiClient.post<AuthResult>('/auth/login', creds)` 로 교체.
 */
function stubLogin(creds: LoginCredentials): AuthResult {
  const role = creds.role ?? 'developer';
  return {
    token: `stub.${role}.${crypto.randomUUID()}`,
    user: { id: creds.username || role, name: creds.username || role, role },
  };
}

export const login = createAsyncThunk('auth/login', async (creds: LoginCredentials) => {
  // 백엔드 연결 시 이 본문을 apiClient 호출로 교체한다.
  return stubLogin(creds);
});

const authSlice = createSlice({
  name: 'auth',
  initialState,
  reducers: {
    loggedOut(state) {
      state.token = null;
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
