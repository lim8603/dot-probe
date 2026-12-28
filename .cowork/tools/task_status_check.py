"""task_registry.md 의 상태 칸과 tasks/TASK-*.md 의 상태 행을 대조한다.

왜 있는가 — #208 에서 **넷이 어긋나 있었다**(TASK-160 · 172 · 181 · 188 이
registry 에서 `Planned` 인데 Task 문서는 `Done`, TASK-065 는 그 반대). 어긋난
원장은 조용히 틀린 추천을 낳는다: #208 이 그 칸 하나를 보고 이미 끝난 TASK 를
「다음 할 일」로 제시했다. §최소 동기화 규칙이 *「상태를 같은 의미로 유지한다」*
고 이미 적고 있었으므로, 필요한 것은 규칙이 아니라 **재는 도구**였다.

#288 부터 이월 표도 잰다(`carry_over_findings`) — 해소됐는데 남은 행 · 승격이 끝난 행 · 원장에 없는
Task 를 가리키는 트리거.

쓰는 법: 저장소 루트에서 `python .cowork/tools/task_status_check.py`
어긋나거나 접을 이월 행이 있으면 목록을 내고 종료 코드 1 — 「마무리」 절차에서 돌린다.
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
    """상태 칸의 **첫 낱말**로 가른다 — 「In Progress — S1 Done」 · 「Done (#071) — Sage Review Pass」
    처럼 뒤 설명에 섞인 낱말을 읽으면 진행 중을 완료로(또는 그 반대로) 센다(#288)."""
    return status.lstrip().startswith(("Done", "완주"))


STATE = os.path.join(".cowork", "06_evolution", "project_state.md")


def carry_over_findings(reg):
    """이월 표(project_state `| **Bnn** | 항목 | 트리거 | 출처 |`)에서 접어야 할 행을 찾는다.

    #288 에 해소된 행 셋이 표에 남아 있었고(B44 · B46 · B84) 트리거가 계획에 없는 일을 가리키는 행이
    있었다(B99). 일을 끝낸 세션이 이월 표까지 돌아오지 않으면 생긴다 — 마감 때 잰다.
    - 종결: 트리거 칸이 「✅ … 종결」인데 행이 남음
    - 승격 끝: 항목 칸이 🔼 이고 승격한 Task 가 모두 Done
    - 없는 Task: 트리거가 원장에 없는 Task 를 가리킴
    - 확인: 트리거가 Done 인 Task 를 가리킴(「TASK-179 S1 뒤 현장 요구」처럼 조건이 더 붙은 행도 걸린다 — 읽고 판단)
    """
    out = []
    if not os.path.exists(STATE):
        return out
    for line in io.open(STATE, encoding="utf-8").read().split("\n"):
        m = re.match(r"^\| \*\*(B\d+)\*\* \|", line)
        if not m:
            continue
        cells = [c.strip() for c in line.split("|")]
        if len(cells) < 5:
            continue
        bid, item, trigger = m.group(1), cells[2], cells[3]
        if "✅" in trigger and "종결" in trigger:
            out.append((bid, "종결", "트리거 칸이 종결을 적었는데 행이 남았다"))
            continue
        if "🔼" in item:
            promoted = re.findall(r"TASK-\d+", item)
            if promoted and all(is_done(reg.get(t, "")) for t in promoted):
                out.append((bid, "승격 끝", " · ".join(sorted(set(promoted))) + " 가 모두 Done"))
                continue
        for t in sorted(set(re.findall(r"TASK-\d+", trigger))):
            if t not in reg:
                out.append((bid, "없는 Task", f"트리거의 {t} 가 원장에 없다"))
            elif is_done(reg[t]):
                out.append((bid, "확인", f"트리거의 {t} 가 Done — {trigger[:60]}"))
    return out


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

    # 「확인」은 조건이 더 붙은 행도 걸리므로 알리기만 한다. 나머지 셋은 접어야 하는 행이다.
    carry = carry_over_findings(reg)
    for bid, kind, why in carry:
        print(f"이월 {bid} [{kind}] {why}")
    must_fold = [c for c in carry if c[1] != "확인"]
    print(f"이월 점검 · 접을 것 {len(must_fold)} · 확인 {len(carry) - len(must_fold)}")

    # 문서 위생(H1 – H11 · document_hygiene.md)도 같은 자리에서 잰다 — 마감 때 한 번에.
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import hygiene_check

    unclean = hygiene_check.main()
    return 1 if mismatched or must_fold or unclean else 0


if __name__ == "__main__":
    sys.exit(main())
