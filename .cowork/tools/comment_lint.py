"""주석 규칙 위반을 센다 (TASK-190 G5 · 규칙 정본 = 전역 `code-comments` 스킬 + `.claude/skills/probe-code-comments/SKILL.md`).

잡는 것 — 주석 안의
- **한글**(주석은 영문만),
- **추적 흔적**(오류): `TASK-123` · `MS-007` · `#213` 같은 세션 번호 · `Master` / `마스터` · `Amendment 2`,
- **추적 흔적 의심**(경고): `B63` · `S2` · `D10` 같은 백로그 · 슬라이스 · 결정 번호(`S3` 스토리지처럼 오탐이 있다).

쓰는 법 (저장소 루트):
    python .cowork/tools/comment_lint.py [--list] [--warn] [경로 …]
경로가 없으면 추적 중인 전체 소스(마이그레이션 · 생성물 · `.cowork/` · `design/` · `docs/` 제외).
`#` 주석 파일(`.ps1` · `.yml` · `.yaml` · `.toml`)은 줄 머리 `#` 과 PowerShell `<# #>` 블록만 주석으로 본다.
`--list` = 위반 줄을 보인다 · `--warn` = 경고 줄도 보인다. 종료 코드 1 = 오류 위반이 있다.
"""

import argparse
import collections
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from source_lexer import kind_of, lex  # noqa: E402

HANGUL = re.compile(r"[가-힣]")
# "master data" / "master-detail" are domain terms, not the person.
TRACE = re.compile(r"\bTASK-\d+|\bMS-\d{3}\b|(?<![\w&/#])#\d{3}\b|\bMaster\b(?![\s-]*(?:data|detail))|마스터|\bAmendment\s*\d|\b[Ss]lice\s*[①-⑳]")
SUSPECT = re.compile(r"\b[BSD]\d{1,2}\b")
EXCLUDE = ("/migrations/", "/generated", "proto/probe-proto/src/", ".cowork/", "design/", "docs/")
HASH_EXT = (".ps1", ".yml", ".yaml", ".toml")


def hash_comments(text):
    """`#` 주석 파일을 lex 와 같은 (종류, 값, 시작 줄) 목록으로 — 주석 줄만 낸다."""
    out, block = [], False
    for ln, line in enumerate(text.split("\n"), 1):
        s = line.strip()
        if block or s.startswith("<#"):
            out.append(("comment", line, ln))
            block = "#>" not in s
        elif s.startswith("#") and not s.startswith("#!"):
            out.append(("comment", line, ln))
    return out


def targets(paths):
    files = subprocess.run(["git", "ls-files", "--", *paths], capture_output=True, text=True, encoding="utf-8").stdout.split("\n")
    return [f for f in files if f and (kind_of(f) or f.endswith(HASH_EXT)) and not any(x in "/" + f for x in EXCLUDE)]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--warn", action="store_true")
    ap.add_argument("paths", nargs="*")
    a = ap.parse_args()

    totals = collections.Counter()
    per_file = []
    for path in targets(a.paths):
        with open(path, encoding="utf-8") as f:
            text = f.read()
        tokens = lex(text, kind_of(path)) if kind_of(path) else hash_comments(text)
        hits = collections.Counter()
        lines = []
        for k, v, ln in tokens:
            if k != "comment":
                continue
            for off, text in enumerate(v.split("\n")):
                tags = []
                if HANGUL.search(text):
                    tags.append("korean")
                if TRACE.search(text):
                    tags.append("trace")
                if SUSPECT.search(text):
                    tags.append("suspect")
                for t in tags:
                    hits[t] += 1
                if tags and (a.warn or tags != ["suspect"]):
                    lines.append(f"    {ln + off}: [{','.join(tags)}] {text.strip()[:110]}")
        if hits:
            totals.update(hits)
            per_file.append((path, hits, lines))

    for path, hits, lines in per_file:
        if hits["korean"] or hits["trace"] or (a.warn and hits["suspect"]):
            print(f"{path}: korean {hits['korean']} · trace {hits['trace']} · suspect {hits['suspect']}")
            if a.list:
                print("\n".join(lines))
    print(f"total: korean {totals['korean']} · trace {totals['trace']} · suspect {totals['suspect']} (files {len(per_file)})")
    return 1 if totals["korean"] or totals["trace"] else 0


if __name__ == "__main__":
    sys.exit(main())
