"""task_registry.md 의 상태 칸과 tasks/TASK-*.md 의 상태 행을 대조한다.

왜 있는가 — #208 에서 **넷이 어긋나 있었다**(TASK-160 · 172 · 181 · 188 이
registry 에서 `Planned` 인데 Task 문서는 `Done`, TASK-065 는 그 반대). 어긋난
원장은 조용히 틀린 추천을 낳는다: #208 이 그 칸 하나를 보고 이미 끝난 TASK 를
「다음 할 일」로 제시했다. §최소 동기화 규칙이 *「상태를 같은 의미로 유지한다」*
고 이미 적고 있었으므로, 필요한 것은 규칙이 아니라 **재는 도구**였다.

쓰는 법: 저장소 루트에서 `python .cowork/tools/task_status_check.py`
어긋나면 목록을 내고 종료 코드 1 — 「마무리」 절차에서 돌린다.
"""

import io
import os
import re
import sys

ROOT = os.path.join(".cowork", "04_implementation")
TASKS = os.path.join(ROOT, "tasks")


def registry_status():
    """registry 한 행에서 (Task id -> 상태 칸). 취소선 · 굵게 표기는 벗긴다."""
    text = io.open(os.path.join(ROOT, "task_registry.md"), encoding="utf-8").read()
    out = {}
    for line in text.split("\n"):
        m = re.match(r"^\| [*~ ]*\[?(TASK-\d+)", line)
        if not m:
            continue
        cells = [c.strip() for c in line.split("|")]
        if len(cells) > 6:
            out.setdefault(m.group(1), re.sub(r"[*~]", "", cells[6]))
    return out


def document_status(path):
    """Task 문서 머리 표의 `| 상태 | … |` 한 행. 없으면 빈 문자열."""
    text = io.open(path, encoding="utf-8").read()
    for line in text.split("\n")[:40]:
        if line.startswith("| 상태"):
            return re.sub(r"[*~]", "", line.split("|")[2]).strip()
    return ""


def is_done(status):
    return "Done" in status or "완주" in status


def main():
    reg = registry_status()
    mismatched = []
    for name in sorted(os.listdir(TASKS)):
        m = re.match(r"(TASK-\d+)\.md$", name)
        if not m:
            continue
        tid = m.group(1)
        doc = document_status(os.path.join(TASKS, name))
        row = reg.get(tid, "(registry 에 행이 없다)")
        if is_done(row) != is_done(doc):
            mismatched.append((tid, row, doc))

    for tid, row, doc in mismatched:
        print(f"{tid}\n  registry: {row[:90]}\n  문서    : {doc[:90]}")
    print(f"\n대조 {len(reg)} 행 · 어긋남 {len(mismatched)}")
    return 1 if mismatched else 0


if __name__ == "__main__":
    sys.exit(main())
