"""PreToolUse(Bash) hook: guards history edits and shows context before commit and push.

Several sessions (other tools, other models, a desktop session) share this work
tree, so a commit is always a new commit: `--amend` and `rebase` are refused.
Before `git commit` the recent log and status are attached so commits another
session added in the meantime are visible. Before `git push` the head commit is
checked against the CI marker policy in CLAUDE.md (the marker is read from the
whole head message, body included, and only the head commit counts).
"""

import json
import re
import subprocess
import sys

# Matched only in command position, and flags are read only up to a quote or
# heredoc, so a commit message that mentions these words is not mistaken for one.
CMD = r"(?:^|[;&|(]\s*|\n\s*)git\s+(?:-C\s+\S+\s+)?"
AMEND = re.compile(CMD + r"commit\b[^;&|\n<'\"]*--amend\b")
REBASE = re.compile(CMD + r"rebase\b")
COMMIT = re.compile(CMD + r"commit\b")
PUSH = re.compile(CMD + r"push\b")
HEREDOC = re.compile(r"<<-?\s*(['\"]?)(\w+)\1[^\n]*\n.*?\n\s*\2\b", re.S)
MARKER = re.compile(r"\[(?:skip ci|ci skip|no ci|skip actions|actions skip)\]", re.I)
# Paths whose changes never need CI; anything else counts as code.
DOC_PATH = re.compile(r"(\.md$|^\.cowork/|^design/|^docs/)")


def git(cwd, *args):
    out = subprocess.run(
        ["git", *args], cwd=cwd, capture_output=True, text=True, encoding="utf-8", errors="replace"
    )
    return out.stdout.strip() if out.returncode == 0 else f"(git {' '.join(args)} failed: {out.stderr.strip()})"


def emit(decision=None, reason=None, context=None):
    out = {"hookEventName": "PreToolUse"}
    if decision:
        out["permissionDecision"] = decision
        out["permissionDecisionReason"] = reason
    if context:
        out["additionalContext"] = context
    sys.stdout.write(json.dumps({"hookSpecificOutput": out}))


def push_context(cwd):
    subject = git(cwd, "log", "-1", "--format=%s")
    body = git(cwd, "log", "-1", "--format=%b")
    unpushed = git(cwd, "log", "--oneline", "origin/develop..HEAD")
    files = git(cwd, "diff", "--name-only", "origin/develop..HEAD").splitlines()
    code = [f for f in files if f and not DOC_PATH.search(f)]
    marker_subject = bool(MARKER.search(subject))
    marker_body = bool(MARKER.search(body))
    lines = [
        "[push check] head: " + subject,
        "unpushed:\n" + (unpushed or "(none)"),
        f"code files in range: {len(code)} / {len(files)}",
    ]
    if marker_body and not marker_subject:
        lines.append("WARNING: the CI skip marker appears in the head commit BODY - it still disables every workflow.")
    if (marker_subject or marker_body) and code:
        lines.append("NOTE: CI is skipped while code changed - fine between scheduled runs, not for cross-OS risk, Cargo.lock, toolchain or .github changes.")
    if not (marker_subject or marker_body) and not code:
        lines.append("NOTE: docs-only push without the skip marker will burn CI minutes.")
    return "\n".join(lines)


def main():
    data = json.loads(sys.stdin.buffer.read().decode("utf-8") or "{}")
    # Heredoc bodies are data (commit messages, file contents), not commands.
    cmd = HEREDOC.sub("<<HEREDOC", (data.get("tool_input") or {}).get("command") or "")
    cwd = data.get("cwd") or "."
    if AMEND.search(cmd) or REBASE.search(cmd):
        emit(
            "deny",
            "이 작업 트리는 다른 세션과 함께 쓴다 - amend · rebase 대신 언제나 새 커밋으로 쌓는다. "
            "정말 이력을 고쳐야 하면 Master 에게 묻는다.",
        )
        return
    if COMMIT.search(cmd):
        context = (
            "[commit check] recent log (did another session commit meanwhile?):\n"
            + git(cwd, "log", "-3", "--format=%h %an %ar %s")
            + "\nstatus:\n"
            + (git(cwd, "status", "--short") or "(clean)")
            + "\nstage only your own files (no `git add -A`)."
        )
        emit(context=context)
        return
    if PUSH.search(cmd):
        emit(context=push_context(cwd))


if __name__ == "__main__":
    try:
        main()
    except Exception:  # A broken guard must never block unrelated commands.
        pass
