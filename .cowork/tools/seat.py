"""Find a seat's agent session in Orca and mail it, so every seat uses the same commands.

The four seats are sibling checkouts of one parent folder, told apart by folder name:
  forge  dot-probe          the main session
  pulse  dot-probe-rt       robot seat
  lux    dot-probe-lux      frontend seat
  sage   dot-probe-review   review clone (another vendor's model)

  python .cowork/tools/seat.py list
  python .cowork/tools/seat.py who <seat>
  python .cowork/tools/seat.py send <seat> --subject S --body-file F [--type T]
  python .cowork/tools/seat.py wake <seat> --subject S --body-file F [--type T] [--agent A] [--model M]

`send` wakes the receiving session: Orca starts a new turn in a chat that had finished.
`wake` sends when the seat has a session and otherwise launches one with the body as its
prompt. The sage seat launches Codex by default: the reviewer must come from another vendor
than the seats it reviews. `--agent` overrides the default.

Nothing here retries. A failed send or launch prints what Orca said and exits non-zero;
sending again could deliver the mail twice or start a second agent.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys

SEATS = {
    "forge": "dot-probe",
    "pulse": "dot-probe-rt",
    "lux": "dot-probe-lux",
    "sage": "dot-probe-review",
}
LAUNCH_AGENT = {"forge": "claude", "pulse": "claude", "lux": "claude", "sage": "codex"}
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
    gives the last update time, joined on the Orca session id.
    """
    root = norm(seat_root(seat))
    me = os.environ.get("ORCA_AGENT_SESSION_ID", "")
    updated = {a["orcaSessionId"]: a.get("updatedAt", 0) for a in orca("agent", "list")["agents"]}
    rows = []
    for ws in orca("worktree", "ps")["worktrees"]:
        if norm(ws.get("path")) != root:
            continue
        for a in ws.get("agents", []):
            sid = a.get("orcaSessionId") or ""
            if not a.get("address") or sid == me:
                continue
            rows.append(
                {
                    "address": a["address"],
                    "agent": a.get("agentType"),
                    "state": a.get("state"),
                    "workspace": ws.get("displayName"),
                    "updatedAt": updated.get(sid, 0),
                }
            )
    rows.sort(key=lambda r: r["updatedAt"], reverse=True)
    return rows


def pick(seat):
    rows = sessions(seat)
    if len(rows) > 1:
        others = ", ".join(f"{r['address']} ({r['agent']}, {r['state']})" for r in rows[1:])
        print(f"seat: {seat} has {len(rows)} sessions; using the newest. Others: {others}", file=sys.stderr)
    return rows[0] if rows else None


def send(seat, row, args):
    out = orca(
        "orchestration", "send",
        "--to", row["address"],
        "--type", args.type,
        "--subject", args.subject,
        "--body-file", args.body_file,
    )
    msg = out.get("messageId") or out.get("id") or json.dumps(out, ensure_ascii=False)
    print(f"sent to {seat} {row['address']} ({row['agent']}, was {row['state']}): {msg}")


def cmd_list(_args):
    for seat in SEATS:
        rows = sessions(seat)
        print(f"{seat:6} {seat_root(seat)}")
        if not rows:
            print("       (no session)")
        for r in rows:
            print(f"       {r['address']}  {r['agent']}  {r['state']}")


def cmd_who(args):
    row = pick(args.seat)
    if not row:
        sys.exit(f"seat: {args.seat} has no session")
    print(row["address"])


def cmd_send(args):
    row = pick(args.seat)
    if not row:
        sys.exit(
            f"seat: {args.seat} has no session; the mail was not sent. "
            f"Leave it in the session log, or ask the main session to wake the seat."
        )
    send(args.seat, row, args)


def cmd_wake(args):
    row = pick(args.seat)
    if row:
        send(args.seat, row, args)
        return
    agent = args.agent or LAUNCH_AGENT.get(args.seat)
    if not agent:
        sys.exit(f"seat: {args.seat} has no session and no default agent; pass --agent")
    with open(args.body_file, encoding="utf-8") as f:
        prompt = f"[{args.subject}]\n\n{f.read()}"
    launch = ["agent", "launch", "--agent", agent, "--worktree", f"path:{seat_root(args.seat)}", "--prompt", prompt]
    if args.model:
        launch += ["--model", args.model]
    result = orca(*launch)
    info = result.get("launch") or result
    outcome = info.get("outcome") or {}
    if outcome.get("kind"):
        prompt_outcome = (info.get("prompt") or {}).get("outcome")
        print(f"launched {agent} in {args.seat}: {outcome['kind']} {outcome.get('handle')} prompt={prompt_outcome}")
    else:
        # Older and newer hosts shape the receipt differently; show it rather than guess.
        print(f"launched {agent} in {args.seat}: {json.dumps(result, ensure_ascii=False)[:800]}")
    print("check with: python .cowork/tools/seat.py list")


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("list").set_defaults(fn=cmd_list)
    w = sub.add_parser("who")
    w.add_argument("seat", choices=SEATS)
    w.set_defaults(fn=cmd_who)
    for name, fn in (("send", cmd_send), ("wake", cmd_wake)):
        s = sub.add_parser(name)
        s.add_argument("seat", choices=SEATS)
        s.add_argument("--subject", required=True)
        s.add_argument("--body-file", required=True)
        s.add_argument("--type", choices=MAIL_TYPES, default="status" if name == "send" else "dispatch")
        if name == "wake":
            s.add_argument("--agent")
            s.add_argument("--model")
        s.set_defaults(fn=fn)
    args = p.parse_args()
    args.fn(args)


if __name__ == "__main__":
    main()
