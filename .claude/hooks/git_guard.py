"""PreToolUse(Bash) hook: guards history edits and shows context before commit and push.

Several sessions (other tools, other models, a desktop session) share this work
tree, so a commit is always a new commit: `--amend` and `rebase` are refused.
Before `git commit` the recent log and status are attached so commits another
session added in the meantime are visible. Before `git push` the head commit is
checked against the CI marker policy in CLAUDE.md (the marker is read from the
whole head message, body included, and only the head commit counts).
A check (fmt, clippy, tests, type check, lint, gates.py) chained to a commit so
that the commit runs even when the check fails is refused: `;`, a newline or
`||` between them, or the check's exit status hidden behind a pipe.
A commit is refused while a review request already written is changed in the
tree: a request is written once (`.cowork/members/sage/requests/README.md`),
because the review clone may have taken it already; a change goes in a new one.
A commit that carries a wasm kernel crate's sources without the client's module
rebuilt (its source hash) is refused: the next gate's vitest would fail.
A prettier run is refused: the project has no prettier configuration, so the
tool falls back to its defaults and rewrites whole files the project formats
otherwise (eslint and the existing layout are the formatting rules).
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
QUOTED = re.compile(r"'[^']*'|\"(?:\\.|[^\"\\])*\"")
# `2>&1` and `&>` are redirections, not the background separator.
REDIRECT = re.compile(r"\d*>&\d*|&>>?")
SEPARATOR = re.compile(r"(\|\||&&|;|\n|\||&)")
CHECK = re.compile(
    r"\bcargo\s+(?:\+\S+\s+)?(?:fmt|clippy|test|nextest|check|doc)\b"
    r"|\bgates\.py\b|\bpytest\b"
    r"|\b(?:npx|pnpm|yarn)\s+(?:tsc|eslint|vitest|playwright)\b"
    r"|\bnpm\s+(?:test|run\s+(?:test|lint|typecheck|e2e)\w*)\b"
)
# A package runner starting prettier, in command position; runner flags may come first. The package
# name is matched whole, with an optional version (`prettier@3`): a word boundary alone would also
# take another package whose name starts with it (`prettier-eslint`).
PRETTIER = re.compile(
    r"(?:^|[;&|(]\s*|\n\s*)(?:npx|npm\s+exec|pnpm\s+(?:dlx|exec)|yarn(?:\s+dlx)?)\s+(?:-\S+\s+)*"
    r"prettier(?:@[^\s;&|()]*)?(?=\s|$|[;&|)])"
)
GIT_COMMIT = re.compile(r"^\s*(?:\(\s*)?git\s+(?:-C\s+\S+\s+)?commit\b")
REQUESTS = ".cowork/members/sage/requests/"
# The crates the client's wasm module is built from, and the hash it records of
# their sources (`client/scripts/wasmSource.ts`, `WASM_CRATES`).
WASM_CRATES = ("core/probe-world/", "core/probe-math/", "core/probe-motion/")
WASM_HASH = "client/src/wasm/probe-world/SOURCE_HASH"


def stale_wasm(committed, cmd):
    """Return the wasm kernel sources a commit carries without the module rebuilt.

    `committed` is what is staged already; a path the command itself adds counts
    too, as `git add … && git commit` stages it only once the hook has run. The
    client checks the module against its kernel's sources, so a kernel change
    committed alone fails vitest at the next gate.
    """
    def kernel(path):
        return path.startswith(WASM_CRATES) and (path.endswith("/Cargo.toml") or "/src/" in path)

    named = set(re.findall(r"(?:core/probe-(?:world|math|motion)/\S+|" + re.escape(WASM_HASH) + r")", cmd))
    paths = set(committed) | {p.strip("'\"") for p in named}
    if WASM_HASH in paths:
        return []
    return sorted(p for p in paths if kernel(p))


def edited_requests(porcelain):
    """Return the review requests already written that `git status --porcelain` shows changed.

    A new request (untracked or added) is how a request changes, so only a
    modified, deleted or renamed tracked one counts.
    """
    edited = []
    for line in porcelain.splitlines():
        if len(line) < 4:
            continue
        code, path = line[:2], line[3:].split(" -> ")[0].strip('"')
        name = path.rsplit("/", 1)[-1]
        if not path.startswith(REQUESTS) or not name.startswith("REQ-"):
            continue
        if code[0] in "MDR" or code[1] in "MD":
            edited.append(path)
    return edited


def unguarded_check_before_commit(cmd):
    """Return the check that a failing exit would not stop from committing, if any."""
    parts = SEPARATOR.split(REDIRECT.sub(" ", QUOTED.sub("''", cmd)))
    segments, seps = parts[0::2], parts[1::2]
    for i, segment in enumerate(segments):
        if not CHECK.search(segment):
            continue
        for j in range(i + 1, len(segments)):
            between = seps[i:j]
            if not GIT_COMMIT.search(segments[j]):
                continue
            if any(s in (";", "\n", "||", "&") for s in between):
                return segment.strip()
            # A pipe hides the check's exit status. `pipefail` is not trusted: the
            # word may switch it off, sit in an echo or in the commit message.
            if between[0] == "|":
                return segment.strip()
    return None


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


def runs_prettier(cmd):
    """Return whether the command starts prettier; quoted text (messages, echoes) does not count."""
    return bool(PRETTIER.search(QUOTED.sub("''", cmd)))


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
    if runs_prettier(cmd):
        emit(
            "deny",
            "prettier 는 쓰지 않는다 - 이 저장소에는 prettier 설정이 없어 기본 설정으로 파일 전체를 다시 쓴다. "
            "고칠 줄만 Edit 이나 바이트 치환 스크립트로 고치고, 모양은 eslint 와 주변 코드에 맞춘다.",
        )
        return
    if AMEND.search(cmd) or REBASE.search(cmd):
        emit(
            "deny",
            "이 작업 트리는 다른 세션과 함께 쓴다 - amend · rebase 대신 언제나 새 커밋으로 쌓는다. "
            "정말 이력을 고쳐야 하면 Master 에게 묻는다.",
        )
        return
    check = unguarded_check_before_commit(cmd)
    if check:
        emit(
            "deny",
            f"검사(`{check}`)가 빨강이어도 커밋이 들어가는 연결이다(`;` · 줄바꿈 · `||` · 파이프). "
            "`&&` 로 잇되 파이프는 빼고(출력은 파일로 받는다), 아니면 결과를 본 뒤 따로 커밋한다.",
        )
        return
    if COMMIT.search(cmd):
        # Not `git()`: it strips the output, and with it the status code of the first line.
        status = subprocess.run(
            ["git", "status", "--porcelain", "--", REQUESTS],
            cwd=cwd,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        ).stdout
        edited = edited_requests(status)
        if edited:
            emit(
                "deny",
                "이미 쓴 리뷰 요청을 고친 채 커밋하려 한다: "
                + ", ".join(edited)
                + " - 요청 파일은 한 번 쓰면 고치지 않는다(리뷰 클론이 이미 가져갔을 수 있다). "
                "`git checkout -- <파일>` 로 되돌리고 바뀐 범위 · 렌즈는 새 REQ 로 쓴다. 꼭 고쳐야 하면 Master 에게 묻는다.",
            )
            return
        staged = git(cwd, "diff", "--cached", "--name-only").splitlines()
        stale = stale_wasm(staged, cmd)
        if stale:
            emit(
                "deny",
                "wasm 커널 크레이트 소스를 wasm 재생성 없이 커밋하려 한다: "
                + ", ".join(stale)
                + " - `cd client && npm run gen:wasm` 으로 다시 만들고 "
                + WASM_HASH
                + " · probe_world_bg.wasm 을 같은 커밋에 넣는다(안 하면 다음 게이트의 vitest 가 빨강).",
            )
            return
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
