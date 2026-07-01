/**
 * 인증/권한 타입 (ui_spec §7.1).
 */

/** 사용자 역할. */
export type Role = 'developer' | 'administrator' | 'manager' | 'operator';

export interface User {
  id: string;
  name: string;
  role: Role;
}

export interface LoginCredentials {
  username: string;
  password: string;
  /** 개발용 스텁 로그인에서 역할 선택(백엔드 연결 시 제거). */
  role?: Role;
}

export interface AuthResult {
  token: string;
  user: User;
}

export type AuthStatus = 'anonymous' | 'authenticating' | 'authenticated' | 'error';
