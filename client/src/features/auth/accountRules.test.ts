import { describe, expect, it } from 'vitest';
import { charCount, passwordProblem, usernameProblem } from './accountRules';

describe('usernameProblem', () => {
  it('takes a name anyone could type at sign-in', () => {
    expect(usernameProblem('kim')).toBeNull();
    expect(usernameProblem('administrators')).toBeNull();
  });

  it('refuses none at all and a reserved one in any case', () => {
    expect(usernameProblem('')).toBe('required');
    expect(usernameProblem('Admin')).toBe('reserved');
    expect(usernameProblem('OPERATOR')).toBe('reserved');
  });

  it('counts characters, not UTF-16 units', () => {
    expect(usernameProblem('가'.repeat(100))).toBeNull();
    expect(usernameProblem('😀'.repeat(100))).toBeNull();
    expect(usernameProblem('a'.repeat(101))).toBe('tooLong');
  });
});

describe('passwordProblem', () => {
  it('counts bytes at both ends', () => {
    expect(passwordProblem('')).toBe('required');
    expect(passwordProblem('1234567')).toBe('tooShort');
    expect(passwordProblem('12345678')).toBeNull();
    // Three characters of nine bytes.
    expect(passwordProblem('가나다')).toBeNull();
    expect(passwordProblem('a'.repeat(72))).toBeNull();
    expect(passwordProblem('가'.repeat(25))).toBe('tooLong');
  });
});

describe('charCount', () => {
  it('counts an emoji once', () => {
    expect(charCount('내선 1 😀')).toBe(6);
  });
});
