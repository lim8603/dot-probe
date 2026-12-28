"""SessionStart hook: reports when the auto-memory folder needs a cleanup pass.

Only the MEMORY.md index is loaded into every session, so a bloated index or a
pile of memory files quietly dilutes the rules that matter. Thresholds are
checked every session; a line is printed only when one is crossed. The last
cleanup is recorded as a global session number in `.hygiene.json` inside the
memory folder, and the current number comes from the newest session log header.
"""

import glob
import json
import os
import re
import sys

MAX_FILES = 25
MAX_INDEX_BYTES = 6 * 1024
MAX_INDEX_LINE_BYTES = 200
MAX_SESSIONS_SINCE_CLEANUP = 32

PROJECT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
HEADER = re.compile(r"^# .*\(#(\d+)\)")
INDEX_LINK = re.compile(r"\]\(([^)]+\.md)\)")


def memory_dir():
    slug = re.sub(r"[^A-Za-z0-9]", "-", PROJECT).lower()
    root = os.path.join(os.path.expanduser("~"), ".claude", "projects")
    for name in os.listdir(root):
        if name.lower() == slug:
            return os.path.join(root, name, "memory")
    return None


def current_session():
    logs = glob.glob(os.path.join(PROJECT, ".cowork", "members", "*", "workspace", "session_logs", "session_*.md"))
    best = 0
    for path in logs:
        with open(path, encoding="utf-8") as f:
            match = HEADER.match(f.readline())
        if match:
            best = max(best, int(match.group(1)))
    return best


def main():
    mem = memory_dir()
    if not mem or not os.path.isdir(mem):
        return
    index = os.path.join(mem, "MEMORY.md")
    files = sorted(f for f in os.listdir(mem) if f.endswith(".md") and f != "MEMORY.md")
    raw = open(index, encoding="utf-8").read() if os.path.exists(index) else ""
    issues = []
    if len(files) > MAX_FILES:
        issues.append(f"files {len(files)} > {MAX_FILES}")
    size = len(raw.encode("utf-8"))
    if size > MAX_INDEX_BYTES:
        issues.append(f"index {size} B > {MAX_INDEX_BYTES} B")
    long_lines = [l for l in raw.splitlines() if len(l.encode("utf-8")) > MAX_INDEX_LINE_BYTES]
    if long_lines:
        issues.append(f"{len(long_lines)} index lines > {MAX_INDEX_LINE_BYTES} B")
    linked = set(INDEX_LINK.findall(raw))
    orphans = [f for f in files if f not in linked]
    missing = [f for f in linked if f not in files]
    if orphans:
        issues.append("not in index: " + ", ".join(orphans))
    if missing:
        issues.append("index points to missing: " + ", ".join(missing))
    state_path = os.path.join(mem, ".hygiene.json")
    last = json.load(open(state_path, encoding="utf-8")).get("last_cleanup_session", 0) if os.path.exists(state_path) else 0
    now = current_session()
    if now and now - last >= MAX_SESSIONS_SINCE_CLEANUP:
        issues.append(f"{now - last} sessions since the last cleanup (#{last})")
    if issues:
        # Long index lines are trimmed without asking; any other threshold waits for the owner's call.
        # Every cleanup drops the least needed memory first.
        lead = (
            "묻지 않고 정리한 뒤 알린다"
            if issues == [f"{len(long_lines)} index lines > {MAX_INDEX_LINE_BYTES} B"]
            else "브리핑에 한 줄로 알리고 Master 가 정하면 정리한다(긴 줄은 묻지 않고)"
        )
        line = (
            f"[memory hygiene] 메모리 정리 점검 기준을 넘었다 - {lead} · 가장 불필요한 메모리부터: "
            + " · ".join(issues)
            + f" (정리 뒤 {state_path} 의 last_cleanup_session 을 그 세션 번호로)\n"
        )
        sys.stdout.buffer.write(line.encode("utf-8"))


if __name__ == "__main__":
    try:
        main()
    except Exception:  # A broken check must never disturb session start.
        pass
