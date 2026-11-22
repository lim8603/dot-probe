"""Writes a run's manifest: what the run ran on, so two runs can be told apart and one run made again.

A run's result hangs on more than its seed solution. The fleet's applied
policy is the solution's, but the simulated world is not: robot-sim's model
files (drain and charge rates), the roster it was started with (start charge,
bodies) and the wireless field all sit outside the solution, as do the commit
and whether the binaries were built debug or release. Two runs alike in seed
but apart in any of these are not the same run.

So, once the stack is up and the fleet has taken the solution's policy, this
writes `manifest.json` into the run's folder:

  - the fleet's applied policy (`GET /policy/applied`): every key filled in,
    the solution it came from and when, the keys it left unread, the stop
    behaviour and the route-cost values
  - the live solution: id, name, world pack hash and map version
  - the commit and whether the tree had changes
  - the build each stack process runs (debug or release), read off the path of
    the binary it was started from
  - the sha256 of the roster robot-sim was started with, of each model file it
    names and of the wireless field robot-sim was given, if any

  python deploy/drills/run_manifest.py --out storages/seed-run-<name>

Read off the running stack, not off the start script's switches: what ran is
what the processes were started with.
"""

import argparse
import hashlib
import json
import pathlib
import re
import shlex
import subprocess
import sys
import time
from datetime import datetime, timezone

from drive_limits_drill import FLEET_HTTP, SOLUTION, http, token
from robot_sim_orders import REPO, STACK

# A roster's model line, as run-local-stack.ps1 writes it: a TOML string.
MODEL = re.compile(r'^\s*model\s*=\s*"((?:[^"\\]|\\.)*)"\s*$', re.MULTILINE)


def build_kind(command_line: str) -> str:
    """`release` or `debug` by the cargo profile folder the binary runs from."""
    path = command_line.replace("/", "\\").lower()
    if "\\target\\release\\" in path:
        return "release"
    if "\\target\\debug\\" in path:
        return "debug"
    return "unknown"


def signal_arg(command_line: str) -> str | None:
    """The `--signal` path robot-sim was started with, or None."""
    words = shlex.split(command_line.replace("\\", "/"), posix=True)
    for i, word in enumerate(words[:-1]):
        if word == "--signal":
            return words[i + 1]
    return None


def roster_models(text: str) -> list[str]:
    """The model files a roster names, each once, in roster order."""
    seen: list[str] = []
    for m in MODEL.finditer(text):
        path = json.loads(f'"{m.group(1)}"')
        if path not in seen:
            seen.append(path)
    return seen


def sha256(path: str | pathlib.Path) -> str:
    return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()


def stack_processes() -> dict[str, str]:
    """Each stack process's name and the command line it runs, from `stack.pids`."""
    pids = {}
    for line in (STACK / "stack.pids").read_text().splitlines():
        parts = line.split()
        if len(parts) == 2:
            pids[int(parts[0])] = parts[1]
    if not pids:
        sys.exit("FAIL: no processes in the stack's stack.pids: start the stack first")
    query = " OR ".join(f"ProcessId={pid}" for pid in pids)
    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command",
         f"Get-CimInstance Win32_Process -Filter '{query}' | Select-Object ProcessId,CommandLine | ConvertTo-Json"],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=True).stdout
    rows = json.loads(out or "[]")
    rows = rows if isinstance(rows, list) else [rows]
    found = {pids[row["ProcessId"]]: row["CommandLine"] or "" for row in rows}
    gone = sorted(set(pids.values()) - found.keys())
    if gone:
        sys.exit(f"FAIL: stack process(es) not running: {', '.join(gone)}")
    return found


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=REPO, capture_output=True, text=True,
                          encoding="utf-8", errors="replace", check=True).stdout.strip()


def applied_policy(wait_s: float) -> dict:
    """The fleet's applied policy once it names a solution, waiting up to `wait_s`."""
    deadline = time.monotonic() + wait_s
    while True:
        body = http("GET", f"{FLEET_HTTP}/policy/applied", token())
        if body.get("solution") or time.monotonic() >= deadline:
            return body
        time.sleep(1.0)


def live_solution(solution_id: str) -> dict:
    bearer = http("POST", f"{SOLUTION}/api/v1/auth/login",
                  body={"username": "developer", "password": "developer"})["access_token"]
    s = http("GET", f"{SOLUTION}/api/v1/solutions/{solution_id}", bearer)
    return {k: s.get(k) for k in ("id", "name", "lifecycle", "world_pack_hash", "map_version_id")}


def manifest(policy: dict, solution: dict | None, processes: dict[str, str], roster_text: str,
             roster_sha: str, file_sha, head: str, changes: list[str]) -> dict:
    """The manifest from what was read; `file_sha` hashes a path."""
    sim = processes.get("robot-sim", "")
    signal = signal_arg(sim) if sim else None
    return {
        "written_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "policy": policy,
        "solution": solution,
        "commit": {"head": head, "dirty": bool(changes), "changes": changes},
        "builds": {name: build_kind(line) for name, line in sorted(processes.items())},
        "simulation": {
            "roster": roster_sha,
            "models": {path: file_sha(path) for path in roster_models(roster_text)},
            "signal": {signal: file_sha(signal)} if signal else None,
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", required=True, help="the run's folder; manifest.json is written into it")
    parser.add_argument("--wait", type=float, default=60,
                        help="how long to wait for the fleet to take a solution's policy, s")
    args = parser.parse_args()
    policy = applied_policy(args.wait)
    if not policy.get("solution"):
        sys.exit(f"FAIL: the fleet applies no solution's policy after {args.wait:.0f} s: "
                 "it runs on its defaults, which is not the run to record")
    processes = stack_processes()
    roster = STACK / "robot-sim-roster.toml"
    roster_text = roster.read_text(encoding="utf-8") if roster.exists() else ""
    changes = [line for line in git("status", "--porcelain").splitlines() if line]
    out = manifest(policy, live_solution(policy["solution"]), processes, roster_text,
                   sha256(roster) if roster.exists() else None, sha256, git("rev-parse", "HEAD"), changes)
    folder = pathlib.Path(args.out)
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / "manifest.json"
    path.write_text(json.dumps(out, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{path}: solution {out['solution']['name']} {policy['solution'][:8]}, "
          f"commit {out['commit']['head'][:8]}{' (dirty)' if changes else ''}, builds {out['builds']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
