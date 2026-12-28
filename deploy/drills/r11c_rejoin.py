"""Rejoin drill: after a replicated pair fails over, the witness finds the old primary
database and has its host's agent rejoin it as the new primary's standby, and the pair can
fail back (ADR-081 D9, ADR-083).

Fleet A runs as an install of its host's agent, the way a site runs it: the drill signs a
fleet release, registers it and an agent release with Solution, starts agent A, has Solution
discover and approve it (the agent hands Solution its owner token), then stages and installs
the fleet release on it with the host's instance values, standing in for the site's first
install. Those values carry how this host's database is stopped, started, rewound and copied
(`FLEET_DB_*`: docker here, not a PostgreSQL service on the host).

It runs the failover drill (`r11b_failover.py`: A active, B's database synchronous, host A
stops, B promotes its database) and goes on from there:

  5  a write reaches A's database after the failover and is never acknowledged (its
     synchronous list names a standby that is gone). Host A comes back: agent A restarts
     and Solution starts fleet A, which stands by and reports its database, still a
     primary on the old timeline. The witness judges it the old primary and has agent A
     run the fleet install's own executable as `db-rejoin`, which stops it, rewinds it onto
     B and starts it as B's standby. Solution records the rejoin and fleet B raises the
     alarm; B makes the rejoined database synchronous again and the witness hears it
  6  commits go to B, then fleet B dies: A promotes its database and holds every
     acknowledged commit, before and after both failovers, in order, and none that was
     never acknowledged

A `seqs` table (bigserial) stands in for the ledger's sequence: every row acknowledged
anywhere is on the last primary, once, in the order it was written. Sequences may skip
values after a promotion (they are logged ahead), never repeat.

With the data tier up and no local stack running:

    python deploy/drills/r11c_rejoin.py [--keep]

Needs `grpcurl` on PATH. Logs and the report land in storages/r11c/; fleet A prints into
agent-a.log, since the agent's children share its output.
"""

from __future__ import annotations

import base64
import hashlib
import hmac
import io
import json
import os
import shutil
import signal
import subprocess
import sys
import time
import urllib.error
import urllib.request
import uuid
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import r11b_failover as base  # noqa: E402
from drill_common import ota_public_key  # noqa: E402

# The base drill's helpers read its run directory through `RUN` and the harness.
base.RUN = base.H.run = base.REPO / "storages" / "r11c"
API = "http://127.0.0.1:8080/api/v1"
AGENT_DATA = base.RUN / "agent-a"
AGENT_ADDR = "127.0.0.1:27612"
DISCOVERY_PORT = 27611
FLEET_PACKAGE = "r11c-drill-fleet"
AGENT_PACKAGE = "r11c-drill-agent"
HOST_NAME = "r11c-drill-host-a"
# Fleet A's lower axis: the manifest declares it and the instance values bind it.
PEER_PORT = base.PORTS["A"]["peer"]
SOURCE_B = f"host={base.NODES['B']} user=probe password=probe dbname={base.DB}"
DB_URL = {side: f"postgresql://probe:probe@127.0.0.1:{base.DB_PORT[side]}/{base.DB}"
          for side in ("A", "B")}

# Filled as the drill sets host A up.
STATE: dict[str, str] = {}


# --- Solution's API ------------------------------------------------------------------------------

def bearer() -> str:
    def b64(raw: bytes) -> str:
        return base64.urlsafe_b64encode(raw).rstrip(b"=").decode()
    t = int(time.time())
    head = b64(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
    body = b64(json.dumps({"sub": str(uuid.uuid4()), "role": "Developer",
                           "token_type": "access", "iat": t, "exp": t + 3600}).encode())
    sig = hmac.new(base.secret().encode(), f"{head}.{body}".encode(), hashlib.sha256).digest()
    return f"{head}.{body}.{b64(sig)}"


def api(method: str, path: str, body: dict | None = None, *, raw: bytes | None = None,
        content_type: str = "application/json", timeout: float = 60) -> dict | list:
    data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
    req = urllib.request.Request(f"{API}{path}", data=data, method=method, headers={
        "Authorization": f"Bearer {bearer()}", "Content-Type": content_type})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            text = resp.read().decode()
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"{method} {path}: {e.code} {e.read().decode()[:500]}") from e
    return json.loads(text) if text else {}


def multipart(fields: dict[str, str], file_name: str, file: bytes) -> tuple[bytes, str]:
    boundary = uuid.uuid4().hex
    out = io.BytesIO()
    for name, value in fields.items():
        out.write(f"--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n"
                  f"{value}\r\n".encode())
    out.write(f"--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; "
              f"filename=\"{file_name}\"\r\nContent-Type: application/zip\r\n\r\n".encode())
    out.write(file)
    out.write(f"\r\n--{boundary}--\r\n".encode())
    return out.getvalue(), f"multipart/form-data; boundary={boundary}"


# --- releases ------------------------------------------------------------------------------------

def zipped(entries: dict[str, bytes]) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in entries.items():
            z.writestr(name, data)
    return buffer.getvalue()


def signature_of(artifact: bytes) -> str:
    path = base.RUN / "artifact.zip"
    path.write_bytes(artifact)
    key = base.REPO / "storages" / "local-stack" / "ota-signing.key"
    out = subprocess.run([str(base.BIN / "solution-sign-package.exe"), "sign", "--key", str(key),
                          str(path)], check=True, capture_output=True, text=True).stdout
    return next(line.split(":", 1)[1].strip() for line in out.splitlines()
                if line.startswith("signature:"))


def register(package: str, version: str, artifact: bytes) -> tuple[str, str]:
    """Registers `artifact` as the Windows build of the new `package` `version`: release and artifact ids."""
    made = api("POST", "/sw-packages", {"name": package, "target_device_type": "server"})
    return add_release(made["id"], version, artifact)


def add_release(package_id: str, version: str, artifact: bytes) -> tuple[str, str]:
    """Registers `artifact` as the Windows build of the package's `version`: release and artifact ids."""
    body, kind = multipart({"package_id": package_id, "version": version, "os": "windows",
                            "signature": signature_of(artifact)}, "release.zip", artifact)
    release = api("POST", "/sw-releases", raw=body, content_type=kind, timeout=300)
    return release["id"], release["artifacts"][0]["id"]


def ledger(query: str) -> str:
    """Runs `query` on Solution's database; unlike `base.solution_sql`, an error stops the drill."""
    out = subprocess.run(["docker", "exec", "probe-postgres", "psql", "-U", "probe", "-d",
                          "probe_solution", "-v", "ON_ERROR_STOP=1", "-tAc", query],
                         capture_output=True, text=True, encoding="utf-8")
    if out.returncode != 0:
        raise RuntimeError(f"Solution's database: {query[:60]}: {out.stderr.strip()}")
    return out.stdout.strip()


def forget_earlier_runs(prefix: str = "r11c-drill-") -> None:
    """Drops what an earlier run left in Solution's ledger under package names of `prefix`: its
    hosts, installs and releases."""
    drill = ("SELECT a.id FROM sw_release_artifacts a JOIN sw_releases r ON r.id = a.release_id "
             f"JOIN sw_packages p ON p.id = r.package_id WHERE p.name LIKE '{prefix}%'")
    ledger(f"DELETE FROM sw_instances WHERE agent_instance_id IS NOT NULL "
           f"AND artifact_id IN ({drill})")
    ledger(f"DELETE FROM sw_instances WHERE artifact_id IN ({drill})")
    releases = ("SELECT r.id FROM sw_releases r JOIN sw_packages p ON p.id = r.package_id "
                f"WHERE p.name LIKE '{prefix}%'")
    ledger(f"DELETE FROM sw_release_artifacts WHERE release_id IN ({releases})")
    ledger(f"DELETE FROM sw_releases WHERE id IN ({releases})")
    ledger(f"DELETE FROM sw_packages WHERE name LIKE '{prefix}%'")


# --- host A: the agent and the fleet install -----------------------------------------------------

def agent_env() -> dict[str, str]:
    return {
        "PROBE_AGENT_DATA_DIR": str(AGENT_DATA),
        "PROBE_AGENT_CONTROL_ADDR": AGENT_ADDR,
        "PROBE_AGENT_DISCOVERY_PORT": str(DISCOVERY_PORT),
        "PROBE_AGENT_REPORT_URL": "http://127.0.0.1:27420",
        "OTA_PUBLIC_KEY": ota_public_key(),
        "RUST_LOG": "info",
    }


def build_agent() -> None:
    cmd = ["cargo", "build", "-p", "probe-agent-server", "--features",
           "probe-agent-server/serve,probe-agent-server/insecure-plaintext", "--bin", "agent-serve"]
    done = subprocess.run(cmd, cwd=base.REPO, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    if done.returncode != 0:
        raise RuntimeError(f"agent build failed: {done.stderr[-2000:]}")
    base.note("plaintext agent built")


def grpc_stream(method: str, body: dict, timeout: float, addr: str = AGENT_ADDR) -> list[dict]:
    """Calls the agent at `addr` that enrolled last; the frames it answered."""
    out = subprocess.run(["grpcurl", "-plaintext", "-max-time", str(int(timeout)),
                          "-H", f"probe-owner-token: {STATE['owner_token']}",
                          "-import-path", str(base.REPO / "proto"), "-proto", "agent.proto",
                          "-d", json.dumps(body), addr,
                          f"probe.agent.AgentControlService/{method}"],
                         capture_output=True, text=True, timeout=timeout + 10)
    if out.returncode != 0:
        raise RuntimeError(f"{method}: {out.stderr.strip()[-800:]}")
    frames, depth, start = [], 0, 0
    for i, ch in enumerate(out.stdout):
        if ch == "{":
            depth, start = depth + 1, (i if depth == 0 else start)
        elif ch == "}":
            depth -= 1
            if depth == 0:
                frames.append(json.loads(out.stdout[start:i + 1]))
    return frames


def fleet_values(key: str, pair_id: str) -> dict[str, str]:
    """Host A's instance values for its fleet install."""
    volume = f"{base.NODES['A']}-data:{base.DATA}"
    in_network = ["docker", "run", "--rm", "--network", base.NETWORK, "-v", volume, base.IMAGE]
    return base.fleet_env("A", key, pair_id) | {
        "FLEET_PACKAGE_NAME": FLEET_PACKAGE,
        "FLEET_DB_DATA_DIR": base.DATA,
        # SIGINT is PostgreSQL's fast shutdown: clean, as a rewind needs, and it does not wait
        # for the sessions still waiting on a standby that is gone.
        "FLEET_DB_STOP": json.dumps(["docker", "stop", "--signal", "SIGINT", "-t", "60",
                                     base.NODES["A"]]),
        "FLEET_DB_START": json.dumps(["docker", "start", base.NODES["A"]]),
        # The rewind runs in a container on the databases' network, so it reaches B by its
        # container name rather than by the published port the witness knows.
        "FLEET_DB_REWIND": json.dumps(in_network + [
            "su-exec", "postgres", "pg_rewind", "--target-pgdata={data_dir}",
            f"--source-server={SOURCE_B}", "--write-recovery-conf", "--progress"]),
        "FLEET_DB_BASEBACKUP": json.dumps(in_network + [
            "sh", "-c", f"rm -rf {base.DATA}/* && su-exec postgres pg_basebackup "
                        f"-d '{SOURCE_B}' -D {base.DATA} -R -X stream --checkpoint=fast"]),
    }


def set_up_host_a(key: str, pair_id: str) -> None:
    """Registers the releases, enrolls agent A and installs fleet A on it."""
    forget_earlier_runs()
    version = time.strftime("0.%Y%m%d.%H%M%S")
    manifest = json.dumps({"schema_version": 1, "package_name": FLEET_PACKAGE,
                           "executable": "fleet-serve.exe", "peer_port": PEER_PORT,
                           "stop_grace_secs": 10}).encode()
    _, fleet_artifact = register(FLEET_PACKAGE, version, zipped({
        "probe-manifest.json": manifest,
        "fleet-serve.exe": (base.BIN / "fleet-serve.exe").read_bytes()}))
    agent_release_id, _ = register(AGENT_PACKAGE, version,
                                   zipped({"readme.txt": b"drill agent\n"}))
    base.note(f"releases registered: {FLEET_PACKAGE} {version} (artifact {fleet_artifact}) · "
              f"{AGENT_PACKAGE} (release {agent_release_id})")

    shutil.rmtree(AGENT_DATA, ignore_errors=True)
    base.launch("agent-a", base.BIN / "agent-serve.exe", agent_env())

    def ours() -> dict | None:
        try:
            found = api("POST", "/agent-discovery/scan", {
                "targets": ["127.0.0.1"], "port": DISCOVERY_PORT, "mdns": False,
                "window_ms": 1000})
        except RuntimeError:
            return None
        return next((c for c in found if c["control_port"] == int(AGENT_ADDR.split(":")[1])),
                    None)
    candidate = base.wait(ours, 30, 1)
    if not candidate:
        raise RuntimeError("Solution did not discover agent A")
    approved = api("POST", f"/agent-discovery/candidates/{candidate['agent_id']}/approve", {
        "release_id": agent_release_id, "host_name": HOST_NAME, "host_kind": "Server"})
    STATE["agent_row"] = approved["id"]
    STATE["owner_token"] = base.solution_sql(
        f"SELECT agent_owner_token FROM sw_instances WHERE id = '{approved['id']}'")
    if not STATE["owner_token"]:
        raise RuntimeError("agent A did not hand Solution an owner token")
    base.note(f"agent A approved and enrolled (row {approved['id']})")

    staged = grpc_stream("Stage", {"release_id": fleet_artifact}, 300)
    failed = [f["errorMessage"] for f in staged if f.get("errorMessage")]
    if failed:
        raise RuntimeError(f"staging fleet A: {failed[-1]}")
    installed = grpc_stream("Install", {
        "release_id": fleet_artifact, "instance_config": fleet_values(key, pair_id),
        "safety_basis": "SAFETY_BASIS_HUMAN_AT_SITE"}, 180)
    last = installed[-1] if installed else {}
    if last.get("state") != "INSTALL_COMPLETED":
        raise RuntimeError(f"installing fleet A: {json.dumps(last)}")

    row = api("POST", "/sw-instances", {
        "artifact_id": fleet_artifact, "host_name": HOST_NAME,
        "agent_instance_id": STATE["agent_row"], "source": "Manual", "state": "Running"})
    STATE["fleet_row"] = row["id"]
    # A pair names both installs or neither. Fleet B runs without an agent here, so its row
    # is on the ledger but tied to no host agent.
    row_b = api("POST", "/sw-instances", {
        "artifact_id": fleet_artifact, "host_name": "r11c-drill-host-b", "source": "Manual",
        "state": "Running"})
    ledger(f"UPDATE fleet_pairs SET main_install_id = '{row['id']}', "
           f"backup_install_id = '{row_b['id']}' WHERE id = '{pair_id}'")
    api("PUT", f"/fleet-pairs/{pair_id}/databases",
        {"main": {"url": DB_URL["A"]}, "backup": {"url": DB_URL["B"]}})
    base.note(f"fleet A installed on agent A (row {row['id']}) and named the pair's main install")


def fleet_a_pid() -> int | None:
    try:
        pids = json.loads((AGENT_DATA / "running-pids.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return pids.get(FLEET_PACKAGE)


def kill_pid(pid: int | None) -> None:
    if pid:
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass


def start_fleet(side: str, key: str, pair_id: str) -> None:
    if side == "A":
        set_up_host_a(key, pair_id)
    else:
        start_fleet_directly(side, key, pair_id)


def kill_fleet(side: str) -> None:
    """Host A stops as a whole: its agent and the fleet the agent started."""
    if side == "A":
        pid = fleet_a_pid()
        base.stop("agent-a")
        kill_pid(pid)
        base.note(f"host A stopped: agent and fleet (pid {pid})")
    else:
        kill_fleet_directly(side)


start_fleet_directly, kill_fleet_directly = base.start_fleet, base.kill_fleet
base.start_fleet, base.kill_fleet = start_fleet, kill_fleet
base.FLEET_LOG["A"] = "agent-a"


# --- the drill -----------------------------------------------------------------------------------

def seq_rows(node: str) -> list[tuple[int, str]]:
    out = base.sql(node, "SELECT seq || ' ' || tag FROM seqs ORDER BY seq")
    return [(int(s), t) for s, t in (line.split(" ", 1) for line in out.splitlines() if line)]


def write_seqs(node: str, tags: list[str]) -> None:
    for tag in tags:
        base.sql(node, f"INSERT INTO seqs(tag) VALUES ('{tag}')")


def streaming_to(node: str) -> int:
    return int(base.try_sql(node, "SELECT count(*) FROM pg_stat_replication "
                                  "WHERE state = 'streaming'") or 0)


def rejoin_event(pair_id: str) -> list[str]:
    """The pair's last rejoin: how, bytes dropped, whether fleet B acknowledged its alarm."""
    row = base.solution_sql(
        "SELECT how || ' ' || coalesce(discarded_bytes, -1) || ' ' || (notified_at IS NOT NULL) "
        f"FROM fleet_pair_events WHERE pair_id = '{pair_id}' AND kind = 'rejoin' "
        "ORDER BY id DESC LIMIT 1")
    return row.split(" ") if row else []


def run() -> None:
    base.RUN.mkdir(parents=True, exist_ok=True)
    shutil.rmtree(base.RUN / "ota-storage", ignore_errors=True)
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
    pair_id = base.solution_sql(f"SELECT id FROM fleet_pairs WHERE name = '{base.PAIR_NAME}'")
    base.check("4g the witness knows B promoted its database with the lease",
               bool(base.wait(lambda: base.solution_sql(
                   f"SELECT lease_db FROM fleet_pairs WHERE id = '{pair_id}'") == "explained",
                   15)),
               base.solution_sql("SELECT lease_db || ' timeline ' || lease_timeline "
                                 f"FROM fleet_pairs WHERE id = '{pair_id}'"))

    # 5. Host A comes back; the witness has its agent rejoin the old primary as B's standby.
    stray = base.write_in_background("A", "never-acked")
    time.sleep(1)
    base.check("5a a write on the old primary waits for a standby that is gone",
               stray.poll() is None, "still waiting")
    at = base.mark("agent-a")
    at_solution = base.mark("solution")
    base.launch("agent-a", base.BIN / "agent-serve.exe", agent_env())

    def started() -> bool:
        try:
            api("POST", f"/sw-instances/{STATE['fleet_row']}/control", {"verb": "Start"})
            return True
        except RuntimeError:
            return False
    base.check("5b Solution starts fleet A through the returned agent",
               bool(base.wait(started, 30, 1)), "control Start accepted")
    base.check("5c fleet A stands by and hears B",
               bool(base.wait(lambda: base.saw(
                   "agent-a", f"hears the active fleet on {base.HOST['B']}", at), 60)),
               "A: hears the active fleet")
    began = time.monotonic()
    judged = base.wait(lambda: base.saw("solution", "rejoining the old primary database",
                                        at_solution), 60)
    base.check("5d the witness judges A's database the old primary and has agent A rejoin it",
               bool(judged), f"{time.monotonic() - began:.1f}s after fleet A stood by")
    standby = base.wait(lambda: base.try_sql("A", "SELECT pg_is_in_recovery()") == "t", 120, 0.5)
    base.check("5e A's database is a standby again", bool(standby),
               f"{time.monotonic() - began:.1f}s after fleet A stood by")
    base.check("5f it streams from B", bool(base.wait(lambda: streaming_to("B") >= 1, 30)),
               f"{streaming_to('B')} streaming")
    event = base.wait(lambda: (e := rejoin_event(pair_id)) and e[0] != "running" and e, 60)
    how, dropped, _ = event or ["?", "?", "?"]
    base.check("5g Solution records a rewind", how == "rewind",
               f"how={how} · discarded_bytes={dropped}")
    base.check("5h the write never acknowledged was dropped",
               dropped not in ("?", "-1") and int(dropped) > 0
               and "never-acked" not in base.rows("B"),
               f"{dropped} byte(s) past the divergence · not on B")
    # Fleet B acknowledges a notice only once its loop has raised the alarm.
    alarmed = base.wait(lambda: rejoin_event(pair_id)[2:] == ["true"], 30)
    base.check("5i fleet B raised the alarm and acknowledged it", bool(alarmed),
               "notified_at set")
    others = base.solution_sql(
        f"SELECT count(*) FROM fleet_pair_events WHERE pair_id = '{pair_id}' AND kind <> 'rejoin'")
    base.check("5j nothing else was left to a person", others == "0",
               f"{others} unexplained or diverged event(s)")
    base.check("5k B makes the rejoined database synchronous",
               bool(base.wait(lambda: base.names("B") == "*", 30)),
               f"list {base.names('B')!r}")
    base.check("5l the witness hears synchronous",
               bool(base.wait(lambda: base.witness_standby(pair_id) == "synchronous", 20)),
               f"standby_db = {base.witness_standby(pair_id)}")
    stray.wait(timeout=30)

    # 6. Fleet B dies: A fails back onto its database.
    write_seqs("B", [f"q{i}" for i in range(10)])
    time.sleep(base.TTL_SECS / 5 * 2)
    at = base.mark("agent-a")
    base.stop("fleet-b")
    killed = time.monotonic()
    back = base.wait(lambda: base.saw("agent-a", "fleet: ACTIVE", at), base.TTL_SECS * 4)
    base.check("6a A takes over again", bool(back),
               f"{time.monotonic() - killed:.1f}s after the kill")
    base.check("6b A promoted its database",
               base.try_sql("A", "SELECT pg_is_in_recovery()") == "f", "A's database is primary")
    write_seqs("A", [f"r{i}" for i in range(10)])
    got = seq_rows("A")
    want = [f"p{i}" for i in range(10)] + [f"q{i}" for i in range(10)] + [
        f"r{i}" for i in range(10)]
    seqs = [s for s, _ in got]
    base.check("6c every acknowledged row, in the order written, none twice",
               [t for _, t in got] == want and seqs == sorted(set(seqs)),
               f"{len(got)}/{len(want)} · seq {seqs[0] if seqs else '-'}..{seqs[-1] if seqs else '-'}")
    have = base.rows("A")
    acked = {f"acked-{i}" for i in range(20)}
    base.check("6d the first failover's acknowledged commits are still there",
               acked <= have and "never-acked" not in have,
               f"{len(acked & have)}/{len(acked)} · never-acked absent")


def main() -> int:
    try:
        run()
    except Exception as e:  # noqa: BLE001 - a drill reports whatever stopped it
        base.check("drill", False, f"stopped: {e}")
    finally:
        pid = fleet_a_pid()
        for name in list(base.PROCS):
            base.stop(name)
        # The agent's children outlive it.
        kill_pid(pid)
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
