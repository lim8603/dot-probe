"""Runs a reference site on this machine, from the source tree to robots moving in the browser.

    python deploy/demo.py             build, start everything, print the console's address
    python deploy/demo.py --stop      stop what the last start left running

Builds the servers and the simulators, puts a generated factory site (`data/reference_seeds`)
into the Solution server, promotes it as a person would from the console, and starts the
fleet, the site's virtual robots and the order simulator on it.

Every start is a new run: the databases `probe_demo_solution` and `probe_demo_fleet`, Redis
database 1 and `storages/demo` belong to the demo alone and are emptied. The development
stack's databases are not touched, but its ports are the same, so only one of the two runs at
a time.

Everything listens on this machine only, without TLS and with development passwords.

Needs Rust (rustup), protoc, Node.js 24 or later, Docker and Python 3.11 or later.
"""

import argparse
import json
import os
import re
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUN = ROOT / "storages" / "demo"
PIDS = RUN / "pids.json"
WINDOWS = os.name == "nt"

SOLUTION_DB, FLEET_DB = "probe_demo_solution", "probe_demo_fleet"
REDIS_DB = 1
CONTAINERS = {"postgres": "probe-postgres", "timescale": "probe-timescale", "redis": "probe-redis"}
CONSOLE = "http://127.0.0.1:5173"
# Every port the programs below bind, by who binds it.
PORTS = {
    8080: "Solution", 27420: "Solution", 27421: "Solution",
    8081: "fleet", 21061: "fleet", 1883: "fleet", 8443: "fleet",
    21111: "robot-sim", 21071: "order-sim", 21081: "order-sim", 21091: "order-sim",
    5173: "console",
}
BINARIES = {
    "probe-solution-server": ["solution-serve", "solution-seed", "solution-sign-package"],
    "probe-fleet-server": ["fleet-serve"],
    "probe-robot-sim-server": ["robot-sim-serve"],
    "probe-order-sim-server": ["order-sim-serve"],
}
FEATURES = [
    "probe-solution-server/insecure-plaintext",
    "probe-fleet-server/serve", "probe-fleet-server/insecure-plaintext",
    "probe-robot-sim-server/insecure-plaintext",
    "probe-order-sim-server/serve", "probe-order-sim-server/insecure-plaintext",
    "probe-order-sim-server/dev-schedule",
]


def say(text: str):
    print(f"[demo] {text}", flush=True)


def binary(name: str) -> str:
    return str(ROOT / "target" / "release" / (name + (".exe" if WINDOWS else "")))


def run(*command, cwd=ROOT, **options):
    """Runs a command to its end and stops the demo when it fails."""
    done = subprocess.run([str(c) for c in command], cwd=cwd, **options)
    if done.returncode != 0:
        for text in (done.stdout, done.stderr):
            if text:
                print(text, file=sys.stderr)
        sys.exit(f"[demo] failed: {' '.join(str(c) for c in command)}")
    return done


def output(*command) -> str:
    return run(*command, capture_output=True, text=True, encoding="utf-8").stdout.strip()


# --- before anything starts --------------------------------------------------------------

def check_tools():
    missing = [f"  {name}: {why}" for name, why in {
        "cargo": "https://rustup.rs",
        "protoc": "the Protocol Buffers compiler, from your package manager",
        "node": "Node.js 24 or later",
        "npm": "comes with Node.js",
        "docker": "Docker Desktop, or Docker Engine with the compose plugin",
    }.items() if not shutil.which(name)]
    if missing:
        sys.exit("[demo] not found on PATH:\n" + "\n".join(missing))
    major = int(output("node", "--version").lstrip("v").split(".")[0])
    if major < 24:
        sys.exit(f"[demo] Node.js {major} is too old: 24 or later is needed")
    if subprocess.run(["docker", "info"], capture_output=True).returncode != 0:
        sys.exit("[demo] Docker does not answer: start it first")


def check_ports():
    """Refuses to start beside a program that holds one of the ports: its answers would pass
    for the demo's."""
    taken = []
    for port, owner in PORTS.items():
        with socket.socket() as probe:
            probe.settimeout(0.3)
            if probe.connect_ex(("127.0.0.1", port)) == 0:
                taken.append(f"  {port} (for {owner})")
    if taken:
        sys.exit("[demo] these ports are in use; stop what holds them "
                 "(an earlier demo: python deploy/demo.py --stop)\n" + "\n".join(taken))


def build():
    say("building the servers (the first time takes minutes)")
    command = ["cargo", "build", "--release", "--features", ",".join(FEATURES)]
    for package, names in BINARIES.items():
        command += ["-p", package]
        for name in names:
            command += ["--bin", name]
    run(*command)
    if not (ROOT / "client" / "node_modules").is_dir():
        say("installing the console's packages")
        run(shutil.which("npm"), "ci", "--no-audit", "--no-fund", cwd=ROOT / "client")


# --- data tier ---------------------------------------------------------------------------

def health(container: str) -> str:
    asked = subprocess.run(["docker", "inspect", "-f", "{{.State.Health.Status}}", container],
                           capture_output=True, text=True)
    return asked.stdout.strip()


def start_data_tier():
    # Asked first, so containers another checkout brought up are used as they are.
    wanting = [s for s, container in CONTAINERS.items() if health(container) != "healthy"]
    if wanting:
        say(f"starting {', '.join(wanting)}")
        run("docker", "compose", "-f", ROOT / "deploy" / "docker-compose.yml", "up", "-d", *wanting)
    deadline = time.monotonic() + 120
    while any(health(c) != "healthy" for c in CONTAINERS.values()):
        if time.monotonic() > deadline:
            sys.exit("[demo] the data tier is not healthy after two minutes: docker compose "
                     "-f deploy/docker-compose.yml ps")
        time.sleep(1)


def empty_databases():
    for container, admin, name in ((CONTAINERS["postgres"], "postgres", SOLUTION_DB),
                                   (CONTAINERS["timescale"], "postgres", FLEET_DB)):
        for statement in (f"DROP DATABASE IF EXISTS {name} WITH (FORCE)", f"CREATE DATABASE {name}"):
            output("docker", "exec", container, "psql", "-U", "probe", "-d", admin,
                   "-v", "ON_ERROR_STOP=1", "-qc", statement)
    output("docker", "exec", CONTAINERS["redis"], "redis-cli", "-n", REDIS_DB, "FLUSHDB")


# --- programs ----------------------------------------------------------------------------

class Programs:
    """The programs started, kept on disk so that a later `--stop` finds them."""

    def __init__(self):
        self.started: list[tuple[str, subprocess.Popen, Path]] = []

    def start(self, name: str, command: list, env: dict, cwd: Path = ROOT):
        log = RUN / f"{name}.log"
        apart = ({"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP | subprocess.CREATE_NO_WINDOW}
                 if WINDOWS else {"start_new_session": True})
        with log.open("wb") as out:
            process = subprocess.Popen([str(c) for c in command], cwd=cwd, stdin=subprocess.DEVNULL,
                                       stdout=out, stderr=subprocess.STDOUT,
                                       env=os.environ | {k: str(v) for k, v in env.items()}, **apart)
        self.started.append((name, process, log))
        PIDS.write_text(json.dumps([{"name": n, "pid": p.pid, "program": p.args[0]}
                                    for n, p, _ in self.started]), encoding="utf-8")

    def check(self):
        for name, process, log in self.started:
            if process.poll() is not None:
                tail = "\n".join(log.read_text(encoding="utf-8", errors="replace").splitlines()[-15:])
                print(tail, file=sys.stderr)
                stop()
                sys.exit(f"[demo] {name} ended (exit code {process.returncode}); its log is {log}")

    def wait_for(self, what: str, ready, seconds: int):
        deadline = time.monotonic() + seconds
        while not ready():
            self.check()
            if time.monotonic() > deadline:
                stop()
                sys.exit(f"[demo] {what} not ready after {seconds} s; the logs are in {RUN}")
            time.sleep(0.5)


def answers(url: str) -> bool:
    try:
        with urllib.request.urlopen(url, timeout=2):
            return True
    except (urllib.error.URLError, OSError):
        return False


def listens(port: int) -> bool:
    with socket.socket() as probe:
        probe.settimeout(0.5)
        return probe.connect_ex(("127.0.0.1", port)) == 0


def runs(pid: int, program: str) -> bool:
    """Whether the process `pid` runs `program`: an id is given again once its process has ended."""
    if WINDOWS:
        listed = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/FO", "CSV", "/NH"],
                                capture_output=True, text=True, errors="replace").stdout
        return listed.strip().lower().startswith(f'"{Path(program).name.lower()}"')
    # The command line, not the name: Node gives its process a name of its own.
    listed = subprocess.run(["ps", "-o", "args=", "-p", str(pid)], capture_output=True, text=True)
    return listed.stdout.startswith(program)


def stop() -> bool:
    if not PIDS.exists():
        return False
    for one in reversed(json.loads(PIDS.read_text(encoding="utf-8"))):
        pid, program = one["pid"], one["program"]
        if not runs(pid, program):
            continue
        if WINDOWS:
            subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True)
        else:
            os.killpg(pid, signal.SIGTERM)
        # Its ports are free only once it is gone.
        deadline = time.monotonic() + 15
        while runs(pid, program) and time.monotonic() < deadline:
            time.sleep(0.2)
        say(f"{one['name']} (pid {pid}) does not stop" if runs(pid, program) else f"stopped {one['name']}")
    PIDS.unlink()
    return True


# --- the site ----------------------------------------------------------------------------

def write_roster(site: Path) -> Path:
    """The virtual robots to run: the site's own, with the broker they dial and each model by
    its full path."""
    models = ROOT / "deploy" / "robot-sim"
    robots = re.sub(r'^model = "([^"]+)"$', lambda m: f"model = {json.dumps(str(models / m.group(1)))}",
                    (site / "roster.toml").read_text(encoding="utf-8"), flags=re.MULTILINE)
    roster = RUN / "roster.toml"
    roster.write_text('data_dir = "robots"\n\n[fleet]\nbrokers = ["127.0.0.1:1883"]\n\n' + robots,
                      encoding="utf-8")
    return roster


def start(site_name: str):
    if RUN.exists():
        shutil.rmtree(RUN)
    site = RUN / site_name
    site.mkdir(parents=True)
    programs = Programs()
    key = RUN / "ota-signing.key"
    output(binary("solution-sign-package"), "keygen", "--out", key)
    token = {"JWT_SECRET": secrets.token_hex(32)}

    say(f"drawing {site_name}")
    output(binary("solution-seed"), ROOT / "data" / "reference_seeds" / f"{site_name}.toml", "--out", site)

    say("starting the Solution server")
    programs.start("solution", [binary("solution-serve")], token | {
        "DATABASE_URL": f"postgresql://probe:probe@localhost:5432/{SOLUTION_DB}",
        "BIND_ADDR": "127.0.0.1:8080",
        "SOLUTION_AGENT_GRPC_ADDR": "127.0.0.1:27420",
        "SOLUTION_FLEET_GRPC_ADDR": "127.0.0.1:27421",
        "OTA_PUBLIC_KEY": output(binary("solution-sign-package"), "public", "--key", key),
        "OTA_STORAGE_ROOT": RUN / "ota",
        "MAP_STORAGE_ROOT": RUN / "maps",
        "FLEET_GRPC_URL": "http://127.0.0.1:21061",
    })
    programs.wait_for("the Solution server", lambda: answers("http://127.0.0.1:8080/health"), 60)

    say("putting the site in and promoting it")
    seed = [sys.executable, ROOT / "deploy" / "seed_reference.py", site, "--signing-key", key]
    run(*seed, "--promote")

    say("starting the fleet server")
    programs.start("fleet", [binary("fleet-serve")], token | {
        "FLEET_LEDGER_DATABASE_URL": f"postgresql://probe:probe@localhost:5433/{FLEET_DB}",
        "REDIS_URL": f"redis://localhost:6379/{REDIS_DB}",
        "REWIND_DIR": RUN / "rewind",
        "FLEET_GRPC_ADDR": "127.0.0.1:21061",
        "FLEET_HTTP_ADDR": "127.0.0.1:8081",
        "FLEET_SOLUTION_SIGNAL_ADDR": "127.0.0.1:27421",
        "FLEET_STUB_ROBOTS": 0,
        "CONDUIT_MQTT_LISTEN": "127.0.0.1:1883",
        "CONDUIT_FILES_LISTEN": "127.0.0.1:8443",
        # Virtual robots know where they are from their first word, so the minute a real one
        # is listened to before its place is believed would only hold up the start.
        "FLEET_NEW_PLACE_WAIT_S": 3,
    })
    programs.wait_for("the fleet server", lambda: listens(21061), 60)
    run(*seed, "--start")

    say("starting the virtual robots, the orders and the console")
    programs.start("robot-sim", [binary("robot-sim-serve"), "--roster", write_roster(site)],
                   token | {"RUST_LOG": "info"})
    programs.start("order-sim", [binary("order-sim-serve")], token | {
        "ORDER_SIM_HTTP_ADDR": "127.0.0.1:21071",
        "ORDER_SIM_GRPC_ADDR": "127.0.0.1:21081",
        "FLEET_GRPC_URL": "http://127.0.0.1:21061",
        "ORDER_SIM_SCHEDULE": site / "orders-transfer.json",
        "ORDER_SIM_START": "spread",
        "ORDER_SIM_RATE": 1,
        "ORDER_SIM_SEED": 42,
    })
    # Vite itself, not `npm run dev`: npm would stand between this script and the process to stop.
    programs.start("console", [shutil.which("node"), ROOT / "client" / "node_modules" / "vite" / "bin" / "vite.js",
                               "--host", "127.0.0.1", "--port", 5173, "--strictPort"],
                   {"VITE_API_PROXY_TARGET": "http://127.0.0.1:8080",
                    "VITE_FLEET_WS_URL": "ws://127.0.0.1:8081/ws"}, cwd=ROOT / "client")
    programs.wait_for("the console", lambda: answers(CONSOLE), 60)
    # A program refused by its settings ends within moments of its start.
    time.sleep(3)
    programs.check()


def main():
    sites = sorted((p.stem for p in (ROOT / "data" / "reference_seeds").glob("*.toml")),
                   key=lambda name: int(name.rsplit("-", 1)[1]))
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--site", choices=sites, default=sites[0],
                        help="the reference site, named by its number of robots (default: %(default)s)")
    parser.add_argument("--no-build", action="store_true", help="run what is already built")
    parser.add_argument("--stop", action="store_true", help="stop the demo and exit")
    args = parser.parse_args()
    if args.stop:
        if not stop():
            say("nothing to stop")
        return
    began = time.monotonic()
    check_tools()
    stop()
    check_ports()
    if not args.no_build:
        build()
    start_data_tier()
    empty_databases()
    start(args.site)
    say(f"ready after {round(time.monotonic() - began)} s")
    print(f"\n  {CONSOLE}    sign in as admin / admin\n\n"
          f"  logs   {RUN}\n  stop   python deploy/demo.py --stop\n")


if __name__ == "__main__":
    main()
