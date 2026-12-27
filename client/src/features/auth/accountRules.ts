import type { TFunction } from 'i18next';

/** Reserved usernames, same as the server (case-insensitive); checked in the form before the server's 422. */
const RESERVED_USERNAMES = ['admin', 'administrator', 'developer', 'manager', 'operator'];

/** Server limit on a username (`MAX_USERNAME_CHARS`), in characters. */
const MAX_USERNAME_CHARS = 100;

/** Server password policy (`validate_password`); both limits count bytes. */
const MIN_PASSWORD_LEN = 8;
const MAX_PASSWORD_BYTES = 72;

/** Server limit on the contact of an account asked for (`CONTACT_MAX_CHARS`), in characters. */
export const CONTACT_MAX_CHARS = 300;

/** Length as the server counts it: code points, not UTF-16 units, so an emoji is one character. */
export const charCount = (text: string): number => [...text].length;

export type UsernameProblem = 'required' | 'tooLong' | 'reserved';

/** What the server would refuse in a username already trimmed, or `null`. */
export function usernameProblem(username: string): UsernameProblem | null {
  if (!username) return 'required';
  if (charCount(username) > MAX_USERNAME_CHARS) return 'tooLong';
  return RESERVED_USERNAMES.includes(username.toLowerCase()) ? 'reserved' : null;
}

export type PasswordProblem = 'required' | 'tooShort' | 'tooLong';

/** What the server would refuse in a password, or `null`. */
export function passwordProblem(password: string): PasswordProblem | null {
  if (!password) return 'required';
  const bytes = new TextEncoder().encode(password).length;
  if (bytes < MIN_PASSWORD_LEN) return 'tooShort';
  return bytes > MAX_PASSWORD_BYTES ? 'tooLong' : null;
}

/** The words for a username problem, for the helper line under the field. */
export function usernameWords(t: TFunction<'solution'>, problem: UsernameProblem): string {
  switch (problem) {
    case 'required':
      return t('users.validation.usernameRequired');
    case 'tooLong':
      return t('users.validation.usernameMax', { max: MAX_USERNAME_CHARS });
    case 'reserved':
      return t('users.validation.usernameReserved');
  }
}

/** The words for a password problem, for the helper line under the field. */
export function passwordWords(t: TFunction<'solution'>, problem: PasswordProblem): string {
  switch (problem) {
    case 'required':
      return t('users.validation.passwordRequired');
    case 'tooShort':
      return t('users.validation.passwordMin', { min: MIN_PASSWORD_LEN });
    case 'tooLong':
      return t('users.validation.passwordMax', { max: MAX_PASSWORD_BYTES });
  }
}
