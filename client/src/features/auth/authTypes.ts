/**
 * 인증/권한 타입 (ui_spec §7.1).
 */

/** 사용자 역할. */
export type Role = 'developer' | 'administrator' | 'manager' | 'operator';

/**
 * 역할 사다리 — **앞이 더 높다.**
 *
 * 권한 모델은 4단계 포함관계다 (Master #142): developer ⊃ administrator ⊃
 * manager ⊃ operator. 단순함을 위해 이렇게 정했으므로, 규칙은 전부 **최소 등급**
 * 하나로 표현된다 (`rbac.ts` `MINIMUM_ROLE`).
 *
 * ⚠ 이 배열의 순서가 곧 사다리다. 역할별로 권한을 나열하면 포함관계가 조용히
 * 깨진다 — #092 가 `solution:promote` 를 administrator 에만 주면서 developer 를
 * 떨어뜨린 것이 그 사례다 (#142 정정).
 */
export const ROLE_LADDER: readonly Role[] = [
  'developer',
  'administrator',
  'manager',
  'operator',
];

/**
 * 서버 역할 문자열(대문자, 예: `Operator`)을 클라이언트 Role 로 정규화한다.
 * 알 수 없는 값이면 로그인이 실패하도록 예외를 던진다.
 */
export function normalizeRole(raw: string): Role {
  const lower = raw.toLowerCase();
  if ((ROLE_LADDER as readonly string[]).includes(lower)) return lower as Role;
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
