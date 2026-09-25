"""Rewrite comments by start line: recomment.py <spec.py>.

spec.py defines COMMENTS = {path: {line: new_text | None}}.
- line = the line where the comment token starts (as printed by dump_comments.py).
- A run of own-line `//` / `///` / `//!` comments on consecutive lines counts as one block;
  a tool directive (`// eslint-…`, `// @ts-…`, `/// <reference …>`) ends the run.
- None deletes the comment; a line left blank by the deletion is removed.
- new_text is plain text; the script adds the comment markers and indentation of the original.
"""
import runpy
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from source_lexer import kind_of, lex  # noqa: E402

spec = runpy.run_path(sys.argv[1])['COMMENTS']

DIRECTIVES = ('eslint-', '@ts-', 'prettier-ignore', '<reference', 'istanbul ', 'c8 ')


def is_directive(tok):
    """Tool directives end a `//` run so rewriting the prose above never swallows them."""
    body = tok.lstrip('/!').strip()
    return body.startswith(DIRECTIVES)



def render(orig, new, indent):
    lines = new.strip('\n').split('\n')
    if orig.startswith('/*'):
        opener = '/**' if orig.startswith('/**') else '/*'
        if len(lines) == 1:
            return f'{opener} {lines[0]} */'
        body = '\n'.join(f'{indent} * {l}'.rstrip() for l in lines)
        return f'{opener}\n{body}\n{indent} */'
    marker = '///' if orig.startswith('///') else '//!' if orig.startswith('//!') else '//'
    return ('\n' + indent).join(f'{marker} {l}'.rstrip() for l in lines)


for path, edits in spec.items():
    text = open(path, encoding='utf-8').read()
    kind = kind_of(path)
    toks = [(v, ln) for k, v, ln in lex(text, kind) if k == 'comment']
    starts = [0]
    for i, ch in enumerate(text):
        if ch == '\n':
            starts.append(i + 1)

    def locate(tok, ln):
        ls = starts[ln - 1]
        off = text.find(tok, ls)
        assert off != -1 and off < (starts[ln] if ln < len(starts) else len(text)), (path, ln, tok[:40])
        return off

    plan = []
    for line, new in edits.items():
        idx = next((i for i, (v, ln) in enumerate(toks) if ln == line), None)
        assert idx is not None, (path, line, 'no comment starts here')
        v, ln = toks[idx]
        start = locate(v, ln)
        line_start = starts[ln - 1]
        prefix = text[line_start:start]
        own_line = prefix.strip() == ''
        end = start + len(v)
        # extend a run of own-line // comments
        if own_line and v.startswith('//'):
            marker = v[:3] if v[:3] in ('///', '//!') else '//'
            j = idx + 1
            while j < len(toks):
                v2, ln2 = toks[j]
                if ln2 != toks[j - 1][1] + 1 or not v2.startswith(marker) or (marker == '//' and v2[:3] in ('///', '//!')):
                    break
                if is_directive(v2):
                    break
                s2 = locate(v2, ln2)
                if text[starts[ln2 - 1]:s2].strip():
                    break
                end = s2 + len(v2)
                j += 1
        if new is None and not own_line and v.startswith('/*'):
            # JSX comment `{/* ... */}`: drop the braces too, and the line if nothing remains.
            s, e = start, end
            while s > line_start and text[s - 1] in ' \t':
                s -= 1
            while e < len(text) and text[e] in ' \t':
                e += 1
            if s > line_start and text[s - 1] == '{' and e < len(text) and text[e] == '}':
                s, e = s - 1, e + 1
                nl = text.find('\n', e)
                rest_end = len(text) if nl == -1 else nl
                if text[line_start:s].strip() == '' and text[e:rest_end].strip() == '':
                    plan.append((line_start, rest_end + 1, ''))
                else:
                    plan.append((s, e, ''))
                continue
        if new is None:
            if own_line:
                nl = text.find('\n', end)
                cut_end = len(text) if nl == -1 else nl + 1
                plan.append((line_start, cut_end, ''))
            else:
                plan.append((start - (len(prefix) - len(prefix.rstrip())), end, ''))
        else:
            # A comment that starts mid-line (JSX `{/*`) takes the line's indentation.
            indent = prefix if own_line else prefix[:len(prefix) - len(prefix.lstrip())]
            plan.append((start, end, render(v, new, indent)))
    # Two keys inside one comment run would produce overlapping ranges and corrupt code.
    ordered = sorted(plan)
    for (s0, e0, _), (s1, _, _) in zip(ordered, ordered[1:]):
        assert e0 <= s1, (path, 'overlapping edits: two keys fall in one comment block', text[s0:s0 + 60])
    for s, e, r in sorted(plan, reverse=True):
        text = text[:s] + r + text[e:]
    open(path, 'w', encoding='utf-8', newline='\n').write(text)
    print('recommented', path, len(edits))
