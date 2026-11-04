"""TASK-193 R8 drill: a redundant control pair on two hosts.

Host A is this Windows machine: an agent that runs fleet-serve from its
`managed.json`. Host B is the `fleet-redundancy` container of the execution tier
(`deploy/docker-compose.execution.yml`), the same pair on Linux. Both fleets run
with FLEET_HA=external on one ledger (the data tier's TimescaleDB, database
`probe_fleet_drill`), so exactly one holds the active lease.

A commercial HA product would move a virtual IP to the active node. Here a TCP
forwarder does that job: upstream (order-sim), Solution and the conduit robot all
use 127.0.0.1:21061 / :8081 / :1883, and the forwarder sends new connections to
whichever fleet's GET /status is not `standby`, dropping the old ones when that
changes.

With `--builtin` (TASK-193 R10a) there is no virtual address: both fleets run
FLEET_HA=builtin, and upstream, Solution and the robot hold both fleets' addresses
and reach whichever answers. The forwarder then only watches who is active.

Plaintext builds only (the forwarder does not terminate TLS). The drill builds them
itself first, Windows and Linux: a `cargo test --features serve` in between leaves
TLS-only binaries under the same names, and those refuse to start here.

With the data tier up and no local stack running:

    python deploy/drills/r8_redundancy.py [--builtin]

The drill starts no solution of its own: Solution (`probe_solution`) must already run
one it would hand both fleets — on the server's fleet address, with no solution using
a fleet install on this host. Otherwise the drill says so and does not start (exit 2).

Needs `grpcurl` on PATH (the agents' control surface). Logs and the report land in
storages/r8/ (gitignored).
"""

from __future__ import annotations

import asyncio
import base64
import calendar
import hashlib
import hmac
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import urllib.request
import uuid
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
RUN = REPO / "storages" / "r8"
BIN = REPO / "target" / "debug"
COMPOSE = ["docker", "compose", "-f", str(REPO / "deploy" / "docker-compose.execution.yml"),
           "--profile", "drill"]
CONTAINER = "fleet-redundancy"
DATA_NETWORK = "probe-data-tier_default"
LEDGER_CONTAINER = "probe-timescale"
LEDGER_DB = "probe_fleet_drill"
ROBOT_ID = "11111111-1111-1111-1111-111111111111"
TTL_SECS = 5
BUILTIN = "--builtin" in sys.argv
# Both fleets' published addresses, for the clients that hold the pair (--builtin).
PAIR_GRPC = "http://127.0.0.1:21161,http://127.0.0.1:21261"
PAIR_BROKERS = "127.0.0.1:1983,127.0.0.1:2083"
# The drill hook (`test-support`): while this file exists, that fleet's loop hangs.
STALL = {"A": RUN / "stall-a", "B": RUN / "fleet-redundancy" / "stall"}

# Virtual address -> (host A port, host B port as published by the container).
ROUTES = {21061: (21161, 21261), 8081: (8181, 8281), 1883: (1983, 2083)}
STATUS_PORT = {"A": 8181, "B": 8281}
AGENT_ADDR = {"A": "127.0.0.1:27412", "B": "127.0.0.1:27512"}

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


# --- tokens, status, ledger, agents ----------------------------------------------------------

def secret() -> str:
    path = REPO / "storages" / "local-stack" / "jwt.secret"
    if path.exists():
        return path.read_text().strip()
    RUN.mkdir(parents=True, exist_ok=True)
    path = RUN / "jwt.secret"
    if not path.exists():
        path.write_text(os.urandom(32).hex())
    return path.read_text().strip()


def token(key: str) -> str:
    def b64(raw: bytes) -> str:
        return base64.urlsafe_b64encode(raw).rstrip(b"=").decode()
    t = int(time.time())
    head = b64(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
    body = b64(json.dumps({"sub": str(uuid.uuid4()), "role": "Developer",
                           "token_type": "fleet_access", "iat": t, "exp": t + 3600}).encode())
    sig = hmac.new(key.encode(), f"{head}.{body}".encode(), hashlib.sha256).digest()
    return f"{head}.{body}.{b64(sig)}"


class Status:
    def __init__(self, key: str) -> None:
        self.key = key
        self.bearer = token(key)
        self.minted = time.time()

    def get(self, side: str) -> dict | None:
        if time.time() - self.minted > 1800:
            self.bearer, self.minted = token(self.key), time.time()
        req = urllib.request.Request(f"http://127.0.0.1:{STATUS_PORT[side]}/status",
                                     headers={"Authorization": f"Bearer {self.bearer}"})
        try:
            with urllib.request.urlopen(req, timeout=1) as resp:
                return json.loads(resp.read())
        except Exception:
            return None


def phase(st: dict | None) -> str | None:
    return None if st is None else st.get("phase")


def handed_over(st: dict | None) -> bool:
    """Active and handed its solution: reclaiming restored work or serving."""
    return phase(st) in ("reclaiming", "serving") and bool((st or {}).get("serving_solution"))


def sql(query: str, db: str = LEDGER_DB) -> str:
    out = subprocess.run(["docker", "exec", LEDGER_CONTAINER, "psql", "-U", "probe", "-d", db,
                          "-tAc", query], capture_output=True, text=True)
    return out.stdout.strip()


def grpc(side: str, method: str, body: dict) -> dict:
    out = subprocess.run(["grpcurl", "-plaintext", "-import-path", str(REPO / "proto"),
                          "-proto", "agent.proto", "-d", json.dumps(body), AGENT_ADDR[side],
                          f"probe.agent.AgentControlService/{method}"],
                         capture_output=True, text=True, timeout=30)
    if out.returncode != 0:
        raise RuntimeError(f"{method} on agent {side}: {out.stderr.strip()}")
    return json.loads(out.stdout or "{}")


def fleet_state(side: str) -> str:
    try:
        status = grpc(side, "GetStatus", {})
    except RuntimeError as e:
        return f"error: {e}"
    rows = [m for m in status.get("managed", []) if m.get("packageName") == "fleet"]
    return rows[0].get("state", "?") if rows else "absent"


def wait(what: str, cond, within: float, every: float = 0.2):
    deadline = time.monotonic() + within
    while time.monotonic() < deadline:
        got = cond()
        if got:
            return got
        time.sleep(every)
    note(f"timed out after {within:.0f}s waiting for {what}")
    return None


# --- virtual address ---------------------------------------------------------------------------

class VirtualAddress:
    """Sends new connections to the active fleet and drops the old ones on a switch."""

    def __init__(self, status: Status) -> None:
        self.status = status
        self.active: str | None = None
        self.both_active = 0
        self.conns: set = set()
        self.loop = asyncio.new_event_loop()

    def start(self, forward: bool = True) -> None:
        if forward:
            threading.Thread(target=self._serve, daemon=True).start()
        threading.Thread(target=self._watch, daemon=True).start()

    def _serve(self) -> None:
        asyncio.set_event_loop(self.loop)
        for port in ROUTES:
            self.loop.run_until_complete(asyncio.start_server(
                lambda r, w, p=port: self._forward(r, w, p), "127.0.0.1", port))
        self.loop.run_forever()

    async def _forward(self, reader, writer, port: int) -> None:
        side = self.active
        if side is None:
            writer.close()
            return
        target = ROUTES[port][0 if side == "A" else 1]
        try:
            up_r, up_w = await asyncio.open_connection("127.0.0.1", target)
        except OSError:
            writer.close()
            return
        conn = (writer, up_w, side)
        self.conns.add(conn)

        async def pipe(src, dst):
            try:
                while data := await src.read(65536):
                    dst.write(data)
                    await dst.drain()
            except (OSError, asyncio.CancelledError):
                pass
            finally:
                dst.close()

        await asyncio.gather(pipe(reader, up_w), pipe(up_r, writer))
        self.conns.discard(conn)

    def _drop(self, side: str) -> None:
        for down, up, s in list(self.conns):
            if s == side:
                down.close()
                up.close()

    def _watch(self) -> None:
        while True:
            phases = {s: phase(self.status.get(s)) for s in ("A", "B")}
            live = [s for s, p in phases.items() if p not in (None, "standby")]
            if len(live) > 1:
                self.both_active += 1
            new = live[0] if len(live) == 1 else (self.active if len(live) > 1 else None)
            if new != self.active:
                old, self.active = self.active, new
                note(f"virtual address: {old} -> {new} (A={phases['A']}, B={phases['B']})")
                if old is not None:
                    self.loop.call_soon_threadsafe(self._drop, old)
            time.sleep(0.2)


# --- processes ---------------------------------------------------------------------------------

PROCS: dict[str, subprocess.Popen] = {}


def launch(name: str, exe: Path, env: dict[str, str]) -> None:
    log = open(RUN / f"{name}.log", "ab")
    PROCS[name] = subprocess.Popen([str(exe)], env={**os.environ, **env}, cwd=REPO,
                                   stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                   creationflags=getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0))
    note(f"started {name} (pid {PROCS[name].pid})")


def pids_of(image: str) -> list[int]:
    out = subprocess.run(["tasklist", "/FI", f"IMAGENAME eq {image}", "/FO", "CSV", "/NH"],
                         capture_output=True, text=True).stdout
    return [int(line.split('","')[1]) for line in out.splitlines() if line.startswith('"')]


def kill(pid: int) -> None:
    subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)


def fleet_env(side: str, key: str) -> dict[str, str]:
    # No boot world: the world arrives with the solution's handover, as on site.
    common = {
        "JWT_SECRET": key,
        "FLEET_HA": "builtin" if BUILTIN else "external",
        "FLEET_LEASE_TTL_SECS": str(TTL_SECS),
        "FLEET_STUB_ROBOTS": "2",
        "CONDUIT_MQTT_ROBOTS": ROBOT_ID,
        "RUST_LOG": "info",
    }
    if side == "A":
        return common | {
            "REDIS_URL": "redis://localhost:6379",
            "FLEET_LEDGER_DATABASE_URL": f"postgresql://probe:probe@localhost:5433/{LEDGER_DB}",
            "REWIND_DIR": str(RUN / "rewind-a"),
            "FLEET_SOLUTION_SIGNAL_ADDR": "127.0.0.1:27421",
            "FLEET_GRPC_ADDR": "127.0.0.1:21161",
            "FLEET_HTTP_ADDR": "127.0.0.1:8181",
            "CONDUIT_MQTT_LISTEN": "127.0.0.1:1983",
            "FLEET_TEST_STALL_FILE": str(STALL["A"]),
        }
    return common | {
        "REDIS_URL": "redis://probe-redis:6379",
        "FLEET_LEDGER_DATABASE_URL": f"postgresql://probe:probe@probe-timescale:5432/{LEDGER_DB}",
        "REWIND_DIR": "/drill/rewind",
        "FLEET_SOLUTION_SIGNAL_ADDR": "host.docker.internal:27421",
        "FLEET_GRPC_ADDR": "0.0.0.0:21061",
        "FLEET_HTTP_ADDR": "0.0.0.0:8081",
        "CONDUIT_MQTT_LISTEN": "0.0.0.0:1883",
        "FLEET_TEST_STALL_FILE": "/drill/stall",
    }


def write_managed(dir_: Path, executable: str, env: dict[str, str]) -> None:
    dir_.mkdir(parents=True, exist_ok=True)
    (dir_ / "managed.json").write_text(json.dumps([{
        "package_name": "fleet",
        "version": "0.1.0",
        "executable": executable,
        "args": [],
        "env": env,
        "working_dir": None,
        "peer_port": 21062,
        "peer_host": "127.0.0.1",
        "peer_url": None,
        "stop_grace_secs": 25,
        "restart": "on_failure",
        "respawn_exit_codes": [3],
    }], indent=2))


def ota_public_key() -> str:
    key = REPO / "storages" / "local-stack" / "ota-signing.key"
    sign = BIN / "solution-sign-package.exe"
    if not key.exists():
        key.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([str(sign), "keygen", "--out", str(key)], check=True, capture_output=True)
    return subprocess.run([str(sign), "public", "--key", str(key)], check=True,
                          capture_output=True, text=True).stdout.strip()


def teardown() -> None:
    for name, proc in PROCS.items():
        if proc.poll() is None:
            kill(proc.pid)
    for pid in pids_of("fleet-serve.exe"):
        kill(pid)
    subprocess.run(COMPOSE + ["down"], capture_output=True)
    subprocess.run(["docker", "unpause", LEDGER_CONTAINER], capture_output=True)


AGENT_A_ENV = {
    "PROBE_AGENT_DATA_DIR": str(RUN / "agent-a"),
    "PROBE_AGENT_CONTROL_ADDR": "127.0.0.1:27412",
    "PROBE_AGENT_REPORT_URL": "http://127.0.0.1:27420",
    "RUST_LOG": "info",
}


def launch_agent_a() -> None:
    launch("agent-a", BIN / "agent-serve.exe", AGENT_A_ENV)


def restart_agent_a() -> None:
    """Ends agent A alone; the fleet it started keeps running."""
    PROCS["agent-a"].kill()
    PROCS["agent-a"].wait()
    note("agent A ended (its fleet keeps running)")
    launch_agent_a()


def container_log(since: float | None = None) -> str:
    cmd = ["docker", "logs", "--timestamps"]
    if since is not None:
        cmd += ["--since", f"{since:.3f}"]
    out = subprocess.run(cmd + [CONTAINER], capture_output=True, text=True,
                         encoding="utf-8", errors="replace")
    return re.sub(r"\x1b\[[0-9;]*m", "", out.stdout + out.stderr)


def stamp(log: str, text: str) -> float | None:
    """Unix time of the first line holding `text`, from docker's own timestamp."""
    for line in log.splitlines():
        if text in line:
            iso = line.split(" ", 1)[0]
            whole, _, frac = iso.rstrip("Z").partition(".")
            t = calendar.timegm(time.strptime(whole, "%Y-%m-%dT%H:%M:%S"))
            return t + float(f"0.{frac or 0}")
    return None


def ledger_lease() -> str:
    return sql("SELECT host || ' gen ' || generation || CASE WHEN expires_at <= now() "
               "THEN ' (lapsed)' ELSE '' END FROM ledger.fleet_lease")


# --- the drill ---------------------------------------------------------------------------------

BUILDS = [
    ["cargo", "build", "-p", "probe-fleet-server", "--features",
     "probe-fleet-server/serve,probe-fleet-server/insecure-plaintext,"
     "probe-fleet-server/test-support", "--bin", "fleet-serve",
     "-p", "probe-solution-server", "--features", "probe-solution-server/insecure-plaintext",
     "--bin", "solution-serve", "--bin", "solution-sign-package",
     "-p", "probe-agent-server", "--features",
     "probe-agent-server/serve,probe-agent-server/insecure-plaintext", "--bin", "agent-serve"],
    ["cargo", "build", "-p", "probe-order-sim-server", "--features",
     "serve,insecure-plaintext,dev-schedule", "--bin", "order-sim-serve"],
    ["cargo", "build", "-p", "probe-fleet-interface-conduit", "--bin", "conduit-robot"],
    ["docker", "compose", "-f", str(REPO / "deploy" / "docker-compose.execution.yml"), "run",
     "--rm", "linux-build", "cargo", "build", "--locked", "-p", "probe-fleet-server",
     "--features", "probe-fleet-server/serve,probe-fleet-server/insecure-plaintext,"
     "probe-fleet-server/test-support", "--bin", "fleet-serve", "-p", "probe-agent-server", "--features",
     "probe-agent-server/serve,probe-agent-server/insecure-plaintext", "--bin", "agent-serve"],
]


def build() -> None:
    for cmd in BUILDS:
        done = subprocess.run(cmd, cwd=REPO, capture_output=True, text=True,
                              encoding="utf-8", errors="replace")
        if done.returncode != 0:
            raise RuntimeError(f"build failed: {' '.join(cmd[:4])}: {done.stderr[-2000:]}")
    note("plaintext binaries built (Windows and Linux)")


def setup(key: str) -> None:
    teardown()
    build()
    for leftover in ("agent-a", "fleet-redundancy", "rewind-a"):
        shutil.rmtree(RUN / leftover, ignore_errors=True)
    STALL["A"].unlink(missing_ok=True)
    RUN.mkdir(parents=True, exist_ok=True)
    for log in RUN.glob("*.log"):
        log.unlink()
    sql(f"DROP DATABASE IF EXISTS {LEDGER_DB} WITH (FORCE)", db="postgres")
    sql(f"CREATE DATABASE {LEDGER_DB}", db="postgres")
    note(f"ledger database {LEDGER_DB} created fresh")

    write_managed(RUN / "agent-a", str(BIN / "fleet-serve.exe"), fleet_env("A", key))
    write_managed(RUN / "fleet-redundancy" / "agent", "/target/debug/fleet-serve",
                  fleet_env("B", key))

    launch("solution", BIN / "solution-serve.exe", {
        "DATABASE_URL": "postgresql://probe:probe@localhost:5432/probe_solution",
        "OTA_PUBLIC_KEY": ota_public_key(),
        "OTA_STORAGE_ROOT": str(RUN / "ota-storage"),
        "JWT_SECRET": key,
        "FLEET_GRPC_URL": PAIR_GRPC if BUILTIN else "http://127.0.0.1:21061",
    })
    launch_agent_a()
    subprocess.run(COMPOSE + ["up", "-d", CONTAINER], check=True, capture_output=True)
    note("container fleet-redundancy up (agent B)")
    wait("both agents", lambda: all(fleet_state(s) != "absent" and not fleet_state(s)
                                    .startswith("error") for s in "AB"), 60, 1)


def run() -> None:
    key = secret()
    status = Status(key)
    setup(key)

    # 1. A first, so it takes the lease; then B stands by.
    grpc("A", "Control", {"packageName": "fleet", "verb": "CONTROL_START"})
    check("1a A takes the lease",
          bool(wait("A active", lambda: phase(status.get("A")) not in (None, "standby"), 60)),
          f"A phase {phase(status.get('A'))} · lease {ledger_lease()}")
    grpc("B", "Control", {"packageName": "fleet", "verb": "CONTROL_START"})
    check("1b B stands by",
          bool(wait("B standby", lambda: phase(status.get("B")) == "standby", 60)),
          f"B phase {phase(status.get('B'))}")

    vip = VirtualAddress(status)
    vip.start(forward=not BUILTIN)
    wait("virtual address on A", lambda: vip.active == "A", 10)
    brokers = ({"CONDUIT_BROKER_ADDRS": PAIR_BROKERS} if BUILTIN else
               {"CONDUIT_BROKER_HOST": "127.0.0.1", "CONDUIT_BROKER_PORT": "1883"})
    launch("conduit-robot", BIN / "conduit-robot.exe", {
        "CONDUIT_ROBOT_ID": ROBOT_ID, "CONDUIT_ROBOT_START_X": "14",
        "CONDUIT_ROBOT_START_Y": "30"} | brokers)
    launch("order-sim", BIN / "order-sim-serve.exe", {
        "JWT_SECRET": key,
        "FLEET_GRPC_URL": PAIR_GRPC if BUILTIN else "http://127.0.0.1:21061",
        "ORDER_SIM_RATE": "10", "ORDER_SIM_SEED": "42",
        "ORDER_SIM_SCHEDULE": str(REPO / "deploy" / "examples" / "demo-order-schedule.json")})
    check("1d A serves after the handover",
          bool(wait("A handed over", lambda: handed_over(status.get("A")), 60)),
          f"A {status.get('A')}")
    time.sleep(20)
    before = sql("SELECT count(*) FROM ledger.orders")
    note(f"orders in the ledger before the kill: {before}")

    # 3-i. The fleet process on A dies (a software fault, the commonest): its agent
    #      starts it again at once, and whichever standby reaches the lapsed lease
    #      first becomes active — A's own restart or B.
    pid_a = pids_of("fleet-serve.exe")
    check("3a one fleet process on A", len(pid_a) == 1, f"pids {pid_a}")
    killed = time.monotonic()
    kill(pid_a[0])
    note(f"killed fleet A (pid {pid_a[0]})")
    took = wait("an active fleet", lambda: next((s for s in "AB" if phase(status.get(s))
                                                 not in (None, "standby")), None), 30, 0.1)
    check("3b a fleet is active again within the lease", bool(took)
          and time.monotonic() - killed < TTL_SECS + 3,
          f"{took} after {time.monotonic() - killed:.1f}s · lease {ledger_lease()}")

    # 3-ii. Host A fails outright (agent and fleet gone): B must take over.
    if took == "A":
        wait("A handed over", lambda: handed_over(status.get("A")), 60)
        PROCS["agent-a"].kill()
        for pid in pids_of("fleet-serve.exe"):
            kill(pid)
        killed = time.monotonic()
        note("host A down: agent A and fleet A killed")
        took = wait("B active", lambda: phase(status.get("B")) not in (None, "standby"), 30, 0.1)
        check("3b' B promoted within the lease", bool(took)
              and time.monotonic() - killed < TTL_SECS + 3,
              f"{time.monotonic() - killed:.1f}s · lease {ledger_lease()}")
        launch_agent_a()
        wait("agent A", lambda: not fleet_state("A").startswith("error"), 30, 1)
        grpc("A", "Control", {"packageName": "fleet", "verb": "CONTROL_START"})
        note("host A back: agent A started, fleet A started")
    check("3c the new active fleet took the handover",
          bool(wait("B handed over", lambda: handed_over(status.get("B")), 60)),
          f"B serving_solution {(status.get('B') or {}).get('serving_solution')}")
    check("3d A came back as the standby",
          bool(wait("A standby", lambda: phase(status.get("A")) == "standby", 30)),
          f"agent A: {fleet_state('A')}")

    # 2. Restart agent A while its fleet stands by: without its handle the agent asks
    #    `Alive`, and a standby that did not answer would read as unresponsive.
    restart_agent_a()
    check("2 a restarted agent finds its standby fleet running",
          bool(wait("agent A sees Running", lambda: fleet_state("A") == "SOFTWARE_RUNNING", 20, 1)),
          f"A phase {phase(status.get('A'))} · agent A: {fleet_state('A')}")
    # Give the fleet back to the agent, so it restarts it in the steps below.
    for pid in pids_of("fleet-serve.exe"):
        kill(pid)
    grpc("A", "Control", {"packageName": "fleet", "verb": "CONTROL_START"})
    wait("A standby again", lambda: phase(status.get("A")) == "standby", 30)
    blog = container_log()
    check("3e host-switch alarm on B", "The fleet moved from host" in blog,
          next((line for line in blog.splitlines() if "The fleet moved from host" in line), "-"))
    # Raised once B serves, when the orders no robot reclaimed are known (H6).
    check("3e' failover alarm on B", "The active fleet moved from host" in blog,
          next((line for line in blog.splitlines()
                if "The active fleet moved from host" in line), "-"))
    # B opens its broker only once active, so a robot connection there came after
    # the switch — over the virtual address, or with --builtin from the robot's list.
    check("3f the robot reached B", f'client_id="robot-{ROBOT_ID}"' in blog,
          "robot session on B's embedded broker")

    # 4. Orders: nothing the upstream placed is lost across the switch.
    time.sleep(20)
    reconcile(status, "4")

    # 5. Cut B (active) off its ledger: it stops before the lease lapses, its agent
    #    starts it again as the standby, and A takes over.
    # Docker Desktop also stops forwarding the published ports while the network is
    # gone, so B is watched through its log, not its status.
    cut = time.time()
    subprocess.run(["docker", "network", "disconnect", DATA_NETWORK, CONTAINER], check=True)
    note("B disconnected from the data tier")
    lost = wait("B to give up the lease", lambda: stamp(container_log(since=cut),
                                                        "LOST THE ACTIVE LEASE"), 15, 0.5)
    check("5a B stopped driving before its lease could lapse",
          bool(lost) and lost - cut < TTL_SECS, f"{(lost or 0) - cut:.1f}s after the cut")
    check("5b A promoted", bool(wait("A active", lambda: handed_over(status.get("A")), 60)),
          f"lease {ledger_lease()}")
    back = wait("B back as the standby", lambda: all(
        text in container_log(since=cut) for text in
        ("restarting, not counted", "fleet: STANDBY")), 30, 1)
    check("5c agent B started B again as the standby, uncounted", bool(back),
          "agent: restarting, not counted · fleet: STANDBY")

    # 6. Reconnect: B stays the standby (no automatic return).
    subprocess.run(["docker", "network", "connect", DATA_NETWORK, CONTAINER], check=True)
    time.sleep(TTL_SECS * 3)
    check("6 B stays the standby after the ledger returns", phase(status.get("B")) == "standby",
          f"A {phase(status.get('A'))} · B {phase(status.get('B'))}")

    # 7. Flap the ledger: every pause costs the holder its lease; nobody ends in a crash loop.
    for i in range(5):
        subprocess.run(["docker", "pause", LEDGER_CONTAINER], check=True, capture_output=True)
        time.sleep(TTL_SECS + 1)
        subprocess.run(["docker", "unpause", LEDGER_CONTAINER], check=True, capture_output=True)
        wait("an active fleet", lambda: vip.active is not None, 60)
        note(f"flap {i + 1}: active {vip.active} · lease {ledger_lease()}")
        time.sleep(4)
    states = {s: fleet_state(s) for s in "AB"}
    respawns = {"A": (RUN / "agent-a.log").read_text(errors="replace")
                .count("restarting, not counted"),
                "B": container_log().count("restarting, not counted")}
    check("7 no crash loop after five ledger outages",
          "SOFTWARE_CRASH_LOOP" not in states.values() and vip.active is not None,
          f"agents {states} · uncounted restarts {respawns} · active {vip.active}")
    reconcile(status, "7b")

    stall_loop(status, vip)

    check("both active never seen", vip.both_active == 0,
          f"{vip.both_active} status polls saw two active fleets")


def fleet_log(side: str) -> str:
    if side == "B":
        return container_log()
    return re.sub(r"\x1b\[[0-9;]*m", "", (RUN / "agent-a.log").read_text(errors="replace"))


def stall_loop(status: Status, vip: VirtualAddress) -> None:
    """8. The active fleet's loop hangs while its process lives on (R10a): it stops
    renewing within half a lease, exits with code 4, which its agent counts as a
    fault, and the other fleet takes over."""
    side = vip.active
    if side is None:
        check("8 an active fleet to stall", False, "none active")
        return
    other = "B" if side == "A" else "A"
    stalls = fleet_log(side).count("(LoopStalled)")
    faults = fleet_log(side).count("died on its own")
    STALL[side].touch()
    hung = time.monotonic()
    note(f"fleet {side}'s loop told to hang")
    gave_up = wait(f"fleet {side} to give up", lambda: fleet_log(side).count("(LoopStalled)")
                   > stalls, 20, 0.2)
    elapsed = time.monotonic() - hung
    STALL[side].unlink(missing_ok=True)
    check("8a the hung fleet gave its lease up", bool(gave_up) and elapsed < TTL_SECS,
          f"{elapsed:.1f}s after the hang (half a lease = {TTL_SECS / 2:.1f}s + a renewal)")
    took = wait(f"{other} active", lambda: handed_over(status.get(other)), 60, 0.2)
    check("8b the other fleet took over", bool(took),
          f"{other} after {time.monotonic() - hung:.1f}s · lease {ledger_lease()}")
    check("8c its agent counted the exit as a fault",
          bool(wait("a counted restart", lambda: fleet_log(side).count("died on its own")
                    > faults, 15, 0.5)), f"agent {side}: {fleet_state(side)}")
    check("8d the hung fleet came back as the standby",
          bool(wait(f"{side} standby", lambda: phase(status.get(side)) == "standby", 30)),
          f"{side} phase {phase(status.get(side))}")
    time.sleep(20)
    reconcile(status, "8e")


def reconcile(status: Status, step: str) -> None:
    sim = None
    req = urllib.request.Request("http://127.0.0.1:21071/state",
                                 headers={"Authorization": f"Bearer {status.bearer}"})
    try:
        with urllib.request.urlopen(req, timeout=2) as resp:
            sim = json.loads(resp.read())
    except Exception as e:
        check(f"{step} order-sim state", False, str(e))
        return
    tally = sim["tally"]
    ledger_total = int(sql("SELECT count(*) FROM ledger.orders") or 0)
    check(f"{step}a no order forgotten", tally["orphaned"] == 0, f"tally {tally}")
    check(f"{step}b every accepted order is in the ledger", tally["accepted"] <= ledger_total,
          f"accepted {tally['accepted']} · ledger {ledger_total}")
    ended = ("completed", "partially_completed", "failed", "deadline_exceeded", "rejected",
             "cancelled")

    def agree():
        t = sim_state(status)
        done = int(sql("SELECT count(*) FROM ledger.orders WHERE finished_at IS NOT NULL") or 0)
        return t is not None and sum(t[k] for k in ended) == done and (t, done)

    got = wait("order-sim and the ledger to agree on ended orders", agree, 30, 1)
    check(f"{step}c ended orders agree", bool(got),
          f"order-sim {got[0] if got else '-'} · ledger ended {got[1] if got else '-'}")


def sim_state(status: Status) -> dict | None:
    req = urllib.request.Request("http://127.0.0.1:21071/state",
                                 headers={"Authorization": f"Bearer {status.bearer}"})
    try:
        with urllib.request.urlopen(req, timeout=2) as resp:
            return json.loads(resp.read())["tally"]
    except Exception:
        return None


SOLUTION_CONTAINER = "probe-postgres"
SOLUTION_DB = "probe_solution"


def handover_blockers() -> list[str]:
    """Why Solution would hand a drill fleet nothing, by the rule it answers a
    booted fleet with (servers/solution/src/fleet_handover.rs): the fleets here
    name no install, so a host where some solution chose a fleet install gets only
    such a solution, and one more than one install is used on is refused as
    ambiguous; a host with none gets a solution that chose no install. The drill
    starts no solution of its own: one has to be running."""
    def ask(query: str) -> str:
        out = subprocess.run(["docker", "exec", SOLUTION_CONTAINER, "psql", "-U", "probe",
                              "-d", SOLUTION_DB, "-tAc", query], capture_output=True, text=True)
        return out.stdout.strip()

    blockers = []
    hosts = {"A": os.environ.get("COMPUTERNAME", ""), "B": CONTAINER}
    for side, host in hosts.items():
        on_host = ("SELECT 1 FROM solutions o JOIN sw_instances i "
                   "ON i.id IN (o.fleet_sw_instance_id, o.fleet_backup_sw_instance_id) "
                   f"WHERE lower(i.host_name) = lower('{host}')")
        installs = ask("SELECT count(DISTINCT i.id) FROM solutions s JOIN sw_instances i "
                       "ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id) "
                       f"WHERE s.lifecycle <> 'retired' AND lower(i.host_name) = lower('{host}')")
        if installs and int(installs) > 1:
            blockers.append(f"{side} ({host}): {installs} fleet installs on this host are in use "
                            "by solutions — a fleet naming no install is refused as ambiguous")
            continue
        candidates = (f"EXISTS (SELECT 1 FROM sw_instances i WHERE i.id IN "
                      f"(s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id) "
                      f"AND lower(i.host_name) = lower('{host}'))"
                      if ask(f"SELECT EXISTS ({on_host})") == "t"
                      else "s.fleet_sw_instance_id IS NULL")
        running = ask(f"SELECT s.name FROM solutions s WHERE s.state LIKE 'Running%' "
                      f"AND {candidates} ORDER BY s.updated_at DESC LIMIT 1")
        if not running:
            blockers.append(f"{side} ({host}): no running solution would be handed to it "
                            f"({'one with a fleet install on this host' if 'EXISTS' in candidates else 'one that chose no fleet install'})")
    return blockers


def main() -> int:
    blockers = handover_blockers()
    if blockers:
        print("R8 drill not started — Solution would hand the fleets nothing:")
        for line in blockers:
            print(f"  {line}")
        print("Run a solution on the server's fleet address (no fleet install chosen) in "
              f"{SOLUTION_DB}, with no solution using a fleet install on this host.")
        return 2
    try:
        run()
    except Exception as e:
        check("drill", False, f"aborted: {e!r}")
    finally:
        keep = "--keep" in sys.argv
        if not keep:
            teardown()
        report = RUN / "drill-report.md"
        title = "R8 drill (FLEET_HA=builtin, R10a)" if BUILTIN else "R8 drill"
        report.write_text(f"# {title}\n\n" + "\n".join(
            f"- {'PASS' if ok else 'FAIL'} {step}: {detail}" for step, ok, detail in RESULTS)
            + "\n\n## Timeline\n\n```\n" + "\n".join(EVENTS) + "\n```\n", encoding="utf-8")
        print(f"report: {report}")
    return 0 if RESULTS and all(ok for _, ok, _ in RESULTS) else 1


if __name__ == "__main__":
    sys.exit(main())
