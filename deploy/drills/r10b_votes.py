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

import sys
import time

from drill_common import BIN, REPO, Harness, psql, solution_sql

RUN = REPO / "storages" / "r10b"
LEDGER_DB = "probe_fleet_votes"
TTL_SECS = 5
PAIR_NAME = "r10b drill"
HOST = {"A": "votes-a", "B": "votes-b"}
PORTS = {
    "A": {"grpc": 21161, "http": 8181, "peer": 21162, "pair": 21163, "mqtt": 1983},
    "B": {"grpc": 21261, "http": 8281, "peer": 21262, "pair": 21263, "mqtt": 2083},
}

H = Harness(RUN, events_file=True, sep=" — ", ports=PORTS)
RESULTS = H.results
PROCS = H.procs
note, check, wait = H.note, H.check, H.wait
secret, launch, stop = H.secret, H.launch, H.stop
log, saw, mark = H.log, H.saw, H.mark
build, start_solution = H.build, H.start_solution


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
        # The ledger is new: no robot of it is where the fleet last knew it.
        "FLEET_NEW_PLACE_WAIT_S": "3",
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
