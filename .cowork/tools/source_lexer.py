"""소스 파일을 주석 · 문자열 · 코드 토큰으로 가르는 작은 어휘 분석기.

`comment_only_diff.py` 와 `comment_lint.py` 가 같이 쓴다. 컴파일러만큼 정확할 필요는 없다 —
두 판을 **같은 규칙으로** 자르면 되므로, 오판은 양쪽에 똑같이 일어나 비교를 흐리지 않는다.

지원: Rust(`.rs`) · `.proto` · TypeScript/JavaScript(`.ts` `.tsx` `.js` `.mjs`).
- Rust: 중첩 블록 주석 · raw 문자열 `r#"…"#` · 바이트/C 문자열 접두 · 문자 리터럴과 수명(`'a`) 구분.
- TS/JS: 템플릿 리터럴(`${…}` 안은 코드로 다시 자른다) · 정규식 리터럴(앞 토큰으로 나눗셈과 구분).
"""

import re

WORD = re.compile(r"[A-Za-z_\u0080-￿][\w\u0080-￿]*|\d[\w.]*")


def kind_of(path):
    if path.endswith((".rs", ".proto")):
        return "rust"
    if path.endswith((".ts", ".tsx", ".js", ".mjs", ".cjs")):
        return "ts"
    return None


def lex(text, kind):
    """(종류, 값, 시작 줄) 목록. 종류 = 'comment' | 'str' | 'code'."""
    out = []
    i, n, line = 0, len(text), 1

    def push(k, v, ln):
        out.append((k, v, ln))

    def last_code():
        for k, v, _ in reversed(out):
            if k == "code":
                return v
            if k == "str":
                return '"'
        return None

    while i < n:
        c = text[i]
        if c == "\n":
            line += 1
            i += 1
            continue
        if c.isspace():
            i += 1
            continue
        start_line = line
        # comments
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j == -1 else j
            push("comment", text[i:j], start_line)
            i = j
            continue
        if text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if kind == "rust" and text.startswith("/*", j):
                    depth += 1
                    j += 2
                elif text.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            push("comment", text[i:j], start_line)
            line += text.count("\n", i, j)
            i = j
            continue
        # strings
        if kind == "rust":
            m = re.match(r'(?:b|c)?r(#*)"', text[i:i + 300])
            if m and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
                hashes = m.group(1)
                end = text.find('"' + hashes, i + m.end())
                end = n if end == -1 else end + 1 + len(hashes)
                push("str", text[i:end], start_line)
                line += text.count("\n", i, end)
                i = end
                continue
            if c in "bc" and i + 1 < n and text[i + 1] == '"' and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
                i += 1
                c = '"'
            if c == '"':
                j = i + 1
                while j < n and text[j] != '"':
                    j += 2 if text[j] == "\\" else 1
                j += 1
                push("str", text[i:j], start_line)
                line += text.count("\n", i, j)
                i = j
                continue
            if c == "'":
                m = re.match(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'", text[i:i + 16])
                if m:
                    push("str", m.group(0), start_line)
                    i += m.end()
                    continue
                # lifetime or label
                m = WORD.match(text, i + 1)
                push("code", "'" + (m.group(0) if m else ""), start_line)
                i = m.end() if m else i + 1
                continue
        else:
            if c in "\"'":
                j = i + 1
                while j < n and text[j] != c and text[j] != "\n":
                    j += 2 if text[j] == "\\" else 1
                j += 1
                push("str", text[i:j], start_line)
                i = j
                continue
            if c == "`":
                j, depth, parts, seg = i + 1, 0, [], i
                while j < n:
                    if text[j] == "\\":
                        j += 2
                        continue
                    if text[j] == "`":
                        j += 1
                        break
                    if text.startswith("${", j):
                        k, d = j + 2, 1
                        while k < n and d:
                            if text[k] == "{":
                                d += 1
                            elif text[k] == "}":
                                d -= 1
                            k += 1
                        parts.append((text[j + 2:k - 1], start_line + text.count("\n", i, j + 2)))
                        j = k
                        continue
                    j += 1
                push("str", re.sub(r"\$\{.*?\}", "${}", text[i:j], flags=re.S), start_line)
                for p, p_line in parts:
                    for k, v, ln in lex(p, kind):
                        push(k, v, p_line + ln - 1)
                line += text.count("\n", i, j)
                i = j
                continue
            if c == "/":
                prev = last_code()
                if prev is None or (prev in "(,=:[!&|?{};+-*%<>~^" and prev != ")") or prev in ("return", "typeof", "case", "in", "of", "=>"):
                    m = re.match(r"/(?:\\.|\[(?:\\.|[^\]\n])*\]|[^/\\\n\[])+/[a-z]*", text[i:i + 500])
                    if m:
                        push("str", m.group(0), start_line)
                        i += m.end()
                        continue
        m = WORD.match(text, i)
        if m:
            push("code", m.group(0), start_line)
            i = m.end()
            continue
        push("code", c, start_line)
        i += 1
    return out


def code_stream(tokens, kind):
    """비교용 코드 · 문자열 토큰열. TSX 의 빈 JSX 식 `{}` (주석만 담았던 것)은 뺀다."""
    seq = [(k, v) for k, v, _ in tokens if k != "comment"]
    if kind != "ts":
        return seq
    out = []
    for item in seq:
        if item == ("code", "}") and out and out[-1] == ("code", "{"):
            out.pop()
            continue
        out.append(item)
    return out
