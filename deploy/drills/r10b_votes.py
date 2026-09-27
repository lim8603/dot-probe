"""TASK-193 R10b-2 drill: the votes of a replicated pair (ADR-081 D9, TASK-193 section 20).

Two fleet-serve processes on this host, named apart (`COMPUTERNAME`), both with
FLEET_HA=builtin and FLEET_HA_DB=replicated on one ledger database, and Solution as
the witness. That database is no standby, so neither fleet promotes it and the
active one reports the other host's database as behind with every beat. The drill
checks the beat between the fleets, not the replication (R11b):

  1  A takes the lease; B stands by and hears A's beat
  2  Solution stops: A keeps the lease on B's vote past two lease lengths
  3  Solution is back: A renews there again, still the only active fleet
  4  A dies: B does not claim, since A's last beat called its database behind
  5  A starts again and takes the lease back (the host that held it last)
  6  Solution stops and B dies: A has no vote left and stops within the lease

With the data tier up and no local stack running:

    python deploy/drills/r10b_votes.py

It builds plaintext binaries first (a `cargo test --features serve` in between leaves
TLS-only binaries under the same names). Logs and the report land in storages/r10b/.
"""

from __future__ import annotations

import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
RUN = REPO / "storages" / "r10b"
BIN = REPO / "target" / "debug"
LEDGER_DB = "probe_fleet_votes"
TTL_SECS = 5
PAIR_NAME = "r10b drill"
HOST = {"A": "votes-a", "B": "votes-b"}
PORTS = {
    "A": {"grpc": 21161, "http": 8181, "peer": 21162, "pair": 21163, "mqtt": 1983},
    "B": {"grpc": 21261, "http": 8281, "peer": 21262, "pair": 21263, "mqtt": 2083},
}

T0 = time.monotonic()
RESULTS: list[tuple[str, bool, str]] = []
PROCS: dict[str, subprocess.Popen] = {}


def note(msg: str) -> None:
    line = f"[{time.monotonic() - T0:7.1f}s] {msg}"
    print(line, flush=True)
    with open(RUN / "events.log", "a", encoding="utf-8") as f:
        f.write(line + "\n")


def check(step: str, ok: bool, detail: str) -> bool:
    RESULTS.append((step, ok, detail))
    note(f"{'PASS' if ok else 'FAIL'} {step} — {detail}")
    return ok


def wait(cond, within: float, every: float = 0.2):
    end = time.monotonic() + within
    while time.monotonic() < end:
        got = cond()
        if got:
            return got
        time.sleep(every)
    return None


def psql(container: str, db: str, query: str) -> str:
    out = subprocess.run(["docker", "exec", container, "psql", "-U", "probe", "-d", db, "-tAc",
                          query], capture_output=True, text=True, encoding="utf-8")
    return out.stdout.strip()


def solution_sql(query: str) -> str:
    return psql("probe-postgres", "probe_solution", query)


def secret() -> str:
    path = REPO / "storages" / "local-stack" / "jwt.secret"
    if path.exists():
        return path.read_text().strip()
    path = RUN / "jwt.secret"
    if not path.exists():
        path.write_text(os.urandom(32).hex())
    return path.read_text().strip()


def ota_public_key() -> str:
    key = REPO / "storages" / "local-stack" / "ota-signing.key"
    sign = BIN / "solution-sign-package.exe"
    if not key.exists():
        key.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([str(sign), "keygen", "--out", str(key)], check=True, capture_output=True)
    return subprocess.run([str(sign), "public", "--key", str(key)], check=True,
                          capture_output=True, text=True).stdout.strip()


def launch(name: str, exe: Path, env: dict[str, str]) -> None:
    log = open(RUN / f"{name}.log", "ab")
    PROCS[name] = subprocess.Popen([str(exe)], env={**os.environ, **env}, cwd=REPO,
                                   stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                   creationflags=getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0))
    note(f"started {name} (pid {PROCS[name].pid})")


def stop(name: str) -> None:
    proc = PROCS.pop(name, None)
    if proc and proc.poll() is None:
        proc.kill()
        proc.wait()
        note(f"killed {name}")


def log(name: str) -> str:
    path = RUN / f"{name}.log"
    return path.read_text(encoding="utf-8", errors="replace") if path.exists() else ""


def saw(name: str, text: str, after: int = 0) -> bool:
    return text in log(name)[after:]


def mark(name: str) -> int:
    return len(log(name))


def build() -> None:
    cmd = ["cargo", "build", "-p", "probe-fleet-server", "--features",
           "probe-fleet-server/serve,probe-fleet-server/insecure-plaintext", "--bin", "fleet-serve",
           "-p", "probe-solution-server", "--features", "probe-solution-server/insecure-plaintext",
           "--bin", "solution-serve", "--bin", "solution-sign-package"]
    done = subprocess.run(cmd, cwd=REPO, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    if done.returncode != 0:
        raise RuntimeError(f"build failed: {done.stderr[-2000:]}")
    note("plaintext binaries built")


def fleet_env(side: str, key: str, pair_id: str) -> dict[str, str]:
    mine, other = PORTS[side], PORTS["B" if side == "A" else "A"]
    return {
        "COMPUTERNAME": HOST[side],
        "JWT_SECRET": key,
        "FLEET_HA": "builtin",
        "FLEET_HA_DB": "replicated",
        "FLEET_PAIR_ID": pair_id,
        "FLEET_LEASE_TTL_SECS": str(TTL_SECS),
        "FLEET_SOLUTION_SIGNAL_ADDR": "127.0.0.1:27421",
        "FLEET_LEDGER_DATABASE_URL": f"postgresql://probe:probe@localhost:5433/{LEDGER_DB}",
        "FLEET_GRPC_ADDR": f"127.0.0.1:{mine['grpc']}",
        "FLEET_HTTP_ADDR": f"127.0.0.1:{mine['http']}",
        "FLEET_PEER_ADDR": f"127.0.0.1:{mine['peer']}",
        "FLEET_PAIR_ADDR": f"127.0.0.1:{mine['pair']}",
        # Two networks to the other fleet; the first leads nowhere.
        "FLEET_PAIR_PEERS": f"127.0.0.1:1,127.0.0.1:{other['pair']}",
        "CONDUIT_MQTT_LISTEN": f"127.0.0.1:{mine['mqtt']}",
        "REDIS_URL": "redis://localhost:6379",
        "REWIND_DIR": str(RUN / f"rewind-{side.lower()}"),
        "RUST_LOG": "info",
    }


def start_solution(key: str) -> None:
    at = mark("solution")
    launch("solution", BIN / "solution-serve.exe", {
        "DATABASE_URL": "postgresql://probe:probe@localhost:5432/probe_solution",
        "OTA_PUBLIC_KEY": ota_public_key(),
        "OTA_STORAGE_ROOT": str(RUN / "ota-storage"),
        "JWT_SECRET": key,
        "FLEET_GRPC_URL": f"http://127.0.0.1:{PORTS['A']['grpc']},"
                          f"http://127.0.0.1:{PORTS['B']['grpc']}",
    })
    if not wait(lambda: saw("solution", "27421", at), 60, 0.5):
        raise RuntimeError("Solution did not open its fleet-signal port")


def active(side: str) -> bool:
    return saw(f"fleet-{side.lower()}", "fleet: ACTIVE")


def run() -> None:
    RUN.mkdir(parents=True, exist_ok=True)
    for old in RUN.glob("*.log"):
        old.unlink()
    build()
    key = secret()
    psql("probe-timescale", "postgres", f"DROP DATABASE IF EXISTS {LEDGER_DB} WITH (FORCE)")
    psql("probe-timescale", "postgres", f"CREATE DATABASE {LEDGER_DB}")
    start_solution(key)
    solution_sql(f"DELETE FROM fleet_pairs WHERE name = '{PAIR_NAME}'")
    pair_id = solution_sql(
        f"INSERT INTO fleet_pairs (name, main_host, backup_host) VALUES "
        f"('{PAIR_NAME}', '{HOST['A']}', '{HOST['B']}') RETURNING id").splitlines()[0]
    note(f"pair {pair_id}: {HOST['A']} + {HOST['B']}")

    # 1. A first, so it takes the lease; then B stands by and hears A.
    launch("fleet-a", BIN / "fleet-serve.exe", fleet_env("A", key, pair_id))
    check("1a A takes the lease", bool(wait(lambda: active("A"), 60)),
          solution_sql(f"SELECT holder_host, generation FROM fleet_pairs WHERE id = '{pair_id}'"))
    launch("fleet-b", BIN / "fleet-serve.exe", fleet_env("B", key, pair_id))
    check("1b B hears A's beat",
          bool(wait(lambda: saw("fleet-b", f"hears the active fleet on {HOST['A']}"), 30)),
          "B: hears the active fleet")
    time.sleep(TTL_SECS * 1.5)
    check("1c B stays standby", not active("B"), "no ACTIVE line in B")

    # 2. Solution stops: A keeps the lease on B's vote.
    at = mark("fleet-a")
    stop("solution")
    time.sleep(TTL_SECS * 2.5)
    check("2a A is still active past two leases", PROCS["fleet-a"].poll() is None,
          f"A exit {PROCS['fleet-a'].poll()}")
    check("2b A kept on B's vote", saw("fleet-a", "kept on the other fleet's vote", at),
          "A: kept on the other fleet's vote")
    check("2c B did not claim", not active("B"), "no ACTIVE line in B")

    # 3. Solution is back: A renews there again.
    start_solution(key)
    time.sleep(TTL_SECS)
    check("3a A still active with Solution back", PROCS["fleet-a"].poll() is None
          and not active("B"), f"A exit {PROCS['fleet-a'].poll()}")
    standby = solution_sql(f"SELECT standby_db FROM fleet_pairs WHERE id = '{pair_id}'")
    check("3b A reports B's database behind", standby == "behind", f"standby_db = {standby}")

    # 4. A dies: B's last beat said behind, so B does not claim.
    at = mark("fleet-b")
    stop("fleet-a")
    said = wait(lambda: saw("fleet-b", "STANDBY CANNOT TAKE OVER ON ITS OWN", at), TTL_SECS * 3)
    check("4a B says it cannot take over", bool(said), "B: cannot take over on its own")
    time.sleep(TTL_SECS)
    check("4b B stays standby", not active("B"), "no ACTIVE line in B")

    # 5. A starts again and takes the lease back: its host held it last.
    at = mark("fleet-a")
    launch("fleet-a", BIN / "fleet-serve.exe", fleet_env("A", key, pair_id))
    check("5a A takes the lease back", bool(wait(lambda: saw("fleet-a", "fleet: ACTIVE", at), 60)),
          solution_sql(f"SELECT holder_host, generation FROM fleet_pairs WHERE id = '{pair_id}'"))
    at = mark("fleet-b")
    check("5b B hears A again",
          bool(wait(lambda: saw("fleet-b", f"hears the active fleet on {HOST['A']}", at), 30)),
          "B: hears the active fleet")

    # 6. Solution stops and B dies: A has no vote left.
    stop("solution")
    time.sleep(1)
    stop("fleet-b")
    cut = time.monotonic()
    code = wait(lambda: PROCS["fleet-a"].poll(), TTL_SECS * 3, 0.1)
    check("6a A stops within the lease", code == 3 and time.monotonic() - cut < TTL_SECS,
          f"exit {code} after {time.monotonic() - cut:.1f}s")


def main() -> int:
    try:
        run()
    except Exception as e:  # noqa: BLE001 - a drill reports whatever stopped it
        check("drill", False, f"stopped: {e}")
    finally:
        for name in list(PROCS):
            stop(name)
    passed = sum(ok for _, ok, _ in RESULTS)
    report = [f"R10b-2 drill — {passed}/{len(RESULTS)}"] + [
        f"{'PASS' if ok else 'FAIL'} {step} — {detail}" for step, ok, detail in RESULTS]
    (RUN / "report.txt").write_text("\n".join(report) + "\n", encoding="utf-8")
    print("\n".join(report))
    return 0 if passed == len(RESULTS) else 1


if __name__ == "__main__":
    sys.exit(main())
