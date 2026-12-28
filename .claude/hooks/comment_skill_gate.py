"""PreToolUse(Edit|Write) hook: asks for the shared code-comments skill before the first code edit.

The comment rules live in the shared `code-comments` skill, with Probe additions
in `.claude/skills/probe-code-comments/SKILL.md`, and must be loaded before code is written.
If this session has neither invoked the shared skill nor read its SKILL.md,
the first code edit is refused once with a pointer; the retry passes, so a
session can never be wedged by this gate.

It also refuses once an edit that puts new code in front of an anchor sitting
under attributes or a doc comment (`#[cfg]`, `#[allow]`, `///`, `/** */`,
`@decorator`): those lines would then belong to the new code, not the anchor
(skill section 5). The retry passes, for an edit that means it.
"""

import hashlib
import json
import os
import sys
import tempfile

CODE_EXT = {".rs", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".proto", ".py", ".ps1"}

# Where lines above an item attach to it.
ATTACHING_EXT = {".rs", ".ts", ".tsx", ".js", ".jsx", ".mjs"}


def attaches(line, rust):
    """Whether `line` is an attribute or part of a doc comment, which binds to the
    item below it: `#[...]` and `///` in Rust, `/** ... */` and `@decorator` in
    TypeScript and JavaScript."""
    s = line.strip()
    if rust:
        return s.startswith(("#[", "///"))
    return s.startswith(("/**", "@")) or s.startswith("*") or s.endswith("*/")


def stolen_lines(path, old, new):
    """The attribute and doc comment lines right above `old`, when the edit puts
    code (not just more attributes) in front of it: they would go to that code."""
    if not old or not new.endswith(old) or new == old:
        return []
    rust = path.endswith(".rs")
    prefix = new[: len(new) - len(old)]
    if all(not line.strip() or attaches(line, rust) for line in prefix.splitlines()):
        return []
    try:
        with open(path, encoding="utf-8") as f:
            text = f.read().replace("\r\n", "\n")
    except OSError:
        return []
    at = text.find(old.replace("\r\n", "\n"))
    if at <= 0 or text[at - 1] != "\n":
        return []
    stolen = []
    for line in reversed(text[:at].splitlines()):
        if not attaches(line, rust):
            break
        stolen.insert(0, line.strip())
    return stolen


def deny(reason):
    sys.stdout.write(
        json.dumps(
            {
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": reason,
                }
            }
        )
    )


def check_anchor(data, target):
    """Refuses once an insertion that would take the anchor's attributes or doc comment."""
    if os.path.splitext(target)[1] not in ATTACHING_EXT:
        return False
    tool = data.get("tool_input") or {}
    edits = tool.get("edits") or [tool]
    for edit in edits:
        old, new = edit.get("old_string") or "", edit.get("new_string") or ""
        stolen = stolen_lines(target, old, new)
        if not stolen:
            continue
        key = hashlib.sha256(f"{target}\0{old}\0{new}".encode()).hexdigest()[:16]
        marker = os.path.join(tempfile.gettempdir(), f"claude-anchor-gate-{key}")
        if os.path.exists(marker):
            continue
        open(marker, "w").close()
        deny(
            "새 코드를 앵커 앞에 끼워 넣는데, 앵커 바로 위의 "
            + " · ".join(stolen[:3])
            + (" …" if len(stolen) > 3 else "")
            + " 가 새 코드에 붙는다(code-comments §5). 새 코드를 그 줄들 위에 두거나 앵커를 그 줄부터 잡는다. "
            "의도한 편집이면 같은 편집을 다시 시도하면 통과한다."
        )
        return True
    return False


def skill_loaded(transcript):
    if not transcript or not os.path.exists(transcript):
        return False
    with open(transcript, encoding="utf-8") as f:
        for line in f:
            if '"tool_use"' not in line or "code-comments" not in line:
                continue
            blocks = (json.loads(line).get("message") or {}).get("content") or []
            for b in blocks if isinstance(blocks, list) else []:
                if b.get("type") != "tool_use":
                    continue
                inp = b.get("input") or {}
                if b.get("name") == "Skill" and inp.get("skill") == "code-comments":
                    return True
                read = str(inp.get("file_path") or "").replace("\\", "/")
                if b.get("name") == "Read" and read.endswith("/code-comments/SKILL.md"):
                    return True
    return False


def main():
    data = json.loads(sys.stdin.buffer.read().decode("utf-8") or "{}")
    path = (data.get("tool_input") or {}).get("file_path") or ""
    project = os.path.normcase(os.path.abspath(data.get("cwd") or "."))
    target = os.path.normcase(os.path.abspath(path))
    if os.path.splitext(target)[1] not in CODE_EXT or not target.startswith(project + os.sep):
        return
    if not skill_loaded(data.get("transcript_path")):
        marker = os.path.join(
            tempfile.gettempdir(), f"claude-comment-gate-{data.get('session_id', 'none')}"
        )
        if not os.path.exists(marker):
            open(marker, "w").close()
            deny(
                "코드 파일을 고치기 전에 전역 code-comments 스킬을 먼저 불러오고(Skill: code-comments) "
                "Probe 덧붙임 .claude/skills/probe-code-comments/SKILL.md 도 읽는다. 그 뒤 같은 편집을 다시 시도한다. "
                "서브에이전트라면 ~/.agents/skills/code-comments/SKILL.md 와 그 덧붙임 파일을 읽는다."
            )
            return
    check_anchor(data, target)


if __name__ == "__main__":
    try:
        main()
    except Exception:  # A broken gate must never block edits.
        pass
