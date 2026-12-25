""".cowork 문서의 위생을 잰다 — 규칙은 `.cowork/01_cowork_protocol/document_hygiene.md`(H1 – H11)가 정본이다.

왜 있는가 — #436 에 상태 문서의 낡은 「다음」 칸 하나가 끝난 일을 다시 지시하게 했고, #438 재기에서
같은 종류가 원장 8 행 · 상태 문서 9 행 · Task 문서 7 개에 있었다. 규칙을 적어 두는 것만으로는 막지
못했으므로 잴 수 있는 것은 도구가 잰다.

쓰는 법: 저장소 루트에서 `python .cowork/tools/hygiene_check.py`(단독) — `task_status_check.py` 가
마감 절차에서 함께 부른다. 어긋남(E)이 있으면 종료 코드 1, 경고(W)만 있으면 0.

기록(세션 로그 · 이관 원문 · 반입 원문 · 리뷰 요청과 보고서)은 고치지 않는 문서라 재지 않는다.
"""

import glob
import io
import os
import posixpath
import re
import subprocess
import sys

COWORK = ".cowork"
IMPL = posixpath.join(COWORK, "04_implementation")
TASKS = posixpath.join(IMPL, "tasks")
DESIGN = posixpath.join(COWORK, "03_design_artifacts")
NOTES = posixpath.join(DESIGN, "design_notes")
ADRS = posixpath.join(DESIGN, "adrs")
STATE = posixpath.join(COWORK, "06_evolution", "project_state.md")
ENTRY_POINTS = ("CLAUDE.md", "AGENTS.md", "GEMINI.md", ".github/copilot-instructions.md")
RECORDS = (
    "/session_logs/",
    "state_archive.md",
    "knowledge_base_archive",
    "/imported_context/",
    "/sage/reviews/",
    "/sage/requests/",
    "/templates/",
    "design_briefs_retired.md",
)
# 남은 일의 항목을 늘어놓는 문서 — H11 이 `NNN-N` 꼴 번호를 잰다.
ITEM_DOCUMENTS = (
    posixpath.join(IMPL, "remaining_work.md"),
    posixpath.join(IMPL, "execution_plan.md"),
    posixpath.join(IMPL, "task_registry.md"),
    STATE,
)
# 상태 문서 활성 표의 한 칸 · 「다음 시작점」 한 문단이 이보다 길면 지난 서사가 쌓인 것이다.
CELL_LIMIT = 700
PARAGRAPH_LIMIT = 2500


def read(path):
    return io.open(path, encoding="utf-8").read()


def living_documents():
    """고칠 수 있는 문서 — `.cowork` 의 기록 밖 `.md` 와 네 진입점."""
    for folder, _, names in os.walk(COWORK):
        for name in names:
            path = posixpath.join(folder.replace("\\", "/"), name)
            if name.endswith(".md") and not any(r in "/" + path for r in RECORDS):
                yield path
    for path in ENTRY_POINTS:
        if os.path.exists(path):
            yield path


def cells(line):
    """표 한 행의 칸 — 역슬래시로 이스케이프한 세로줄은 가르지 않는다."""
    return [c.strip() for c in re.split(r"(?<![\\])[|]", line)]


def plain(text):
    return re.sub(r"[*~]", "", text).strip()


def registry_rows():
    """원장 한 행 = (Task id, 칸 목록)."""
    rows = {}
    for line in read(posixpath.join(IMPL, "task_registry.md")).split("\n"):
        m = re.match(r"^\| [*~ ]*(TASK-\d{3})[*~ ]* \|", line)
        if m:
            rows.setdefault(m.group(1), cells(line))
    return rows


def check_task_file_names():
    """H1 — `tasks/` 에는 `TASK-NNN.md` 만 둔다."""
    out = []
    for name in sorted(os.listdir(TASKS)):
        if name == ".gitkeep":
            continue
        if not re.match(r"TASK-\d{3}\.md$", name):
            out.append(("E", "H1", f"tasks/{name} — `TASK-NNN.md` 가 아니다(설계 · 조사 문서는 design_notes/ 로)"))
    return out


def check_suffixed_ids(documents):
    """H2 — 접미사가 붙은 Task 번호를 새로 쓰지 않는다. 스텝은 `TASK-NNN §X` · `TASK-NNN S3` 로 적는다."""
    out = []
    pattern = re.compile(r"TASK-\d{3}[A-Z]\b")
    for path, text in documents.items():
        for number, line in enumerate(text.split("\n"), 1):
            for m in pattern.finditer(line):
                before = line[max(0, m.start() - 12) : m.start()]
                if "옛 번호" in before or "구 " in before or "`TASK-NNNX`" in line or "꼴" in line[m.end() : m.end() + 6]:
                    continue
                out.append(("E", "H2", f"{path}:{number} {m.group(0)} — 접미사 번호(스텝이면 `TASK-NNN §X`)"))
    return out


def check_open_tasks(rows):
    """H3 · H4 — 열린 Task 는 문서가 있고, 문서 머리의 상태 줄은 원장 상태 칸과 같은 문장이며,
    문서가 끝났다고 표시한 스텝을 원장이 「남음」으로 적지 않는다."""
    out = []
    for task, row in sorted(rows.items()):
        if len(row) < 9:
            continue
        status = row[6]
        if not plain(status).startswith(("In Progress", "Parked")):
            continue
        path = posixpath.join(TASKS, task + ".md")
        if not os.path.exists(path):
            if plain(status).startswith("In Progress"):
                out.append(("E", "H3", f"{task} — 진행 중인데 Task 문서가 없다"))
            continue
        lines = read(path).split("\n")
        head = next((l for l in lines[:40] if l.startswith("| 상태")), None)
        expected = "| 상태 | " + status.replace("](tasks/", "](") + " |"
        if head is None:
            out.append(("E", "H3", f"{task} — 문서 머리에 `| 상태 |` 줄이 없다"))
        elif head != expected:
            out.append(("E", "H3", f"{task} — 문서 머리의 상태 줄이 원장 상태 칸과 다르다(원장을 고친 뒤 문서에 그대로 옮긴다)"))
        left = status.rsplit("남음 =", 1)
        if len(left) == 2:
            finished = set()
            for line in lines:
                m = re.match(r"^\| \**(S\d+[a-z]?)\** \| (.{0,40})", line)
                if m and ("✅" in m.group(2) or "Done" in m.group(2)):
                    finished.add(m.group(1))
            for step in sorted(set(re.findall(r"\bS\d+[a-z]?\b", left[1])) & finished):
                out.append(("E", "H4", f"{task} — 원장이 「남음」으로 적은 {step} 를 문서는 끝났다고 표시했다"))
    return out


def main_checkout():
    """메인 checkout 의 루트 — worktree 에서 돌면 그 바깥, 메인에서 돌면 None.

    세션 로그 같은 gitignore 대상은 메인 checkout 에만 있어서, worktree(Lux · Pulse 좌석)에서
    그 링크를 재면 대상이 없다. 그때는 메인 checkout 에서 한 번 더 찾는다."""
    try:
        common = subprocess.run(
            ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
            capture_output=True, text=True, check=True,
        ).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return None
    root = os.path.dirname(os.path.normpath(common))
    return None if os.path.normcase(root) == os.path.normcase(os.getcwd()) else root


def check_links(documents):
    """H5 — 살아 있는 문서의 상대 링크는 있는 파일을 가리킨다(worktree 에서는 메인 checkout 까지 본다)."""
    out = []
    main = main_checkout()
    pattern = re.compile(r"\]\(([^)\s#]+)(#[^)\s]*)?\)")
    for path, text in documents.items():
        fenced = False
        for number, line in enumerate(text.split("\n"), 1):
            if line.lstrip().startswith("```"):
                fenced = not fenced
            if fenced:
                continue
            for m in pattern.finditer(line):
                target = m.group(1)
                if re.match(r"[a-z][a-z0-9+.-]*:", target) or target.startswith("/") or "<" in target or "{" in target:
                    continue
                resolved = posixpath.normpath(posixpath.join(posixpath.dirname(path), target))
                if not os.path.exists(resolved) and not (main and os.path.exists(os.path.join(main, resolved))):
                    out.append(("E", "H5", f"{path}:{number} 죽은 링크 → {target}"))
    return out


def check_design_notes():
    """H6 — 번호 없는 결정 노트는 design_notes/ 에 있고, 머리에 현재 결정의 정본을 적는다."""
    out = []
    for name in sorted(os.listdir(DESIGN)):
        if name.startswith(("design_decisions_", "task_command_")):
            out.append(("E", "H6", f"03_design_artifacts/{name} — 결정 노트는 design_notes/ 에 둔다"))
    for name in sorted(os.listdir(NOTES)):
        if not name.startswith(("design_decisions_", "task_command_")):
            continue
        head = "\n".join(read(posixpath.join(NOTES, name)).split("\n")[:6])
        if "현재 결정의 정본" not in head:
            out.append(("E", "H6", f"design_notes/{name} — 머리에 「현재 결정의 정본 = …」 줄이 없다"))
    return out


def check_adrs():
    """H7 — ADR 목록과 본문은 하나씩 짝이고, 목록 표는 여덟 칸이며, 상태의 첫 낱말이 같다."""
    out = []
    listed = {}
    for number, line in enumerate(read(posixpath.join(DESIGN, "adr_registry.md")).split("\n"), 1):
        m = re.match(r"^\| [*~ ]*(ADR-\d{3})", line)
        if not m:
            continue
        row = cells(line)
        if len(row) != 10:
            out.append(("E", "H7", f"adr_registry.md:{number} {m.group(1)} — 칸이 {len(row) - 2} 개다(여덟 칸 · 칸 안의 `|` 는 `\\|`)"))
        if not re.match(r"^\| [*~ ]*ADR-\d{3}[*~ ]* \|", line):
            out.append(("E", "H7", f"adr_registry.md:{number} {m.group(1)} — ID 칸에 번호 말고 다른 것이 있다"))
        listed[m.group(1)] = plain(row[3]) if len(row) > 3 else ""
    bodies = {}
    for name in sorted(os.listdir(ADRS)):
        m = re.match(r"(ADR-\d{3})\.md$", name)
        if m:
            bodies[m.group(1)] = name
        elif name != ".gitkeep":
            out.append(("E", "H7", f"adrs/{name} — `ADR-NNN.md` 가 아니다"))
    for adr in sorted(set(listed) - set(bodies)):
        out.append(("E", "H7", f"{adr} — 목록에는 있는데 본문 파일이 없다"))
    for adr in sorted(set(bodies) - set(listed)):
        out.append(("E", "H7", f"{adr} — 본문은 있는데 목록에 행이 없다"))
    grade = re.compile(r"(Accepted|Proposed|Superseded|Deprecated|Rejected)")
    for adr in sorted(set(bodies) & set(listed)):
        lines = read(posixpath.join(ADRS, bodies[adr])).split("\n")
        start = next((i for i, l in enumerate(lines) if re.match(r"^#+ *(상태|Status)", l)), None)
        if start is None:
            continue
        block = " ".join(lines[start + 1 : start + 12])
        in_body, in_list = grade.search(block), grade.search(listed[adr])
        if in_body and in_list and in_body.group(1) != in_list.group(1):
            out.append(("E", "H7", f"{adr} — 목록은 {in_list.group(1)} · 본문은 {in_body.group(1)}"))
    return out


def check_state(rows):
    """H8 — 상태 문서는 현재만 든다: 끝난 Task 의 행 · 지난 서사가 쌓인 칸 · 접을 이월 행."""
    out = []
    if not os.path.exists(STATE):
        return out
    lines = read(STATE).split("\n")
    section = ""
    for number, line in enumerate(lines, 1):
        if line.startswith("## ") or line.startswith("### "):
            section = line
        if "활성 Task 요약" in section and line.startswith("| **"):
            row = cells(line)
            tasks = re.findall(r"TASK-\d{3}", row[1])
            if tasks and all(plain(rows.get(t, ["", "", "", "", "", "", ""])[6]).startswith("Done") for t in tasks):
                out.append(("E", "H8", f"project_state.md:{number} {row[1]} — 원장에서 Done 인 행이 활성 표에 남았다"))
            for index in (4, 6):
                if len(row) > index and len(row[index]) > CELL_LIMIT:
                    out.append(("W", "H8", f"project_state.md:{number} {row[1]} — 칸이 {len(row[index])} 자다(지난 서사는 세션 로그 · 이관 문서로)"))
        if "다음 시작점" in section and len(line) > PARAGRAPH_LIMIT:
            out.append(("W", "H8", f"project_state.md:{number} — 문단이 {len(line)} 자다(지난 판은 이관 문서로)"))
    return out


def milestone_counts(rows):
    """마일스톤마다 원장의 Task 를 상태별로 센다 — 소속의 정본은 원장의 「관련 Milestone」 칸이다."""
    counts = {}
    for task, row in rows.items():
        if len(row) < 9:
            continue
        word = re.match(r"(In Progress|[A-Za-z]+)?", plain(row[6])).group(1) or "?"
        for ms in set(re.findall(r"MS-\d{3}", row[3])):
            counts.setdefault(ms, {}).setdefault(word, []).append(task)
    return counts


def milestone_rows():
    """마일스톤 목록 한 행 = (id -> (상태 칸, 문서 경로))."""
    out = {}
    for line in read(posixpath.join(IMPL, "milestone_registry.md")).split("\n"):
        m = re.match(r"^\| [*~ ]*(MS-\d{3})[*~ ]* \|", line)
        if m:
            row = cells(line)
            path = re.search(r"milestones/MS-\d{3}_[\w-]+\.md", row[8]) if len(row) > 8 else None
            out[m.group(1)] = (row[5] if len(row) > 5 else "", path.group(0) if path else "")
    return out


def check_milestones(rows):
    """H9 — 마일스톤의 상태는 그 Task 들과 맞고, 마일스톤 문서 머리의 상태 줄은 목록의 상태 칸과 같은 문장이다."""
    out = []
    counts = milestone_counts(rows)
    for ms, (status, path) in sorted(milestone_rows().items()):
        running = counts.get(ms, {}).get("In Progress", [])
        first = plain(status)
        if running and "In Progress" not in first:
            out.append(("E", "H9", f"{ms} — 진행 중 Task 가 있는데({' · '.join(sorted(running))}) 상태 칸에 In Progress 가 없다"))
        if first.startswith("Done") and running:
            out.append(("E", "H9", f"{ms} — Done 인데 진행 중 Task 가 있다({' · '.join(sorted(running))})"))
        doc = posixpath.join(IMPL, path)
        if not path or not os.path.exists(doc):
            out.append(("E", "H9", f"{ms} — 마일스톤 문서가 없다({path or '경로 칸 없음'})"))
            continue
        head = next((l for l in read(doc).split("\n")[:40] if l.startswith("| 상태")), None)
        if head is None:
            out.append(("E", "H9", f"{ms} — 문서 머리에 `| 상태 |` 줄이 없다"))
        elif head != "| 상태 | " + status + " |":
            out.append(("E", "H9", f"{ms} — 문서 머리의 상태 줄이 목록의 상태 칸과 다르다"))
    return out


def print_milestones():
    """`--milestones` — 마일스톤마다 원장에서 센 Task 수. 목록에 손으로 적지 않는 숫자다."""
    rows = registry_rows()
    counts = milestone_counts(rows)
    statuses = milestone_rows()
    for ms in sorted(set(counts) | set(statuses)):
        by = counts.get(ms, {})
        total = sum(len(v) for v in by.values())
        parts = " · ".join(f"{word} {len(tasks)}" for word, tasks in sorted(by.items()))
        print(f"{ms}  Task {total:3}  {parts}")
        for word in ("In Progress", "Parked"):
            if by.get(word):
                print(f"        {word}: {' · '.join(sorted(by[word]))}")


def check_stop_wording(documents):
    """H10 — 멈춤에 「무언정지가 아니다」라고 결론을 붙이지 않는다.

    그 말은 무언정지를 감싸는 표현이 된다. 멈춤마다 어떤 알람이 서고 · 누구에게 보이고 · 무엇이 끝내는지를 적는다.
    원칙의 정의(`domain_principles.md`)와 이 규칙을 적은 문서 · 근거 노트는 재지 않는다.
    """
    out = []
    pattern = re.compile(r"무언정지(가|는)? ?아니|무언정지 ?아님")
    for path, text in documents.items():
        if path.endswith(("domain_principles.md", "document_hygiene.md")) or "/design_notes/" in path:
            continue
        if posixpath.basename(path) == "TASK-245.md":
            continue
        for number, line in enumerate(text.split("\n"), 1):
            if pattern.search(line):
                out.append(("E", "H10", f"{path}:{number} 「무언정지가 아니다」 — 알람 · 보이는 곳 · 끝나는 길로 적는다"))
    return out


def check_slice_names(rows):
    """H11 — Task 의 조각은 S0, S1, S2 … 처럼 번호만 쓴다.

    글자(S1b · S5a)나 하이픈(T1b-1)을 붙이면 「앞 조각에 딸린 일」처럼 읽혀 순서와 몫이 흐려진다
    (Master #545 「S5a, S5b 등 만들지 말고 S5, S6 처럼」 · 「이미 지나간것도 고쳐놓고」). 모든 Task 문서의
    조각 표 첫 칸을 잰다. 옛 이름은 문서 머리의 대응 한 줄에만 남는다.

    남은 일 목록 · 계획서 · 원장 · 상태 문서가 `216-3` 꼴의 번호를 새로 만드는 것도 같은 어긋남이다
    (#634) — 항목은 `TASK-216 S6` 으로 적는다. 앞 세 자리가 원장의 Task 인 것만 세므로 날짜 · 규격
    번호는 걸리지 않고, 리뷰 지적 번호(`RV-103-01`)와 요청 번호는 앞말로 거른다.
    """
    out = []
    item = re.compile(r"(?<![0-9.])(?<!RV-)(?<!REQ-)([0-9]{3})-([0-9]{1,2})(?![0-9-])")
    for path in ITEM_DOCUMENTS:
        if not os.path.exists(path):
            continue
        for number, line in enumerate(read(path).split("\n"), 1):
            for m in item.finditer(line):
                if f"TASK-{m.group(1)}" in rows:
                    where = posixpath.relpath(path, COWORK)
                    out.append(("E", "H11", f"{where}:{number} {m.group(0)} — 항목은 `TASK-{m.group(1)} S…`(Task 문서의 단계)"))
    pattern = re.compile(r"^\|\s*\**\s*([STP]\d+[a-z](?:-\d+)?|[STP]\d+-\d+)\b")
    for path in sorted(glob.glob(".cowork/04_implementation/tasks/TASK-*.md")):
        name = posixpath.basename(path.replace("\\", "/"))
        for number, line in enumerate(read(path).split("\n"), 1):
            m = pattern.match(line)
            if m:
                out.append(("E", "H11", f"tasks/{name}:{number} {m.group(1)} — 조각은 번호만(다음 번호 · 옛 이름은 머리의 대응 한 줄)"))
    return out


def findings():
    documents = {path: read(path) for path in sorted(set(living_documents()))}
    rows = registry_rows()
    out = []
    out += check_stop_wording(documents)
    out += check_slice_names(rows)
    out += check_milestones(rows)
    out += check_task_file_names()
    out += check_suffixed_ids(documents)
    out += check_open_tasks(rows)
    out += check_links(documents)
    out += check_design_notes()
    out += check_adrs()
    out += check_state(rows)
    return out


def main():
    if "--milestones" in sys.argv:
        print_milestones()
        return 0
    found = findings()
    by_rule = {}
    for level, rule, text in found:
        by_rule.setdefault((rule, level), []).append(text)
    for (rule, level), texts in sorted(by_rule.items()):
        print(f"[{rule} · {'어긋남' if level == 'E' else '경고'} {len(texts)}]")
        for text in texts[:40]:
            print("  " + text)
        if len(texts) > 40:
            print(f"  … 그 밖 {len(texts) - 40}")
    errors = sum(1 for level, _, _ in found if level == "E")
    print(f"\n위생 점검 · 어긋남 {errors} · 경고 {len(found) - errors}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
