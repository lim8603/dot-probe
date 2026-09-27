"""Rejoin drill: after a replicated pair fails over, the old primary database comes
back as the new primary's standby on its own, and the pair can fail back (ADR-081 D9).

It runs the failover drill first (`r11b_failover.py`: A active, B's database
synchronous, fleet A dies, B promotes its database) and goes on from there:

  5  a write reaches A's database after the failover and is never acknowledged
     (its synchronous list names a standby that is gone); agent A, given the
     database role, sees its database is the old primary (both primaries, B's
     timeline ahead), stops it, rewinds it onto B and starts it as B's standby.
     The rejoin is recorded on B's ledger and fleet B raises the alarm; B makes
     the rejoined database synchronous again and the witness hears it
  6  fleet A comes back as the standby, commits go to B, then fleet B dies:
     A promotes its database and holds every acknowledged commit, before and
     after both failovers, in order, and none that was never acknowledged

A `seqs` table (bigserial) stands in for the ledger's sequence: every row
acknowledged anywhere is on the last primary, once, in the order it was written.
Sequences may skip values after a promotion (they are logged ahead), never repeat.

The agent handles the database containers through the command overrides of its
role (docker instead of a PostgreSQL service on the host). With the data tier up
and no local stack running:

    python deploy/drills/r11c_rejoin.py [--keep]

Needs `grpcurl` on PATH. Logs and the report land in storages/r11c/.
"""

from __future__ import annotations

import json
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import r11b_failover as base  # noqa: E402

base.RUN = base.REPO / "storages" / "r11c"
AGENT_ADDR = "127.0.0.1:27612"
AGENT_ENV = {
    "PROBE_AGENT_DATA_DIR": str(base.RUN / "agent-a"),
    "PROBE_AGENT_CONTROL_ADDR": AGENT_ADDR,
    # No Solution to report to: the database watch runs without the server.
    "PROBE_AGENT_REPORT_URL": "http://127.0.0.1:1",
    "RUST_LOG": "info",
}
SOURCE_B = f"host={base.NODES['B']} user=probe password=probe dbname={base.DB}"


def build_agent() -> None:
    cmd = ["cargo", "build", "-p", "probe-agent-server", "--features",
           "probe-agent-server/serve,probe-agent-server/insecure-plaintext", "--bin", "agent-serve"]
    done = subprocess.run(cmd, cwd=base.REPO, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    if done.returncode != 0:
        raise RuntimeError(f"agent build failed: {done.stderr[-2000:]}")
    base.note("plaintext agent built")


def grpc(method: str, body: dict) -> dict:
    out = subprocess.run(["grpcurl", "-plaintext", "-import-path", str(base.REPO / "proto"),
                          "-proto", "agent.proto", "-d", json.dumps(body), AGENT_ADDR,
                          f"probe.agent.AgentControlService/{method}"],
                         capture_output=True, text=True, timeout=30)
    if out.returncode != 0:
        raise RuntimeError(f"{method}: {out.stderr.strip()}")
    return json.loads(out.stdout or "{}")


def role_for_a() -> dict:
    """A's database role, handled as the drill's containers are."""
    volume = f"{base.NODES['A']}-data:{base.DATA}"
    in_network = ["docker", "run", "--rm", "--network", base.NETWORK, "-v", volume, base.IMAGE]
    return {
        "local_url": f"postgresql://probe:probe@127.0.0.1:{base.DB_PORT['A']}/{base.DB}",
        "peer_url": f"postgresql://probe:probe@127.0.0.1:{base.DB_PORT['B']}/{base.DB}",
        "control": {
            "data_dir": base.DATA,
            # SIGINT is PostgreSQL's fast shutdown: clean, as a rewind needs, and it does
            # not wait for the sessions still waiting on a standby that is gone.
            "stop": ["docker", "stop", "--signal", "SIGINT", "-t", "60", base.NODES["A"]],
            "start": ["docker", "start", base.NODES["A"]],
            "rewind": in_network + ["su-exec", "postgres", "pg_rewind",
                                    "--target-pgdata={data_dir}", f"--source-server={SOURCE_B}",
                                    "--write-recovery-conf", "--progress"],
            "basebackup": in_network + [
                "sh", "-c", f"rm -rf {base.DATA}/* && su-exec postgres pg_basebackup "
                            f"-d '{SOURCE_B}' -D {base.DATA} -R -X stream --checkpoint=fast"],
        },
    }


def seq_rows(node: str) -> list[tuple[int, str]]:
    out = base.sql(node, "SELECT seq || ' ' || tag FROM seqs ORDER BY seq")
    return [(int(s), t) for s, t in (line.split(" ", 1) for line in out.splitlines() if line)]


def write_seqs(node: str, tags: list[str]) -> None:
    for tag in tags:
        base.sql(node, f"INSERT INTO seqs(tag) VALUES ('{tag}')")


def streaming_to(node: str) -> int:
    return int(base.try_sql(node, "SELECT count(*) FROM pg_stat_replication "
                                  "WHERE state = 'streaming'") or 0)


def rejoin_record() -> str:
    return base.try_sql("B", "SELECT how || ' ' || coalesce(discarded_bytes, -1) || ' ' || "
                             "(alarmed_at IS NOT NULL) FROM ledger.db_rejoins "
                             "ORDER BY id DESC LIMIT 1") or ""


def run() -> None:
    base.RUN.mkdir(parents=True, exist_ok=True)
    build_agent()
    setup = base.setup_dbs

    def setup_with_seqs() -> None:
        setup()
        base.sql("A", "CREATE TABLE seqs (seq bigserial PRIMARY KEY, tag text UNIQUE)")
        write_seqs("A", [f"p{i}" for i in range(10)])

    base.setup_dbs = setup_with_seqs
    base.run()
    if not all(ok for _, ok, _ in base.RESULTS):
        raise RuntimeError("the failover part did not pass; the rejoin needs it")

    # 5. The old primary rejoins as B's standby.
    stray = base.write_in_background("A", "never-acked")
    time.sleep(1)
    base.check("5a a write on the old primary waits for a standby that is gone",
               stray.poll() is None, "still waiting")
    base.launch("agent-a", base.BIN / "agent-serve.exe", AGENT_ENV)
    reply = base.wait(_try_role, 30, 1)
    base.check("5b agent A takes the database role", bool(reply) and reply.get("ok") is True,
               json.dumps(reply))
    began = time.monotonic()
    standby = base.wait(lambda: base.try_sql("A", "SELECT pg_is_in_recovery()") == "t", 90, 0.5)
    base.check("5c A's database is a standby again", bool(standby),
               f"{time.monotonic() - began:.1f}s after the role · "
               f"{'rewound' if base.saw('agent-a', 'rejoined as the standby') else 'see agent-a.log'}")
    base.check("5d it streams from B", bool(base.wait(lambda: streaming_to("B") >= 1, 30)),
               f"{streaming_to('B')} streaming")
    record = base.wait(lambda: rejoin_record().endswith("true") and rejoin_record(), 30)
    how, dropped, _ = (record or "? ? ?").split(" ")
    base.check("5e the rejoin is recorded on B and fleet B raised the alarm",
               how == "rewind", f"how={how} · discarded_bytes={dropped} · alarmed")
    base.check("5f the write never acknowledged was dropped",
               dropped not in ("?", "-1") and int(dropped) > 0
               and "never-acked" not in base.rows("B"),
               f"{dropped} byte(s) past the divergence · not on B")
    base.check("5g B makes the rejoined database synchronous",
               bool(base.wait(lambda: base.names("B") == "*", 30)),
               f"list {base.names('B')!r}")
    pair_id = base.solution_sql(
        f"SELECT id FROM fleet_pairs WHERE name = '{base.PAIR_NAME}'")
    base.check("5h the witness hears synchronous",
               bool(base.wait(lambda: base.witness_standby(pair_id) == "synchronous", 20)),
               f"standby_db = {base.witness_standby(pair_id)}")
    stray.wait(timeout=30)

    # 6. Fleet A stands by again, then fleet B dies: A fails back onto its database.
    key = base.secret()
    at = base.mark("fleet-a")
    base.launch("fleet-a", base.BIN / "fleet-serve.exe", base.fleet_env("A", key, pair_id))
    base.check("6a fleet A stands by and hears B",
               bool(base.wait(lambda: base.saw(
                   "fleet-a", f"hears the active fleet on {base.HOST['B']}", at), 60)),
               "A: hears the active fleet")
    write_seqs("B", [f"q{i}" for i in range(10)])
    time.sleep(base.TTL_SECS / 5 * 2)
    at = base.mark("fleet-a")
    base.stop("fleet-b")
    killed = time.monotonic()
    back = base.wait(lambda: base.saw("fleet-a", "fleet: ACTIVE", at), base.TTL_SECS * 4)
    base.check("6b A takes over again", bool(back),
               f"{time.monotonic() - killed:.1f}s after the kill")
    base.check("6c A promoted its database",
               base.try_sql("A", "SELECT pg_is_in_recovery()") == "f", "A's database is primary")
    write_seqs("A", [f"r{i}" for i in range(10)])
    got = seq_rows("A")
    want = [f"p{i}" for i in range(10)] + [f"q{i}" for i in range(10)] + [
        f"r{i}" for i in range(10)]
    seqs = [s for s, _ in got]
    base.check("6d every acknowledged row, in the order written, none twice",
               [t for _, t in got] == want and seqs == sorted(set(seqs)),
               f"{len(got)}/{len(want)} · seq {seqs[0] if seqs else '-'}..{seqs[-1] if seqs else '-'}")
    have = base.rows("A")
    acked = {f"acked-{i}" for i in range(20)}
    base.check("6e the first failover's acknowledged commits are still there",
               acked <= have and "never-acked" not in have,
               f"{len(acked & have)}/{len(acked)} · never-acked absent")


def _try_role() -> dict | None:
    try:
        return grpc("SetDatabaseRole", role_for_a())
    except (RuntimeError, subprocess.TimeoutExpired):
        return None


def main() -> int:
    try:
        run()
    except Exception as e:  # noqa: BLE001 - a drill reports whatever stopped it
        base.check("drill", False, f"stopped: {e}")
    finally:
        for name in list(base.PROCS):
            base.stop(name)
        if "--keep" not in sys.argv:
            base.teardown_dbs()
    results = base.RESULTS
    passed = sum(ok for _, ok, _ in results)
    report = [f"R11c drill — {passed}/{len(results)}"] + [
        f"{'PASS' if ok else 'FAIL'} {step} — {detail}" for step, ok, detail in results]
    (base.RUN / "report.txt").write_text("\n".join(report) + "\n", encoding="utf-8")
    print("\n".join(report))
    return 0 if passed == len(results) else 1


if __name__ == "__main__":
    sys.exit(main())
