/**
 * 인증/권한 타입 (ui_spec §7.1).
 */

/** 사용자 역할. */
export type Role = 'developer' | 'administrator' | 'manager' | 'operator';

const ROLES: readonly Role[] = ['developer', 'administrator', 'manager', 'operator'];

/**
 * 서버 역할 문자열(대문자, 예: `Operator`)을 클라이언트 Role 로 정규화한다.
 * 알 수 없는 값이면 로그인이 실패하도록 예외를 던진다.
 */
export function normalizeRole(raw: string): Role {
  const lower = raw.toLowerCase();
  if ((ROLES as readonly string[]).includes(lower)) return lower as Role;
  throw new Error(`unknown role from server: ${raw}`);
}

export interface User {
  id: string;
  name: string;
  role: Role;
}

export interface LoginCredentials {
  username: string;
  password: string;
}

/** 클라이언트 세션 — access 토큰 + refresh 토큰 + 사용자. */
export interface AuthResult {
  token: string;
  refreshToken: string;
  user: User;
}

/**
 * 백엔드 `/auth/login`·`/auth/refresh` 응답 (interface_contract §5.2.1).
 * `user_id`/`role`을 함께 실어 로그인 후 별도 `/auth/me` 왕복이 불필요하다.
 */
export interface TokenResponse {
  access_token: string;
  refresh_token: string;
  token_type: string;
  expires_in: number;
  user_id: string;
  role: string;
}

export type AuthStatus = 'anonymous' | 'authenticating' | 'authenticated' | 'error';
