"""PreToolUse(Edit|Write) hook: asks for the code-comments skill before the first code edit.

The comment rules live in `.claude/skills/code-comments/SKILL.md` and must be
loaded before code is written. If this session has neither invoked the skill
nor read that file, the first code edit is refused once with a pointer; the
retry passes, so a session can never be wedged by this gate.
"""

import json
import os
import sys
import tempfile

CODE_EXT = {".rs", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".proto", ".py", ".ps1"}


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
                arg = json.dumps(b.get("input") or {})
                if b.get("name") in ("Skill", "Read") and "code-comments" in arg:
                    return True
    return False


def main():
    data = json.loads(sys.stdin.buffer.read().decode("utf-8") or "{}")
    path = (data.get("tool_input") or {}).get("file_path") or ""
    project = os.path.normcase(os.path.abspath(data.get("cwd") or "."))
    target = os.path.normcase(os.path.abspath(path))
    if os.path.splitext(target)[1] not in CODE_EXT or not target.startswith(project + os.sep):
        return
    if skill_loaded(data.get("transcript_path")):
        return
    marker = os.path.join(tempfile.gettempdir(), f"claude-comment-gate-{data.get('session_id', 'none')}")
    if os.path.exists(marker):
        return
    open(marker, "w").close()
    reason = (
        "코드 파일을 고치기 전에 code-comments 스킬을 먼저 불러온다(Skill: code-comments). "
        "불러온 뒤 같은 편집을 다시 시도한다. 서브에이전트라면 .claude/skills/code-comments/SKILL.md 를 읽는다."
    )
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


if __name__ == "__main__":
    try:
        main()
    except Exception:  # A broken gate must never block edits.
        pass
