"""남은 일 목록에서 끝난 항목을 지우고 두 문서의 수를 다시 센다.

쓰는 법(저장소 루트에서):

    python .cowork/tools/done_item.py TASK-216:S6 [TASK-237:S2 …]
    python .cowork/tools/done_item.py --count      (지우지 않고 수만 다시 센다: 항목을 더했을 때)

- 인수는 `TASK-NNN:Sn` 이다. 두 단계에 걸친 항목은 목록에 적힌 그대로 `TASK-217:S1-S2` 로 준다.
- `remaining_work.md` 에서 그 줄을 지우고, 다른 줄의 「앞 조건」 칸에서 그 항목을 뺀다(다 빠지면 「—」).
- `remaining_work.md` 와 `execution_plan.md` 의 TASK 수 · 항목 수 · 묶음별 수를 다시 센다.
- 항목이 하나도 남지 않은 TASK 의 절은 지우지 않고 알려만 준다. 원장(`task_registry.md`)과 Task 문서는 손으로 고친다.

인수가 목록에 없으면 아무것도 쓰지 않고 멈춘다.
"""

import io
import re
import sys
from collections import Counter

FOLDER = ".cowork/04_implementation/"
REMAINING, PLAN = FOLDER + "remaining_work.md", FOLDER + "execution_plan.md"
ARGUMENT = re.compile(r"(TASK-\d{3}):(S\d+)(?:-(S\d+))?")
LABEL = r"TASK-\d{3} S\d+(?: – S\d+)?"
ROW = rf"^\| {LABEL} \| (\d+) \|"
PREREQUISITE_CELL = 5


def read(path):
    with io.open(path, encoding="utf-8", newline="") as f:
        return f.read()


def label_of(argument):
    m = ARGUMENT.fullmatch(argument)
    if not m:
        raise SystemExit(f"인수는 TASK-216:S6 꼴이다: {argument}")
    task, first, last = m.groups()
    return f"{task} {first} – {last}" if last else f"{task} {first}"


def remove(text, label):
    text, found = re.subn(rf"^\| {re.escape(label)} \|.*\n", "", text, flags=re.M)
    if found != 1:
        raise SystemExit(f"남은 일 목록에 {label} 줄이 {found} 개다")
    out = []
    for line in text.split("\n"):
        cells = line.split(" | ")
        if re.match(rf"\| {LABEL} \|", line) and len(cells) >= 9 and not cells[PREREQUISITE_CELL].startswith("—"):
            kept = [
                token
                for token in cells[PREREQUISITE_CELL].split(" · ")
                if not re.fullmatch(rf"{re.escape(label)}(?:\([^)]*\))?", token.strip())
            ]
            cells[PREREQUISITE_CELL] = " · ".join(kept) or "—"
            line = " | ".join(cells)
        out.append(line)
    return "\n".join(out)


def substitute(text, pattern, replacement):
    out, found = re.subn(pattern, replacement, text, flags=re.M)
    if found != 1:
        raise SystemExit(f"고칠 자리를 하나로 찾지 못했다({found}): {pattern}")
    return out


def section_header(section):
    tasks = len(re.findall(r"^### TASK-", section, re.M))
    items = len(re.findall(ROW, section, re.M))
    return re.sub(r"^TASK \d+ · 남은 일 \d+", f"TASK {tasks} · 남은 일 {items}", section, count=1, flags=re.M)


def main(arguments):
    if not arguments:
        raise SystemExit(__doc__)
    remaining, plan = read(REMAINING), read(PLAN)
    for argument in arguments if arguments != ["--count"] else []:
        remaining = remove(remaining, label_of(argument))

    per_bundle = Counter(int(b) for b in re.findall(ROW, remaining, re.M))
    tasks = len(re.findall(r"^### TASK-", remaining, re.M))
    items = sum(per_bundle.values())
    remaining = "".join(section_header(s) for s in re.split(r"(?=^## )", remaining, flags=re.M))
    remaining = substitute(remaining, r"미완료 TASK \d+ 건의 남은 일 \d+ 개", f"미완료 TASK {tasks} 건의 남은 일 {items} 개")
    plan = substitute(plan, r"미완료 TASK \d+ 건 · 남은 일 \d+ 개", f"미완료 TASK {tasks} 건 · 남은 일 {items} 개")
    plan = substitute(plan, r"^\| \*\*합\*\* \| \*\*\d+\*\*", f"| **합** | **{items}**")
    for bundle in range(11):
        remaining = substitute(remaining, rf"^(\| {bundle} \| [^|]+ \| )\d+( \|)$", rf"\g<1>{per_bundle[bundle]}\g<2>")
        plan = substitute(
            plan,
            rf"^(\| {bundle} [^|]+\| )\d+( \| \**\d+\** \| \**\d+\** \| )",
            rf"\g<1>{per_bundle[bundle]}\g<2>",
        )

    for path, text in ((REMAINING, remaining), (PLAN, plan)):
        with io.open(path, "w", encoding="utf-8", newline="") as f:
            f.write(text)
    print("TASK", tasks, "항목", items, dict(sorted(per_bundle.items())))
    empty = [
        section.split("\n")[0]
        for section in re.split(r"(?=^### )", remaining, flags=re.M)
        if section.startswith("### TASK") and not re.search(ROW, section, re.M)
    ]
    print("항목이 없는 TASK 절:", empty)


if __name__ == "__main__":
    main(sys.argv[1:])
