import type { SupportedLanguage } from '../../i18n';

/** User role. */
export type Role = 'developer' | 'administrator' | 'manager' | 'operator';

/**
 * Role ladder, highest first.
 *
 * Permissions form a four-level inclusion: developer > administrator > manager > operator.
 * Every rule is therefore a single minimum role (`MINIMUM_ROLE` in `rbac.ts`).
 *
 * The order of this array is the ladder. Listing permissions per role instead lets the
 * inclusion break silently, e.g. a permission granted to administrator but not developer.
 */
export const ROLE_LADDER: readonly Role[] = [
  'developer',
  'administrator',
  'manager',
  'operator',
];

/**
 * Normalizes a server role string (capitalized, e.g. `Operator`) to a client `Role`.
 * Throws on an unknown value so the login fails.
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
  /** The language the person chose; absent until they choose one (the console opens in Korean). */
  language?: SupportedLanguage;
}

export interface LoginCredentials {
  username: string;
  password: string;
}

/** Client session: access token, refresh token and user. */
export interface AuthResult {
  token: string;
  refreshToken: string;
  /** The token the fleet and the order simulator take; Solution refuses it (ADR-029). */
  fleetToken: string;
  user: User;
}

/**
 * Response of `/auth/login` and `/auth/refresh`. It carries `user_id` and `role`, so no
 * `/auth/me` round trip is needed after login.
 */
export interface TokenResponse {
  access_token: string;
  refresh_token: string;
  fleet_token: string;
  token_type: string;
  expires_in: number;
  user_id: string;
  role: string;
  /** Present on sign-in once the person has chosen a language. */
  language?: string;
}

export type AuthStatus = 'anonymous' | 'authenticating' | 'authenticated' | 'error';
