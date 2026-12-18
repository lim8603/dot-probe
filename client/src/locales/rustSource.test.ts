import { describe, expect, it } from 'vitest';

import { withoutComments } from './rustSource';

describe('withoutComments', () => {
  it('drops line and nested block comments and keeps the code around them', () => {
    expect(withoutComments('a // b\nc /* d /* e */ f */ g')).toBe('a \nc  g');
  });

  it('keeps strings whole, slashes and escaped quotes inside them included', () => {
    const src = 'let s = "x // y \\" /* z"; // gone';
    expect(withoutComments(src)).toBe('let s = "x // y \\" /* z"; ');
  });

  it('keeps raw strings whole, byte raw strings included', () => {
    expect(withoutComments('r#"a "// b"# c // d')).toBe('r#"a "// b"# c ');
    expect(withoutComments('br#"x "// y"#; // c')).toBe('br#"x "// y"#; ');
  });

  it('reads a char literal holding a quote or a brace as one char, and lifetimes as code', () => {
    expect(withoutComments(`let q = '"'; // c\nlet b = '{'; let e = '\\''; fn f<'a>(x: &'a str) {} // d`)).toBe(
      `let q = '"'; \nlet b = '{'; let e = '\\''; fn f<'a>(x: &'a str) {} `,
    );
  });
});
