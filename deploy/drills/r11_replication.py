"""TASK-193 R11a drill: how PostgreSQL synchronous replication behaves for a fleet pair.

Two ledger databases (the fleet's TimescaleDB image), `fleet-db-a` the primary and
`fleet-db-b` its synchronous standby, on their own docker network. No fleet runs:
this measures the database mechanics that R11 builds on (ADR-081 D9).

  M1  a commit on A is on B when it returns
  M2  B stalls: how long A's commits wait, when A notices, and whether emptying
      `synchronous_standby_names` releases the waiting commit
  M3  B returns: it catches up and becomes synchronous again
  M4  A dies with a commit waiting on a B cut off the network: B is promoted,
      and every commit A acknowledged is on it — the waiting one is not
  M5  A comes back as B's standby through pg_rewind: the write A never
      acknowledged is gone from it too

A stalled standby (`docker pause`) still receives into its socket buffer, so a
commit A never acknowledged can reach it and survive a failover: synchronous
replication promises that acknowledged commits survive, not that the others
vanish. M4 cuts B off the network instead, so the waiting write stays on A.

With Docker running (the data tier is not needed):

    python deploy/drills/r11_replication.py [--keep]

The report lands in storages/r11/ (gitignored).
"""

from __future__ import annotations

import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
RUN = REPO / "storages" / "r11"
IMAGE = "timescale/timescaledb:2.30.1-pg16"
NETWORK = "probe-r11"
DB = "probe_fleet"
DATA = "/var/lib/postgresql/data"
# Short enough that a stalled standby is noticed within a lease (TASK-193 §20 D-1).
SENDER_TIMEOUT = "5s"
NODES = {"A": "fleet-db-a", "B": "fleet-db-b"}
APP = {"A": "fleet_a", "B": "fleet_b"}

T0 = time.monotonic()
EVENTS: list[str] = []
RESULTS: list[tuple[str, bool, str]] = []


def now() -> float:
    return time.monotonic() - T0


def note(msg: str) -> None:
    line = f"[{now():7.1f}s] {msg}"
    EVENTS.append(line)
    print(line, flush=True)


def check(step: str, ok: bool, detail: str) -> bool:
    RESULTS.append((step, ok, detail))
    note(f"{'PASS' if ok else 'FAIL'} {step}: {detail}")
    return ok


def docker(*args: str, check_rc: bool = True) -> str:
    out = subprocess.run(["docker", *args], capture_output=True, text=True,
                         encoding="utf-8", errors="replace")
    if check_rc and out.returncode != 0:
        raise RuntimeError(f"docker {' '.join(args[:3])}: {out.stderr.strip()}")
    return out.stdout.strip()


def sql(node: str, query: str, db: str = DB) -> str:
    out = subprocess.run(["docker", "exec", NODES[node], "psql", "-U", "probe", "-d", db,
                          "-v", "ON_ERROR_STOP=1", "-tAc", query],
                         capture_output=True, text=True, encoding="utf-8", errors="replace")
    if out.returncode != 0:
        raise RuntimeError(f"{node}: {query[:60]}: {out.stderr.strip()}")
    return out.stdout.strip()


def try_sql(node: str, query: str) -> str | None:
    try:
        return sql(node, query)
    except RuntimeError:
        return None


def wait(what: str, cond, within: float, every: float = 0.2):
    deadline = time.monotonic() + within
    while time.monotonic() < deadline:
        got = cond()
        if got:
            return got
        time.sleep(every)
    note(f"timed out after {within:.0f}s waiting for {what}")
    return None


def start_insert(node: str, tag: str) -> subprocess.Popen:
    """An insert that may wait on the standby, run in the background."""
    return subprocess.Popen(["docker", "exec", NODES[node], "psql", "-U", "probe", "-d", DB,
                             "-tAc", f"INSERT INTO drill(tag) VALUES ('{tag}')"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def tcp_ready(node: str) -> bool:
    """Up on TCP: the image's init runs a socket-only server first, then restarts."""
    return subprocess.run(["docker", "exec", NODES[node], "pg_isready", "-h", "127.0.0.1",
                           "-U", "probe"], capture_output=True).returncode == 0


def rows(node: str) -> set[str]:
    return set(filter(None, sql(node, "SELECT tag FROM drill").splitlines()))


def replication(node: str) -> str:
    """`application_name:sync_state` rows of the node's walsenders."""
    return sql(node, "SELECT string_agg(application_name || ':' || sync_state, ',') "
                     "FROM pg_stat_replication") or ""


def set_sync(node: str, names: str) -> None:
    sql(node, f"ALTER SYSTEM SET synchronous_standby_names = '{names}'")
    sql(node, "SELECT pg_reload_conf()")


# --- setup ---------------------------------------------------------------------------------------

def teardown() -> None:
    for name in NODES.values():
        docker("rm", "-f", name, check_rc=False)
    for name in NODES.values():
        docker("volume", "rm", "-f", f"{name}-data", check_rc=False)
    docker("network", "rm", NETWORK, check_rc=False)


def run_node(side: str) -> None:
    docker("run", "-d", "--name", NODES[side], "--network", NETWORK,
           "-e", "POSTGRES_USER=probe", "-e", "POSTGRES_PASSWORD=probe", "-e", f"POSTGRES_DB={DB}",
           "-v", f"{NODES[side]}-data:{DATA}", IMAGE,
           "postgres", "-c", "wal_log_hints=on", "-c", f"wal_sender_timeout={SENDER_TIMEOUT}")


def standby_of(side: str, source: str, how: str) -> None:
    """Make `side`'s stopped data directory a standby of `source`, as `how` does it."""
    conninfo = (f"host={NODES[source]} user=probe password=probe "
                f"application_name={APP[side]}")
    script = {
        "basebackup": f"chown postgres:postgres {DATA} && chmod 700 {DATA} && "
                      f"su-exec postgres pg_basebackup -d '{conninfo}' -D {DATA} -R -X stream "
                      "--checkpoint=fast",
        "rewind": f"su-exec postgres pg_rewind --target-pgdata={DATA} "
                  f"--source-server='{conninfo} dbname={DB}' -R",
    }[how]
    out = subprocess.run(["docker", "run", "--rm", "--network", NETWORK,
                          "-v", f"{NODES[side]}-data:{DATA}", IMAGE, "sh", "-c",
                          script + f" && echo \"primary_conninfo = '{conninfo}'\" "
                                   f">> {DATA}/postgresql.auto.conf"],
                         capture_output=True, text=True, encoding="utf-8", errors="replace")
    (RUN / f"{how}-{side}.log").write_text(out.stdout + out.stderr, encoding="utf-8")
    if out.returncode != 0:
        raise RuntimeError(f"{how} of {side} from {source}: {out.stderr.strip()[-800:]}")


def setup() -> None:
    teardown()
    RUN.mkdir(parents=True, exist_ok=True)
    docker("network", "create", NETWORK)
    run_node("A")
    wait("A up", lambda: tcp_ready("A"), 60, 0.5)
    # The image's pg_hba lets replication connect only locally.
    docker("exec", NODES["A"], "sh", "-c",
           f"echo 'host replication all all scram-sha-256' >> {DATA}/pg_hba.conf")
    sql("A", "SELECT pg_reload_conf()")
    sql("A", "CREATE TABLE drill (tag text PRIMARY KEY, at timestamptz DEFAULT now())")
    # In the configuration, not only on the command line: pg_rewind first runs the
    # target's crash recovery in single-user mode, which reads no -c options, and
    # a start without it records it off in the control file.
    sql("A", "ALTER SYSTEM SET wal_log_hints = on")
    # pg_rewind reads the old primary's WAL back to the last checkpoint the two
    # share; recycled, it cannot rewind and the node is copied afresh instead.
    sql("A", "ALTER SYSTEM SET wal_keep_size = '512MB'")
    note("A up: primary, a table to write to")
    standby_of("B", "A", "basebackup")
    run_node("B")
    wait("B streaming", lambda: APP["B"] in replication("A"), 60, 0.5)
    # Synchronous only once the standby streams: set at start, the image's own
    # init writes would wait on a standby that does not exist yet.
    set_sync("A", f"FIRST 1 ({APP['B']})")
    got = wait("B synchronous", lambda: f"{APP['B']}:sync" in replication("A"), 30)
    check("0 B is A's synchronous standby", bool(got), f"A walsenders: {replication('A')}")


# --- measurements --------------------------------------------------------------------------------

def m1() -> None:
    began = time.monotonic()
    sql("A", "INSERT INTO drill(tag) VALUES ('m1')")
    took = (time.monotonic() - began) * 1000
    check("M1 a commit on A is on B when it returns", "m1" in rows("B"),
          f"commit took {took:.0f} ms (docker exec included) · B has it")


def m2() -> None:
    docker("pause", NODES["B"])
    paused = time.monotonic()
    note("B paused (a stalled standby: its connection stays open)")
    waiting = start_insert("A", "m2")
    time.sleep(1)
    check("M2a A's commit waits on the stalled standby", waiting.poll() is None,
          "insert still running 1 s after the pause")
    gone = wait("A to drop the stalled walsender", lambda: APP["B"] not in replication("A"),
                60, 0.2)
    detected = time.monotonic() - paused
    check("M2b A notices the stalled standby within wal_sender_timeout", bool(gone)
          and detected < 5 + 3, f"walsender gone {detected:.1f}s after the pause "
                                f"(wal_sender_timeout {SENDER_TIMEOUT})")
    check("M2c the commit still waits after the walsender is gone", waiting.poll() is None,
          "a synchronous commit waits for a named standby, not for a live walsender")
    emptied = time.monotonic()
    set_sync("A", "")
    done = wait("the waiting commit", lambda: waiting.poll() is not None, 10, 0.05)
    check("M2d emptying synchronous_standby_names releases the waiting commit",
          bool(done) and waiting.returncode == 0,
          f"returned {time.monotonic() - emptied:.2f}s after the reload · "
          f"waited {time.monotonic() - paused:.1f}s in all")
    sql("A", "INSERT INTO drill(tag) VALUES ('m2-unprotected')")
    note("A kept writing with no synchronous standby (unprotected)")


def m3() -> None:
    docker("unpause", NODES["B"])
    back = time.monotonic()
    got = wait("B streaming again", lambda: APP["B"] in replication("A"), 60, 0.2)
    check("M3a B reconnects and streams", bool(got),
          f"{time.monotonic() - back:.1f}s after the unpause · {replication('A')}")
    caught = wait("B caught up", lambda: {"m2", "m2-unprotected"} <= rows("B"), 30, 0.2)
    check("M3b B catches up with what A wrote alone", bool(caught), f"B rows {sorted(rows('B'))}")
    set_sync("A", f"FIRST 1 ({APP['B']})")
    sync = wait("B synchronous", lambda: f"{APP['B']}:sync" in replication("A"), 30)
    check("M3c B is synchronous again", bool(sync), replication("A"))


def m4() -> None:
    acked = []
    for i in range(20):
        sql("A", f"INSERT INTO drill(tag) VALUES ('m4-{i}')")
        acked.append(f"m4-{i}")
    docker("network", "disconnect", NETWORK, NODES["B"])
    waiting = start_insert("A", "m4-never-acked")
    time.sleep(1)
    check("M4a the last commit waits (B cut off) when A dies", waiting.poll() is None,
          "m4-never-acked written on A, not acknowledged")
    docker("kill", NODES["A"])
    note("A killed")
    docker("network", "connect", NETWORK, NODES["B"])
    began = time.monotonic()
    sql("B", "SELECT pg_promote(true, 30)")
    writable = wait("B writable", lambda: try_sql("B", "SELECT pg_is_in_recovery()") == "f",
                    30, 0.05)
    took = time.monotonic() - began
    check("M4b B promoted", bool(writable), f"writable {took:.2f}s after pg_promote")
    have = rows("B")
    check("M4c every commit A acknowledged is on B", set(acked) <= have,
          f"{len(set(acked) & have)}/{len(acked)} acknowledged rows")
    check("M4d the commit A never acknowledged is not", "m4-never-acked" not in have,
          "m4-never-acked absent on B")
    sql("B", "INSERT INTO drill(tag) VALUES ('m4-after')")


def m5() -> None:
    docker("rm", "-f", NODES["A"])
    began = time.monotonic()
    # B, now primary, lets replication in and has no synchronous standby yet.
    docker("exec", NODES["B"], "sh", "-c",
           f"grep -q '^host replication' {DATA}/pg_hba.conf || "
           f"echo 'host replication all all scram-sha-256' >> {DATA}/pg_hba.conf")
    sql("B", "SELECT pg_reload_conf()")
    try:
        standby_of("A", "B", "rewind")
        how = "pg_rewind"
    except RuntimeError as e:
        note(f"pg_rewind failed, taking a fresh copy: {e}")
        docker("volume", "rm", "-f", f"{NODES['A']}-data")
        standby_of("A", "B", "basebackup")
        how = "base backup"
    run_node("A")
    got = wait("A streaming from B", lambda: APP["A"] in replication("B"), 60, 0.5)
    check("M5a the old primary rejoins as B's standby", bool(got),
          f"by {how} · {time.monotonic() - began:.1f}s · B walsenders {replication('B')}")
    set_sync("B", f"FIRST 1 ({APP['A']})")
    sync = wait("A synchronous", lambda: f"{APP['A']}:sync" in replication("B"), 30)
    check("M5b A is B's synchronous standby", bool(sync), replication("B"))
    have = wait("A caught up", lambda: "m4-after" in (rows("A") if try_sql("A", "SELECT 1")
                                                       else set()) and rows("A"), 30, 0.5)
    check("M5c A dropped the write it never acknowledged",
          bool(have) and "m4-never-acked" not in have and have == rows("B"),
          f"A has m4-after, not m4-never-acked, and the same {len(have or [])} rows as B")


def main() -> int:
    try:
        setup()
        m1()
        m2()
        m3()
        m4()
        m5()
    except Exception as e:
        check("drill", False, f"aborted: {e!r}")
    finally:
        if "--keep" not in sys.argv:
            teardown()
        RUN.mkdir(parents=True, exist_ok=True)
        report = RUN / "drill-report.md"
        report.write_text("# R11a drill\n\n" + "\n".join(
            f"- {'PASS' if ok else 'FAIL'} {step}: {detail}" for step, ok, detail in RESULTS)
            + "\n\n## Timeline\n\n```\n" + "\n".join(EVENTS) + "\n```\n", encoding="utf-8")
        print(f"report: {report}")
    return 0 if RESULTS and all(ok for _, ok, _ in RESULTS) else 1


if __name__ == "__main__":
    sys.exit(main())
