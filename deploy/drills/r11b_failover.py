"""TASK-193 R11b drill: a replicated pair fails over onto its synchronous standby
(ADR-081 D9, TASK-193 section 20).

Two ledger databases on their own docker network (`fleet-db-a` the primary,
`fleet-db-b` its standby, published to this host), two fleet-serve processes named
apart (`COMPUTERNAME`) with FLEET_HA_DB=replicated, each on its own host's
database, and Solution as the witness:

  1  A takes the lease and makes B's database synchronous itself
  2  B's database dies: A empties the list within a lease, its commits go on
     unprotected, and the witness hears `behind`
  3  B's database comes back: A makes it synchronous again
  4  commits A acknowledged, then fleet A dies: B claims, promotes its database
     (which the install had also given a list — released before the migration
     commits) and every acknowledged commit is there

The old primary rejoining as the new standby is R11c. With the data tier up (Solution's
database, Redis) and no local stack running:

    python deploy/drills/r11b_failover.py [--keep]

It builds plaintext binaries first. Logs and the report land in storages/r11b/.
"""

from __future__ import annotations

import subprocess
import sys
import time

from drill_common import BIN, REPO, DbNodes, Harness, docker, solution_sql

RUN = REPO / "storages" / "r11b"
IMAGE = "timescale/timescaledb:2.30.1-pg16"
NETWORK = "probe-r11b"
DB = "probe_fleet"
DATA = "/var/lib/postgresql/data"
NODES = {"A": "fleet-db-a", "B": "fleet-db-b"}
APP = {"A": "fleet_a", "B": "fleet_b"}
DB_PORT = {"A": 25433, "B": 25434}
TTL_SECS = 5
PAIR_NAME = "r11b drill"
HOST = {"A": "failover-a", "B": "failover-b"}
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
DBN = DbNodes(NODES, DB)
sql, try_sql, rows, tcp_ready = DBN.sql, DBN.try_sql, DBN.rows, DBN.tcp_ready


def witness_standby(pair_id: str) -> str:
    return solution_sql(f"SELECT standby_db FROM fleet_pairs WHERE id = '{pair_id}'")


def replication(node: str) -> str:
    return try_sql(node, "SELECT string_agg(application_name || ':' || sync_state, ',') "
                         "FROM pg_stat_replication") or ""


def names(node: str) -> str | None:
    return try_sql(node, "SHOW synchronous_standby_names")


# --- databases -----------------------------------------------------------------------------------

def teardown_dbs() -> None:
    for name in NODES.values():
        docker("rm", "-f", name, check_rc=False)
        docker("volume", "rm", "-f", f"{name}-data", check_rc=False)
    docker("network", "rm", NETWORK, check_rc=False)


def run_node(side: str) -> None:
    docker("run", "-d", "--name", NODES[side], "--network", NETWORK,
           "-p", f"127.0.0.1:{DB_PORT[side]}:5432",
           "-e", "POSTGRES_USER=probe", "-e", "POSTGRES_PASSWORD=probe", "-e", f"POSTGRES_DB={DB}",
           "-v", f"{NODES[side]}-data:{DATA}", IMAGE,
           "postgres", "-c", "wal_log_hints=on", "-c", "wal_sender_timeout=5s")


def base_backup_b() -> None:
    conninfo = f"host={NODES['A']} user=probe password=probe application_name={APP['B']}"
    script = (f"chown postgres:postgres {DATA} && chmod 700 {DATA} && "
              f"su-exec postgres pg_basebackup -d '{conninfo}' -D {DATA} -R -X stream "
              f"--checkpoint=fast && echo \"primary_conninfo = '{conninfo}'\" "
              f">> {DATA}/postgresql.auto.conf")
    out = subprocess.run(["docker", "run", "--rm", "--network", NETWORK,
                          "-v", f"{NODES['B']}-data:{DATA}", IMAGE, "sh", "-c", script],
                         capture_output=True, text=True, encoding="utf-8", errors="replace")
    if out.returncode != 0:
        raise RuntimeError(f"base backup of B: {out.stderr.strip()[-800:]}")


def setup_dbs() -> None:
    teardown_dbs()
    docker("network", "create", NETWORK)
    run_node("A")
    if not wait(lambda: tcp_ready("A"), 60, 0.5):
        raise RuntimeError("A did not come up")
    docker("exec", NODES["A"], "sh", "-c",
           f"echo 'host replication all all scram-sha-256' >> {DATA}/pg_hba.conf")
    sql("A", "ALTER SYSTEM SET wal_log_hints = on")
    sql("A", "ALTER SYSTEM SET wal_keep_size = '512MB'")
    sql("A", "SELECT pg_reload_conf()")
    sql("A", "CREATE TABLE drill (tag text PRIMARY KEY)")
    base_backup_b()
    run_node("B")
    if not wait(lambda: APP["B"] in replication("A"), 60, 0.5):
        raise RuntimeError("B does not stream from A")
    note(f"databases up: A primary, B streaming ({replication('A')}); no synchronous list yet")


# --- processes -----------------------------------------------------------------------------------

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
        # Not `localhost`: Windows tries ::1 first, and a port published on 127.0.0.1
        # only refuses there after about 2 s — every new connection.
        "FLEET_LEDGER_DATABASE_URL": f"postgresql://probe:probe@127.0.0.1:{DB_PORT[side]}/{DB}",
        "FLEET_GRPC_ADDR": f"127.0.0.1:{mine['grpc']}",
        "FLEET_HTTP_ADDR": f"127.0.0.1:{mine['http']}",
        "FLEET_PEER_ADDR": f"127.0.0.1:{mine['peer']}",
        "FLEET_PAIR_ADDR": f"127.0.0.1:{mine['pair']}",
        "FLEET_PAIR_PEERS": f"127.0.0.1:{other['pair']}",
        "CONDUIT_MQTT_LISTEN": f"127.0.0.1:{mine['mqtt']}",
        "REDIS_URL": "redis://localhost:6379",
        "REWIND_DIR": str(RUN / f"rewind-{side.lower()}"),
        "RUST_LOG": "info",
    }


# The log each side's fleet prints to, and how it is started and killed. R11c runs fleet A
# under its host's agent instead, so these are the drill's seams.
FLEET_LOG = {"A": "fleet-a", "B": "fleet-b"}


def start_fleet(side: str, key: str, pair_id: str) -> None:
    launch(FLEET_LOG[side], BIN / "fleet-serve.exe", fleet_env(side, key, pair_id))


def kill_fleet(side: str) -> None:
    stop(FLEET_LOG[side])


def write_in_background(node: str, tag: str) -> subprocess.Popen:
    return subprocess.Popen(["docker", "exec", NODES[node], "psql", "-U", "probe", "-d", DB,
                             "-tAc", f"INSERT INTO drill(tag) VALUES ('{tag}')"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


# --- the drill -----------------------------------------------------------------------------------

def run() -> None:
    RUN.mkdir(parents=True, exist_ok=True)
    for old in list(RUN.glob("*.log")):
        old.unlink()
    build()
    setup_dbs()
    key = secret()
    start_solution(key)
    solution_sql(f"DELETE FROM fleet_pairs WHERE name = '{PAIR_NAME}'")
    pair_id = solution_sql(
        f"INSERT INTO fleet_pairs (name, main_host, backup_host) VALUES "
        f"('{PAIR_NAME}', '{HOST['A']}', '{HOST['B']}') RETURNING id").splitlines()[0]
    note(f"pair {pair_id}: {HOST['A']} + {HOST['B']}")

    # 1. A takes the lease and makes B's database synchronous itself.
    start_fleet("A", key, pair_id)
    check("1a A takes the lease", bool(wait(lambda: saw(FLEET_LOG["A"], "fleet: ACTIVE"), 60)),
          "A: ACTIVE")
    sync = wait(lambda: f"{APP['B']}:sync" in replication("A"), 30)
    check("1b A makes B's database synchronous", bool(sync),
          f"list {names('A')!r} · {replication('A')}")
    start_fleet("B", key, pair_id)
    check("1c B stands by and hears A",
          bool(wait(lambda: saw(FLEET_LOG["B"], f"hears the active fleet on {HOST['A']}"), 60)),
          "B: hears the active fleet")
    check("1d the witness hears synchronous",
          bool(wait(lambda: witness_standby(pair_id) == "synchronous", 15)),
          f"standby_db = {witness_standby(pair_id)}")

    # 2. B's database dies: A's commits wait until A empties the list.
    at = mark(FLEET_LOG["A"])
    docker("kill", NODES["B"])
    lost = time.monotonic()
    note("B's database killed")
    writer = write_in_background("A", "while-b-down")
    done = wait(lambda: writer.poll() is not None, TTL_SECS * 4, 0.05)
    took = time.monotonic() - lost
    check("2a A's commit goes on within the lease plus wal_sender_timeout",
          bool(done) and writer.returncode == 0 and took < TTL_SECS + 5 + 2,
          f"returned {took:.1f}s after the kill")
    check("2b A emptied the list", names("A") == "" and saw(
        FLEET_LOG["A"], "emptied synchronous_standby_names", at), f"list {names('A')!r}")
    check("2c the witness hears behind",
          bool(wait(lambda: witness_standby(pair_id) == "behind", 10)),
          f"standby_db = {witness_standby(pair_id)}")
    check("2d B stays standby", not saw(FLEET_LOG["B"], "fleet: ACTIVE"), "no ACTIVE line in B")

    # 3. B's database comes back: A makes it synchronous again.
    docker("start", NODES["B"])
    back = time.monotonic()
    sync = wait(lambda: f"{APP['B']}:sync" in replication("A"), 60)
    check("3a A makes B's database synchronous again", bool(sync),
          f"{time.monotonic() - back:.1f}s after the start · list {names('A')!r}")
    check("3b B caught up with what A wrote alone",
          bool(wait(lambda: "while-b-down" in (rows("B") if try_sql("B", "SELECT 1") else set()),
                    30)), "B has while-b-down")
    check("3c the witness hears synchronous again",
          bool(wait(lambda: witness_standby(pair_id) == "synchronous", 15)),
          f"standby_db = {witness_standby(pair_id)}")
    # The install may have given the standby a list too: at promotion it names a
    # standby that is not there, and must not hold the migration.
    sql("B", "ALTER SYSTEM SET synchronous_standby_names = '*'")
    sql("B", "SELECT pg_reload_conf()")

    # 4. Commits A acknowledged, then fleet A dies: B takes over on its database.
    acked = [f"acked-{i}" for i in range(20)]
    for tag in acked:
        sql("A", f"INSERT INTO drill(tag) VALUES ('{tag}')")
    time.sleep(TTL_SECS / 5 * 2)  # a beat or two telling B it is synchronous
    at = mark(FLEET_LOG["B"])
    kill_fleet("A")
    killed = time.monotonic()
    took_over = wait(lambda: saw(FLEET_LOG["B"], "fleet: ACTIVE", at), TTL_SECS * 4)
    check("4a B takes over", bool(took_over), f"{time.monotonic() - killed:.1f}s after the kill")
    check("4b B promoted its database", saw(FLEET_LOG["B"], "promoted this host's ledger", at)
          and try_sql("B", "SELECT pg_is_in_recovery()") == "f", "B's database is primary")
    have = rows("B")
    check("4c every commit A acknowledged is on B", set(acked) <= have,
          f"{len(set(acked) & have)}/{len(acked)}")
    check("4d the list B's database had was released", names("B") == "",
          f"list {names('B')!r}")
    after = log(FLEET_LOG["B"])[at:]
    released, active = after.find("emptied synchronous_standby_names"), after.find("fleet: ACTIVE")
    check("4e B released the list before its migration", 0 <= released < active,
          "emptied, then migrated and ACTIVE")
    check("4f the witness hears behind (no standby yet)",
          bool(wait(lambda: witness_standby(pair_id) == "behind", 15)),
          f"standby_db = {witness_standby(pair_id)}")


def main() -> int:
    try:
        run()
    except Exception as e:  # noqa: BLE001 - a drill reports whatever stopped it
        check("drill", False, f"stopped: {e}")
    finally:
        for name in list(PROCS):
            stop(name)
        if "--keep" not in sys.argv:
            teardown_dbs()
    passed = sum(ok for _, ok, _ in RESULTS)
    report = [f"R11b drill — {passed}/{len(RESULTS)}"] + [
        f"{'PASS' if ok else 'FAIL'} {step} — {detail}" for step, ok, detail in RESULTS]
    (RUN / "report.txt").write_text("\n".join(report) + "\n", encoding="utf-8")
    print("\n".join(report))
    return 0 if passed == len(RESULTS) else 1


if __name__ == "__main__":
    sys.exit(main())
