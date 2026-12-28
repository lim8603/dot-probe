"""Helpers the redundancy and replication drills share.

`Harness` holds what one drill run keeps: the timeline, the PASS/FAIL results and the
processes it started. A drill builds one next to its constants and binds the methods it
uses to module names, so its steps read `note(...)`, `check(...)`, `launch(...)`.
`DbNodes` does the same for a drill that drives Postgres containers.
"""

from __future__ import annotations

import os
import subprocess
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BIN = REPO / "target" / "debug"


def stack_robot_id(robot: int) -> str:
    """The id the running stack's fleet connects its dev robot `robot` (0 or 1) by, as
    run-local-stack.ps1 recorded it: the robot's Solution robot instance id."""
    path = REPO / "storages" / "local-stack" / "stack.robots"
    ids = path.read_text(encoding="utf-8").split() if path.exists() else []
    if len(ids) <= robot:
        raise SystemExit(f"FAIL: {path} names no robot {robot + 1}: start the stack with "
                         "deploy/run-local-stack.ps1 -Conduit first")
    return ids[robot]


def psql(container: str, db: str, query: str) -> str:
    out = subprocess.run(["docker", "exec", container, "psql", "-U", "probe", "-d", db, "-tAc",
                          query], capture_output=True, text=True, encoding="utf-8")
    return out.stdout.strip()


def solution_sql(query: str) -> str:
    return psql("probe-postgres", "probe_solution", query)


def docker(*args: str, check_rc: bool = True) -> str:
    out = subprocess.run(["docker", *args], capture_output=True, text=True,
                         encoding="utf-8", errors="replace")
    if check_rc and out.returncode != 0:
        raise RuntimeError(f"docker {' '.join(args[:3])}: {out.stderr.strip()}")
    return out.stdout.strip()


class DbNodes:
    """The Postgres containers of a drill, by side, all holding the database `db`."""

    def __init__(self, nodes: dict[str, str], db: str) -> None:
        self.nodes = nodes
        self.db = db

    def sql(self, node: str, query: str, db: str | None = None) -> str:
        out = subprocess.run(["docker", "exec", self.nodes[node], "psql", "-U", "probe", "-d",
                              db or self.db, "-v", "ON_ERROR_STOP=1", "-tAc", query],
                             capture_output=True, text=True, encoding="utf-8", errors="replace")
        if out.returncode != 0:
            raise RuntimeError(f"{node}: {query[:60]}: {out.stderr.strip()}")
        return out.stdout.strip()

    def try_sql(self, node: str, query: str) -> str | None:
        try:
            return self.sql(node, query)
        except RuntimeError:
            return None

    def rows(self, node: str) -> set[str]:
        return set(filter(None, self.sql(node, "SELECT tag FROM drill").splitlines()))

    def tcp_ready(self, node: str) -> bool:
        """Up on TCP: the image's init runs a socket-only server first, then restarts."""
        return subprocess.run(["docker", "exec", self.nodes[node], "pg_isready", "-h",
                               "127.0.0.1", "-U", "probe"], capture_output=True).returncode == 0


class Harness:
    """Timeline, results and child processes of one drill run, under the directory `run`.

    `events_file` appends every timeline line to `run/events.log`; without it the lines are
    kept in `events` for the drill's report. `sep` is what follows the step in a check line.
    `ports` is the per-side port table `start_solution` points the Solution at.
    """

    def __init__(self, run: Path, *, events_file: bool, sep: str,
                 ports: dict[str, dict[str, int]] | None = None) -> None:
        self.run = run
        self.events_file = events_file
        self.sep = sep
        self.ports = ports
        self.t0 = time.monotonic()
        self.events: list[str] = []
        self.results: list[tuple[str, bool, str]] = []
        self.procs: dict[str, subprocess.Popen] = {}

    def now(self) -> float:
        return time.monotonic() - self.t0

    def note(self, msg: str) -> None:
        line = f"[{self.now():7.1f}s] {msg}"
        if self.events_file:
            print(line, flush=True)
            with open(self.run / "events.log", "a", encoding="utf-8") as f:
                f.write(line + "\n")
        else:
            self.events.append(line)
            print(line, flush=True)

    def check(self, step: str, ok: bool, detail: str) -> bool:
        self.results.append((step, ok, detail))
        self.note(f"{'PASS' if ok else 'FAIL'} {step}{self.sep}{detail}")
        return ok

    def wait(self, cond, within: float, every: float = 0.2):
        end = time.monotonic() + within
        while time.monotonic() < end:
            got = cond()
            if got:
                return got
            time.sleep(every)
        return None

    def wait_for(self, what: str, cond, within: float, every: float = 0.2):
        """Like `wait`, and says on the timeline what it gave up on."""
        deadline = time.monotonic() + within
        while time.monotonic() < deadline:
            got = cond()
            if got:
                return got
            time.sleep(every)
        self.note(f"timed out after {within:.0f}s waiting for {what}")
        return None

    def secret(self) -> str:
        path = REPO / "storages" / "local-stack" / "jwt.secret"
        if path.exists():
            return path.read_text().strip()
        self.run.mkdir(parents=True, exist_ok=True)
        path = self.run / "jwt.secret"
        if not path.exists():
            path.write_text(os.urandom(32).hex())
        return path.read_text().strip()

    def launch(self, name: str, exe: Path, env: dict[str, str]) -> None:
        log = open(self.run / f"{name}.log", "ab")
        self.procs[name] = subprocess.Popen(
            [str(exe)], env={**os.environ, **env}, cwd=REPO, stdin=subprocess.DEVNULL,
            stdout=log, stderr=subprocess.STDOUT,
            creationflags=getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0))
        self.note(f"started {name} (pid {self.procs[name].pid})")

    def stop(self, name: str) -> None:
        proc = self.procs.pop(name, None)
        if proc and proc.poll() is None:
            proc.kill()
            proc.wait()
            self.note(f"killed {name}")

    def log(self, name: str) -> str:
        path = self.run / f"{name}.log"
        return path.read_text(encoding="utf-8", errors="replace") if path.exists() else ""

    def saw(self, name: str, text: str, after: int = 0) -> bool:
        return text in self.log(name)[after:]

    def mark(self, name: str) -> int:
        return len(self.log(name))

    def build(self) -> None:
        cmd = ["cargo", "build", "-p", "probe-fleet-server", "--features",
               "probe-fleet-server/serve,probe-fleet-server/insecure-plaintext", "--bin",
               "fleet-serve", "-p", "probe-solution-server", "--features",
               "probe-solution-server/insecure-plaintext", "--bin", "solution-serve", "--bin",
               "solution-sign-package"]
        done = subprocess.run(cmd, cwd=REPO, capture_output=True, text=True, encoding="utf-8",
                              errors="replace")
        if done.returncode != 0:
            raise RuntimeError(f"build failed: {done.stderr[-2000:]}")
        self.note("plaintext binaries built")

    def start_solution(self, key: str) -> None:
        at = self.mark("solution")
        self.launch("solution", BIN / "solution-serve.exe", {
            "DATABASE_URL": "postgresql://probe:probe@localhost:5432/probe_solution",
            "OTA_PUBLIC_KEY": ota_public_key(),
            "OTA_STORAGE_ROOT": str(self.run / "ota-storage"),
            "JWT_SECRET": key,
            "FLEET_GRPC_URL": f"http://127.0.0.1:{self.ports['A']['grpc']},"
                              f"http://127.0.0.1:{self.ports['B']['grpc']}",
        })
        if not self.wait(lambda: self.saw("solution", "27421", at), 60, 0.5):
            raise RuntimeError("Solution did not open its fleet-signal port")


def ota_public_key() -> str:
    key = REPO / "storages" / "local-stack" / "ota-signing.key"
    sign = BIN / "solution-sign-package.exe"
    if not key.exists():
        key.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([str(sign), "keygen", "--out", str(key)], check=True, capture_output=True)
    return subprocess.run([str(sign), "public", "--key", str(key)], check=True,
                          capture_output=True, text=True).stdout.strip()
