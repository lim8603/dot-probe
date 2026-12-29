"""A fleet of a pair on one ledger that freezes past its lease and wakes again (ADR-081).

Two real fleets run on this machine, each under a host name of its own, with FLEET_HA=external on
one ledger. The drill stops every thread of the active one for longer than its lease lasts, as a
machine that is suspended or starved does, and lets it go on:

  mid-write   frozen with a write of its own under way: the database is held up until one waits
  at-rest     the other way round, frozen at any moment

Each time the standby takes over while the old one stands. Woken, the old one ends with exit code
3, by which its agent starts it again as the standby, and writes nothing any more. Then the new
one is killed and started again: every order that had ended has ended the same way still, none is
gone, and every order either fleet said yes to comes to an end.

  python deploy/drills/frozen_fleet_drill.py [--no-build] [--fleet <fleet-serve>]

--fleet runs another build of the fleet, to compare the two.

Seen here: the standby taking over, the old one's exit code 3, no row written by it after it lost
the lease, and the orders once the new one has started again.
Not seen here: a write made before the freeze and committed after waking. The old fleet ends
before that commit goes out, so a build without the fence passes too; the fleet's own integration
tests on the ledger cover that order of events.

It needs the Docker data tier and `grpcurl` on PATH, and no stack: it makes a database of its own
in the data tier, uses ports of its own, no Redis and no Solution, and ends only what it started.

Who wrote is told by the database itself: each fleet connects under a name of its own, and a
trigger on each table of the ledger notes the name with every row written.

Shown by moves of the fleet's stand-in robots, which carry nothing: what is kept of payloads is
covered only by the old fleet writing to no table. Their ids are new with each process, so an
order under way as a fleet goes waits for its robot, and is then given to another.

Exit 0 = every expectation held. Logs and the report land in storages/frozen-fleet/.
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import signal
import subprocess
import sys
import threading
import time
import uuid
from pathlib import Path

from drill_common import BIN, REPO, Harness, psql

RUN = REPO / "storages" / "frozen-fleet"
LEDGER, DB = "probe-timescale", "probe_fleet_frozen_drill"
WORLD = REPO / "deploy" / "examples" / "demo-world.ir.json"
PLACES = ("N-DOOR-N", "N-WH-N")
PORTS = {"A": {"grpc": 21361, "http": 8381, "peer": 21362},
         "B": {"grpc": 21461, "http": 8481, "peer": 21462}}
TTL_S = 5
FROZEN_S = 3 * TTL_S  # at the least: well past the lease
FLEET = BIN / ("fleet-serve.exe" if os.name == "nt" else "fleet-serve")
CLAIM_S = 10  # how long an order waits for a robot the new fleet does not hear
LIVE = 4  # the orders under way at a time: two robots do no more
EXIT_LEASE_LOST = 3
ENDED = {"completed", "partially_completed", "failed", "rejected", "cancelled", "deadline_exceeded"}
# What a fleet writes of itself, which no restart takes an order, a payload or a robot from.
OF_ITSELF = {"fleet_lease", "fleet_runs", "compat"}

HARNESS = Harness(RUN, events_file=True, sep=": ")
note, check, wait = HARNESS.note, HARNESS.check, HARNESS.wait_for


class NotReached(Exception):
    """What a scene rests on did not happen, so it says nothing of the fleet."""


# --- verdicts --------------------------------------------------------------------------------

def judge_silent(writes: list[tuple[str, str, int]], old: str) -> list[str]:
    """The tables a restart reads that `old` wrote to, of `writes` as (who, table, rows)."""
    return [f"{old} wrote {rows} rows to {table}" for who, table, rows in writes
            if who == old and table not in OF_ITSELF]


def judge_kept(before: dict[str, str], after: dict[str, str]) -> list[str]:
    """The orders that ended before the restart and are gone or read otherwise after it."""
    return [f"{order} was {state} and is {after.get(order, 'gone')}" for order, state in before.items()
            if state in ENDED and after.get(order) != state]


def judge_ended(taken: set[str], states: dict[str, str]) -> list[str]:
    """The orders a fleet said yes to that came to no end."""
    return [f"{order} is {states.get(order, 'gone')}" for order in sorted(taken)
            if states.get(order) not in ENDED]


# --- the two fleets ----------------------------------------------------------------------------

def who(side: str) -> str:
    """The name the fleet of `side` connects to the ledger under."""
    return f"frozen-{side}"


def fleet_env(side: str, key: str) -> dict[str, str]:
    mine = PORTS[side]
    return {
        "COMPUTERNAME": f"FROZEN-{side}",
        "JWT_SECRET": key,
        "FLEET_HA": "external",
        "FLEET_LEASE_TTL_SECS": str(TTL_S),
        "FLEET_LEDGER_DATABASE_URL":
            f"postgresql://probe:probe@127.0.0.1:5433/{DB}?application_name={who(side)}",
        "FLEET_GRPC_ADDR": f"127.0.0.1:{mine['grpc']}",
        "FLEET_HTTP_ADDR": f"127.0.0.1:{mine['http']}",
        "FLEET_PEER_ADDR": f"127.0.0.1:{mine['peer']}",
        "WORLD_IR_PATH": str(WORLD),
        "FLEET_STUB_ROBOTS": "2",
        "FLEET_NEW_PLACE_WAIT_S": "3",
        "FLEET_RECOVERY_CLAIM_S": str(CLAIM_S),
        "REWIND_DIR": str(RUN / f"rewind-{side}"),
        "RUST_LOG": "info",
    }


def start(side: str, key: str, says: str, within: float = 60) -> None:
    """Starts the fleet of `side` and waits until it says `says`."""
    at = HARNESS.mark(who(side))
    HARNESS.launch(who(side), FLEET, fleet_env(side, key))
    if not wait(f"{side}: {says}", lambda: HARNESS.saw(who(side), says, at), within):
        raise NotReached(f"the fleet of {side} did not say {says!r}")


def suspended(pid: int, on: bool) -> None:
    """Stops every thread of process `pid`, or lets them go on."""
    if os.name != "nt":
        os.kill(pid, signal.SIGSTOP if on else signal.SIGCONT)
        return
    kernel, nt = ctypes.WinDLL("kernel32", use_last_error=True), ctypes.WinDLL("ntdll")
    kernel.OpenProcess.restype = ctypes.c_void_p
    handle = kernel.OpenProcess(0x0800, False, pid)  # PROCESS_SUSPEND_RESUME
    if not handle:
        raise OSError(ctypes.get_last_error(), f"process {pid} cannot be opened")
    try:
        status = (nt.NtSuspendProcess if on else nt.NtResumeProcess)(ctypes.c_void_p(handle))
        if status != 0:
            raise OSError(f"process {pid}: status {status & 0xffffffff:#x}")
    finally:
        kernel.CloseHandle(ctypes.c_void_p(handle))


# --- the ledger --------------------------------------------------------------------------------

def sql(query: str, db: str = DB) -> str:
    return psql(LEDGER, db, query)


def fresh_ledger() -> None:
    sql(f"DROP DATABASE IF EXISTS {DB} WITH (FORCE)", db="postgres")
    sql(f"CREATE DATABASE {DB}", db="postgres")


def note_writers() -> int:
    """Has the database note who writes each row of the ledger; how many tables it notes."""
    sql("CREATE TABLE public.writes (who text NOT NULL, tab text NOT NULL)")
    sql("CREATE FUNCTION public.note_write() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN "
        "INSERT INTO public.writes (who, tab) VALUES (current_setting('application_name'), TG_TABLE_NAME); "
        "RETURN NULL; END $$")
    tables = sql("SELECT tablename FROM pg_tables WHERE schemaname = 'ledger' ORDER BY 1").split()
    for table in tables:
        sql(f"CREATE TRIGGER note_write AFTER INSERT OR UPDATE OR DELETE ON ledger.{table} "
            "FOR EACH ROW EXECUTE FUNCTION public.note_write()")
    noted = sql("SELECT count(*) FROM pg_trigger WHERE tgname = 'note_write'")
    if not tables or int(noted or 0) != len(tables):
        raise NotReached(f"{noted or 0} of {len(tables)} tables note who writes")
    return len(tables)


def written() -> dict[tuple[str, str], int]:
    """The rows committed so far, by who wrote them and to which table."""
    rows = sql("SELECT who, tab, count(*) FROM public.writes GROUP BY 1, 2 ORDER BY 1, 2")
    return {(w, t): int(n) for w, t, n in (row.split("|") for row in rows.splitlines() if row)}


def committed_since(before: dict, after: dict) -> list[tuple[str, str, int]]:
    """What came to be committed between two looks. Told by what shows, not by when it was
    written: a write under way as its fleet froze was made before, and is committed after."""
    return [(w, t, n - before.get((w, t), 0)) for (w, t), n in after.items() if n > before.get((w, t), 0)]


def states() -> dict[str, str]:
    """The state of each order in the ledger, by the name it was sent under."""
    rows = sql("SELECT external_id, state FROM ledger.orders")
    return dict(row.split("|") for row in rows.splitlines() if row)


def held_up(side: str) -> int:
    """How many of the fleet's statements wait for a lock."""
    return int(sql("SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock' "
                   f"AND application_name = '{who(side)}'") or 0)


# --- orders ------------------------------------------------------------------------------------

class Upstream:
    """Keeps up to `LIVE` moves under way at the fleet of `to`, and the names of those taken."""

    def __init__(self) -> None:
        self.to: str | None = None
        self.taken: set[str] = set()
        self.over = threading.Event()
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.thread.start()

    def run(self) -> None:
        sent = 0
        while not self.over.wait(0.5):
            side = self.to
            if side is None or len(judge_ended(self.taken, states())) >= LIVE:
                continue
            name, sent = f"frozen-{uuid.uuid4().hex[:12]}", sent + 1
            order = {"order_source": "MES", "kind": "ORDER_KIND_MOVE", "dest_zone_id": PLACES[sent % 2],
                     "envelope": {"message_id": str(uuid.uuid4()), "correlation_id": name}}
            if (order_service(side, "SubmitOrder", order) or {}).get("success"):
                self.taken.add(name)


def order_service(side: str, method: str, body: dict) -> dict | None:
    """Calls the order service of `side`; None when it gave no answer."""
    try:
        out = subprocess.run(
            ["grpcurl", "-plaintext", "-max-time", "3", "-import-path", str(REPO / "proto"),
             "-proto", "order.proto", "-d", json.dumps(body), f"127.0.0.1:{PORTS[side]['grpc']}",
             f"probe.order.OrderService/{method}"],
            capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=8)
        return json.loads(out.stdout) if out.returncode == 0 else None
    except (subprocess.TimeoutExpired, ValueError):
        return None


# --- the scenes --------------------------------------------------------------------------------

def freeze_mid_write(side: str) -> None:
    """Freezes the fleet of `side` while the database holds a batch of its records up at the
    table each batch writes last, so that nothing but its commit is left for when it wakes."""
    lock = subprocess.Popen(
        ["docker", "exec", LEDGER, "psql", "-U", "probe", "-d", DB, "-c",
         "BEGIN; LOCK TABLE ledger.fleet_state IN SHARE ROW EXCLUSIVE MODE; "
         "SELECT pg_sleep(3); COMMIT"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        waiting = wait("a write to be held up", lambda: held_up(side), 2.5, 0.05)
        if not waiting:
            raise NotReached("no write of the fleet was held up")
        suspended(HARNESS.procs[who(side)].pid, True)
        note(f"{side} frozen with {waiting} of its writes under way")
    finally:
        lock.wait()


def scene(name: str, old: str, new: str, key: str, upstream: Upstream) -> None:
    """The fleet of `old`, active, freezes and wakes; that of `new` stands by."""
    def step(what: str, failed: list[str], detail: str) -> None:
        check(f"{name}: {what}", not failed, "; ".join(failed[:5]) or detail)

    upstream.to = old
    time.sleep(10)
    if not upstream.taken:
        raise NotReached(f"the fleet of {old} took no order")
    process, at = HARNESS.procs[who(old)], HARNESS.mark(who(new))
    if name == "mid-write":
        freeze_mid_write(old)
    else:
        suspended(process.pid, True)
        note(f"{old} frozen")
    began = time.monotonic()
    try:
        took = wait(f"{new} to take over", lambda: HARNESS.saw(who(new), "fleet: ACTIVE", at), 4 * TTL_S, 0.1)
        step("the standby takes over", [] if took else ["it did not"], f"{time.monotonic() - began:.1f} s")
        if not took:
            raise NotReached("nothing took over")
        before = written()
        upstream.to = new
        time.sleep(max(0.0, FROZEN_S - (time.monotonic() - began)))
    finally:
        suspended(process.pid, False)
    note(f"{old} wakes after {time.monotonic() - began:.1f} s")
    try:
        code = process.wait(2 * TTL_S)
    except subprocess.TimeoutExpired:
        code = None
    step("woken, the old one ends as one that lost its lease",
         [] if code == EXIT_LEASE_LOST else [f"exit code {code}"], f"exit code {code}")
    time.sleep(3)
    writes = committed_since(before, written())
    step("it writes nothing a restart reads", judge_silent(writes, who(old)), f"since the takeover: {writes}")
    if not any(w == who(new) and t == "orders" for w, t, _ in writes):
        raise NotReached("the new fleet's writes were not noted, so nothing is told of the old one's")

    upstream.to = None
    time.sleep(4)  # the last order sent is answered
    wait("the orders to end", lambda: not judge_ended(upstream.taken, states()), 180, 1)
    before = states()
    tally = {state: list(before.values()).count(state) for state in sorted(set(before.values()))}
    step("every order either said yes to ends", judge_ended(upstream.taken, before), f"{tally}")

    HARNESS.stop(who(new))
    start(new, key, "fleet: ACTIVE")
    time.sleep(CLAIM_S)
    step("started again, the new one has every order as it ended", judge_kept(before, states()),
         f"{len(before)} orders")
    told = {}
    for order in list(before)[-10:]:
        said = order_service(new, "GetOrderStatus", {"order_id": order}) or {}
        told[order] = said.get("state", "?").removeprefix("ORDER_").lower()
    step("and tells it so", judge_kept({o: before[o] for o in told}, told), f"{len(told)} asked")
    HARNESS.procs.pop(who(old))
    start(old, key, "fleet: STANDBY")


def run() -> None:
    key = HARNESS.secret()
    fresh_ledger()
    note(f"ledger database {DB} created fresh")
    start("A", key, "fleet: ACTIVE")
    note(f"{note_writers()} tables of the ledger note who writes")
    start("B", key, "fleet: STANDBY")
    upstream = Upstream()
    try:
        scene("mid-write", "A", "B", key, upstream)
        scene("at-rest", "B", "A", key, upstream)
    finally:
        upstream.over.set()
        upstream.thread.join(10)


def main() -> int:
    global FLEET
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--no-build", action="store_true", help="use target/debug/fleet-serve as it is")
    parser.add_argument("--fleet", type=Path, default=FLEET, help="the fleet-serve to run, built with insecure-plaintext")
    args = parser.parse_args()
    given, FLEET = args.fleet != FLEET, args.fleet
    RUN.mkdir(parents=True, exist_ok=True)
    for old in RUN.glob("*.log"):
        old.unlink()
    missed = None
    try:
        if not (args.no_build or given):
            HARNESS.build()
        run()
    except NotReached as e:
        missed = str(e)
        note(f"NOT REACHED: {e}")
    finally:
        for name in list(HARNESS.procs):
            HARNESS.stop(name)
        sql(f"DROP DATABASE IF EXISTS {DB} WITH (FORCE)", db="postgres")
    failed = [step for step, ok, _ in HARNESS.results if not ok]
    if missed:
        print(f"NOT REACHED: {missed}")
    print(f"FAILED {len(failed)}: " + "; ".join(failed) if failed else "" if missed else "PASS")
    return 1 if failed or missed else 0


if __name__ == "__main__":
    sys.exit(main())
