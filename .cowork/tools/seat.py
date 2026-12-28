"""Find a seat's agent session in Orca and mail it, so every seat uses the same commands.

The four seats are sibling checkouts of one parent folder, told apart by folder name:
  forge  dot-probe          the main session
  pulse  dot-probe-pulse    robot seat
  lux    dot-probe-lux      frontend seat
  sage   dot-probe-sage     review clone (another vendor's model)

  python .cowork/tools/seat.py list
  python .cowork/tools/seat.py who <seat>
  python .cowork/tools/seat.py send <seat> --subject S --body-file F [--type T] [--name N]
  python .cowork/tools/seat.py wake <seat> --subject S --body-file F [--type T] [--name N] [--agent A] [--model M] [--effort E]
  python .cowork/tools/seat.py name <seat|self> N [--session ID]
  python .cowork/tools/seat.py hosts

A seat's chat is named after the work it is on, `<Seat> #<session> · MS-NNN · TASK-NNN S<n>`
(work outside a task by its own name, as `Pulse #513 · 대기`): `--name` renames the seat's
chat as the mail goes out, and `name` renames one on its own, `self` the caller's.
A chat that will not be used again puts 마감 right after its number, as
`Forge #519 · 마감 · MS-006 · TASK-220`.

A chat whose name carries 마감 is closed: `send` and `wake` never pick it. `wake` mails the
newest open session and launches a new one only when every session of the seat is closed;
`send` refuses when only closed sessions remain, so the mail is not lost in a closed chat.

`send` wakes the receiving session: Orca starts a new turn in a chat that had finished.
`wake` sends when the seat has a session and otherwise launches one with the body as its
prompt. The sage seat launches Codex by default: the reviewer must come from another vendor
than the seats it reviews. `--agent` overrides the default. A launched session thinks at
high effort unless `--effort` says otherwise: left out, Orca starts it at the agent's own
default, which is lower.

Seats always live on this machine. The other PCs are paired Orca servers that a seat borrows
for its own work, so seat lookup never looks at them; `hosts` shows what each server is
running, so a seat can see whether a PC is already busy before it starts something there.

Nothing here retries. A failed send or launch prints what Orca said and exits non-zero;
sending again could deliver the mail twice or start a second agent.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

SEATS = {
    "forge": "dot-probe",
    "pulse": "dot-probe-pulse",
    "lux": "dot-probe-lux",
    "sage": "dot-probe-sage",
}
LAUNCH_AGENT = {"forge": "claude", "pulse": "claude", "lux": "claude", "sage": "codex"}
CLOSED_MARK = "마감"


def is_closed(title):
    """Whether a chat name marks the chat closed: 마감 as the field right after the seat and
    session number (`Forge #519 · 마감 · …`, `Sage · 마감 · …`). 마감 elsewhere in the name
    describes the work, as in `Forge #521 · 300b 판정 마감`, and leaves the chat open."""
    fields = [f.strip() for f in title.split("·")]
    if len(fields) > 1 and fields[1] == CLOSED_MARK:
        return True
    # `Lux #523 마감 · …`: the mark written onto the number without its own field.
    return fields[0].split()[-1:] == [CLOSED_MARK]
MAIL_TYPES = ["status", "question", "dispatch", "merge_ready", "handoff"]


def orca_exe():
    exe = os.environ.get("ORCA_CLI_COMMAND") or shutil.which("orca")
    if not exe:
        sys.exit("seat: Orca CLI not found (ORCA_CLI_COMMAND unset and no `orca` on PATH)")
    return exe


def orca(*args):
    """Runs one Orca command with --json and returns its `result`, or exits with Orca's error."""
    proc = subprocess.run(
        [orca_exe(), *args, "--json"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    try:
        reply = json.loads(proc.stdout)
    except json.JSONDecodeError:
        sys.exit(f"seat: orca {args[0]} {args[1]} failed:\n{proc.stdout}{proc.stderr}")
    if not reply.get("ok", False):
        sys.exit(f"seat: orca {args[0]} {args[1]} refused:\n{json.dumps(reply, ensure_ascii=False, indent=1)}")
    return reply["result"]


def orca_soft(*args):
    """Like `orca`, but returns (result, None) or (None, reason) instead of exiting.

    A paired server that is asleep or unreachable is a normal answer for `hosts`.
    """
    proc = subprocess.run(
        [orca_exe(), *args, "--json"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=90,
    )
    try:
        reply = json.loads(proc.stdout)
    except json.JSONDecodeError:
        return None, (proc.stdout + proc.stderr).strip()[:300] or f"exit {proc.returncode}"
    if not reply.get("ok", False):
        err = reply.get("error") or reply
        return None, json.dumps(err, ensure_ascii=False)[:300]
    return reply["result"], None


def norm(path):
    return (path or "").replace("\\", "/").rstrip("/").lower()


def seat_root(seat):
    """Absolute path of a seat's checkout: a sibling of the checkout this script runs from."""
    here = os.path.dirname(os.path.abspath(__file__))
    top = subprocess.run(
        ["git", "-C", here, "rev-parse", "--show-toplevel"], capture_output=True, text=True
    ).stdout.strip()
    return os.path.join(os.path.dirname(top), SEATS[seat]).replace("\\", "/")


def sessions(seat):
    """Agent sessions in a seat's workspace, newest first, never including the caller's own.

    `worktree ps` gives the mail address (a chat id or a terminal handle); `agent list`
    gives the last update time and the chat name, joined on the Orca session id.
    """
    root = norm(seat_root(seat))
    me = os.environ.get("ORCA_AGENT_SESSION_ID", "")
    listed = {a["orcaSessionId"]: a for a in orca("agent", "list")["agents"]}
    rows = []
    for ws in orca("worktree", "ps")["worktrees"]:
        if norm(ws.get("path")) != root:
            continue
        for a in ws.get("agents", []):
            sid = a.get("orcaSessionId") or ""
            if not a.get("address") or sid == me:
                continue
            title = listed.get(sid, {}).get("title") or ""
            rows.append(
                {
                    "address": a["address"],
                    "agent": a.get("agentType"),
                    "state": a.get("state"),
                    "workspace": ws.get("displayName"),
                    "title": title,
                    "closed": is_closed(title),
                    "updatedAt": listed.get(sid, {}).get("updatedAt", 0),
                }
            )
    rows.sort(key=lambda r: r["updatedAt"], reverse=True)
    return rows


def pick(seat):
    """The seat's newest open session, or None when it has none or every one is closed."""
    rows = [r for r in sessions(seat) if not r["closed"]]
    if len(rows) > 1:
        others = ", ".join(f"{r['address']} ({r['agent']}, {r['state']}, {r['title']!r})" for r in rows[1:])
        print(f"seat: {seat} has {len(rows)} open sessions; using the newest. Others: {others}", file=sys.stderr)
    return rows[0] if rows else None


def body_with_develop(path):
    """The mail body, with `develop = <hash>` added when Forge sends it, so the seat
    branches from the commit the instruction was written against."""
    with open(path, encoding="utf-8") as f:
        body = f.read()
    if caller_seat() != "forge":
        return body
    here = os.path.dirname(os.path.abspath(__file__))
    head = subprocess.run(
        ["git", "-C", here, "rev-parse", "--short=8", "develop"], capture_output=True, text=True
    ).stdout.strip()
    return f"{body.rstrip()}\n\ndevelop = {head}\n" if head else body


def send(seat, row, args):
    with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".txt", delete=False) as f:
        f.write(body_with_develop(args.body_file))
        body_file = f.name
    try:
        out = orca(
            "orchestration", "send",
            "--to", row["address"],
            "--type", args.type,
            "--subject", args.subject,
            "--body-file", body_file,
        )
    finally:
        os.unlink(body_file)
    msg = out.get("messageId") or out.get("id") or json.dumps(out, ensure_ascii=False)
    print(f"sent to {seat} {row['address']} ({row['agent']}, was {row['state']}): {msg}")
    if args.name:
        rename(seat, row["address"].removeprefix("orca_session_id:"), args.name)


def rename(seat, session, name):
    """Names `seat`'s chat `session` after the work it is on; the caller's own chat when
    `session` is None. A refused rename is reported, not fatal: the mail or launch it
    follows has already gone out."""
    args = ["chat", "rename", "--name", name]
    if session:
        args += ["--session", session]
    out, why = orca_soft(*args)
    if why:
        print(f"seat: {seat} not renamed to {name!r}: {why}", file=sys.stderr)
    elif not out.get("applied", True):
        print(f"seat: {seat} rename to {name!r} not applied: {json.dumps(out, ensure_ascii=False)}", file=sys.stderr)
    else:
        print(f"named {seat}: {name}")


def cmd_list(_args):
    for seat in SEATS:
        rows = sessions(seat)
        print(f"{seat:6} {seat_root(seat)}")
        if not rows:
            print("       (no session)")
        for r in rows:
            mark = "closed" if r["closed"] else "open  "
            print(f"       {r['address']}  {r['agent']}  {r['state']}  {mark}  {r['title']}")


def cmd_hosts(_args):
    """Each paired server's workspaces with the agents and terminals running in them."""
    envs = orca("environment", "list")["environments"]
    if not envs:
        print("no paired Orca server (pair one: `orca pair` there, `orca environment add` here)")
        return
    for env in envs:
        name = env["name"]
        endpoint = ", ".join(e.get("endpoint", "") for e in env.get("endpoints", []))
        print(f"{name}  {endpoint}")
        ps, why = orca_soft("worktree", "ps", "--environment", name)
        if why:
            print(f"       unreachable: {why}")
            continue
        terms, _ = orca_soft("terminal", "list", "--environment", name)
        by_path = {}
        for t in (terms or {}).get("terminals", []):
            by_path.setdefault(norm(t.get("worktreePath") or t.get("cwd")), []).append(t)
        for ws in ps["worktrees"]:
            agents = ws.get("agents", [])
            running = by_path.get(norm(ws.get("path")), [])
            if not agents and not running:
                continue
            print(f"       {ws.get('path')}  ({ws.get('displayName')})")
            for a in agents:
                print(f"         agent    {a.get('address')}  {a.get('agentType')}  {a.get('state')}")
            for t in running:
                title = t.get("title") or t.get("name") or ""
                print(f"         terminal {t.get('handle') or t.get('id')}  {title}")


def cmd_who(args):
    row = pick(args.seat)
    if not row:
        sys.exit(f"seat: {args.seat} has no open session")
    print(row["address"])


def caller_seat():
    """The seat this script runs in, told by its checkout's folder name; None outside one."""
    here = os.path.dirname(os.path.abspath(__file__))
    top = subprocess.run(
        ["git", "-C", here, "rev-parse", "--show-toplevel"], capture_output=True, text=True
    ).stdout.strip()
    folder = os.path.basename(top.replace("\\", "/").rstrip("/"))
    return next((seat for seat, name in SEATS.items() if name == folder), None)


def refuse_foreign_name(args):
    """`--name` names the seat the mail goes to, which only Forge does as it hands out
    work: from another seat it would rename Forge's chat instead of the sender's own."""
    if args.name and caller_seat() != "forge":
        sys.exit(
            "seat: --name renames the seat the mail goes to, and only Forge sets another "
            "seat's name; name your own chat with: seat.py name self \"<name>\". Nothing was sent."
        )


def cmd_send(args):
    refuse_foreign_name(args)
    row = pick(args.seat)
    if not row:
        sys.exit(
            f"seat: {args.seat} has no open session; the mail was not sent. "
            f"Forge starts one with: seat.py wake {args.seat} (other seats: leave it in the session log)."
        )
    send(args.seat, row, args)


def thinking(agent, model, effort):
    """The model and effort a session is launched with. Orca takes an effort only beside a
    model, so one not named is the agent's default, asked for as it changes with each release."""
    if not model:
        known = [m for a in orca("agent", "models") if a["agent"] == agent for m in a["models"]]
        model = next((m["id"] for m in known if m.get("isDefault")), None)
        if not model:
            sys.exit(f"seat: Orca names no default model for {agent}; pass --model")
    return ["--model", model, "--effort", effort]


def cmd_wake(args):
    refuse_foreign_name(args)
    row = pick(args.seat)
    if row:
        send(args.seat, row, args)
        return
    agent = args.agent or LAUNCH_AGENT.get(args.seat)
    if not agent:
        sys.exit(f"seat: {args.seat} has no session and no default agent; pass --agent")
    prompt = f"[{args.subject}]\n\n{body_with_develop(args.body_file)}"
    launch = ["agent", "launch", "--agent", agent, "--worktree", f"path:{seat_root(args.seat)}", "--prompt", prompt]
    launch += thinking(agent, args.model, args.effort)
    result = orca(*launch)
    info = result.get("launch") or result
    outcome = info.get("outcome") or {}
    if outcome.get("kind"):
        prompt_outcome = (info.get("prompt") or {}).get("outcome")
        print(f"launched {agent} in {args.seat}: {outcome['kind']} {outcome.get('handle')} prompt={prompt_outcome}")
    else:
        # Older and newer hosts shape the receipt differently; show it rather than guess.
        print(f"launched {agent} in {args.seat}: {json.dumps(result, ensure_ascii=False)[:800]}")
    if args.name:
        handle = outcome.get("handle")
        if handle:
            rename(args.seat, handle.removeprefix("structured-agent-session-"), args.name)
        else:
            print(f"seat: {args.seat} not renamed: the launch receipt names no session", file=sys.stderr)
    print("check with: python .cowork/tools/seat.py list")


def cmd_name(args):
    if args.seat == "self":
        rename("self", None, args.name)
        return
    if args.session:
        rename(args.seat, args.session.removeprefix("orca_session_id:"), args.name)
        return
    # The newest open session may be a successor a session manager just launched,
    # not the chat meant: with more than one open, name none and ask for the id.
    rows = [r for r in sessions(args.seat) if not r["closed"]]
    if not rows:
        sys.exit(f"seat: {args.seat} has no open session to name")
    if len(rows) > 1:
        listed = "; ".join(f"{r['address']} ({r['state']}, {r['title']!r})" for r in rows)
        sys.exit(f"seat: {args.seat} has {len(rows)} open sessions; name one with --session <id>: {listed}")
    rename(args.seat, rows[0]["address"].removeprefix("orca_session_id:"), args.name)


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("list").set_defaults(fn=cmd_list)
    sub.add_parser("hosts").set_defaults(fn=cmd_hosts)
    w = sub.add_parser("who")
    w.add_argument("seat", choices=SEATS)
    w.set_defaults(fn=cmd_who)
    n = sub.add_parser("name")
    n.add_argument("seat", choices=[*SEATS, "self"])
    n.add_argument("name")
    n.add_argument("--session", help="the chat to name, as `list` prints it; needed when the seat has more than one open")
    n.set_defaults(fn=cmd_name)
    for name, fn in (("send", cmd_send), ("wake", cmd_wake)):
        s = sub.add_parser(name)
        s.add_argument("seat", choices=SEATS)
        s.add_argument("--subject", required=True)
        s.add_argument("--body-file", required=True)
        s.add_argument("--type", choices=MAIL_TYPES, default="status" if name == "send" else "dispatch")
        s.add_argument(
            "--name",
            help="Forge only: the receiving seat's chat name for the work this mail gives it",
        )
        if name == "wake":
            s.add_argument("--agent")
            s.add_argument("--model")
            s.add_argument("--effort", default="high")
        s.set_defaults(fn=fn)
    args = p.parse_args()
    args.fn(args)


if __name__ == "__main__":
    main()
