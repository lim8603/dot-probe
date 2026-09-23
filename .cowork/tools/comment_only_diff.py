"""주석 정리가 **코드를 건드리지 않았는지** 기계로 확인한다 (TASK-190 G3).

두 판(기준 커밋 · 작업 트리)을 `source_lexer` 로 잘라 주석을 뺀 토큰열을 비교한다.
- 같으면 = 주석 · 공백만 바뀜 → 통과.
- 문자열 리터럴만 다르면 = 테스트 메시지 · OpenAPI 설명 같은 **글 변경** → 목록으로 보고(사람이 본다).
- 코드 토큰이 다르면 = **동작이 바뀔 수 있다** → 실패.

쓰는 법 (저장소 루트):
    python .cowork/tools/comment_only_diff.py [--base HEAD] [--allow-strings] [경로 …]
경로를 주면 그 아래의 바뀐 파일만 본다. 종료 코드 0 = 통과 · 1 = 코드 변경 · 2 = 문자열만 변경
(`--allow-strings` 면 2 도 0). 새 파일 · 지운 파일 · 지원하지 않는 확장자는 따로 알린다.
"""

import argparse
import difflib
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from source_lexer import code_stream, kind_of, lex  # noqa: E402


def git(*args):
    return subprocess.run(["git", *args], capture_output=True, text=True, encoding="utf-8").stdout


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="HEAD")
    ap.add_argument("--allow-strings", action="store_true")
    ap.add_argument("paths", nargs="*")
    a = ap.parse_args()

    changed = [p for p in git("diff", "--name-status", a.base, "--", *a.paths).splitlines() if p]
    code_changes, string_changes, other = [], [], []
    passed = 0
    for row in changed:
        status, path = row.split("\t")[0], row.split("\t")[-1]
        kind = kind_of(path)
        if status[0] in "AD" or kind is None:
            other.append(f"{status[0]} {path}")
            continue
        before = git("show", f"{a.base}:{path}")
        with open(path, encoding="utf-8") as f:
            after = f.read()
        s0, s1 = code_stream(lex(before, kind), kind), code_stream(lex(after, kind), kind)
        if s0 == s1:
            passed += 1
            continue
        codes0 = [v for k, v in s0 if k == "code"]
        codes1 = [v for k, v in s1 if k == "code"]
        if codes0 != codes1 or len(s0) != len(s1):
            sm = difflib.SequenceMatcher(a=codes0, b=codes1, autojunk=False)
            ops = [op for op in sm.get_opcodes() if op[0] != "equal"][:3]
            detail = "; ".join(f"{op} {' '.join(codes0[i1:i2])[:60]!r} -> {' '.join(codes1[j1:j2])[:60]!r}" for op, i1, i2, j1, j2 in ops)
            code_changes.append(f"{path}: {detail}")
        else:
            diffs = [(v0, v1) for (k0, v0), (_, v1) in zip(s0, s1) if v0 != v1]
            string_changes.append((path, diffs))

    print(f"comment-only: {passed} file(s)")
    for o in other:
        print(f"  not compared: {o}")
    if string_changes:
        print(f"string literals changed: {len(string_changes)} file(s)")
        for path, diffs in string_changes:
            print(f"  {path} ({len(diffs)})")
            for v0, v1 in diffs[:5]:
                print(f"    - {v0[:100]}")
                print(f"    + {v1[:100]}")
    if code_changes:
        print(f"CODE CHANGED: {len(code_changes)} file(s)")
        for c in code_changes:
            print(f"  {c}")
        return 1
    if string_changes and not a.allow_strings:
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
