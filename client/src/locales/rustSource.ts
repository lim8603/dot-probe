/**
 * Rust sources read as text by the tests that hold the console to codes the servers and the robot
 * declare.
 */

/**
 * The source without its comments (`//` to the line's end, block comments nested as Rust nests
 * them), so a code in a comment is not read. String literals, raw ones (`r#"…"#`, `br#"…"#`)
 * included, are kept whole, so slashes or quotes inside one are not taken for a comment or its end.
 * A char literal (`'"'`, `'\''`) is kept as one char; a lifetime (`'a`) is not one, as no quote
 * closes it right after its first char.
 */
export function withoutComments(src: string): string {
  let out = '';
  let i = 0;
  while (i < src.length) {
    const rest = src.slice(i);
    const raw = /^b?r(#*)"/.exec(rest);
    const char = /^'(?:\\.|[^\\'])'/.exec(rest);
    if (raw && !/[A-Za-z0-9_]/.test(src[i - 1] ?? '')) {
      const close = src.indexOf(`"${raw[1]}`, i + raw[0].length);
      const stop = close < 0 ? src.length : close + 1 + raw[1].length;
      out += src.slice(i, stop);
      i = stop;
    } else if (char) {
      out += char[0];
      i += char[0].length;
    } else if (src[i] === '"') {
      let j = i + 1;
      while (j < src.length && src[j] !== '"') j += src[j] === '\\' ? 2 : 1;
      out += src.slice(i, j + 1);
      i = j + 1;
    } else if (rest.startsWith('//')) {
      const nl = src.indexOf('\n', i);
      i = nl < 0 ? src.length : nl;
    } else if (rest.startsWith('/*')) {
      let depth = 0;
      do {
        if (src.startsWith('/*', i)) {
          depth += 1;
          i += 2;
        } else if (src.startsWith('*/', i)) {
          depth -= 1;
          i += 2;
        } else {
          i += 1;
        }
      } while (depth > 0 && i < src.length);
    } else {
      out += src[i];
      i += 1;
    }
  }
  return out;
}
