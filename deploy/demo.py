"""Runs a reference site on this machine, from the source tree to robots moving in the browser.

    python deploy/demo.py             build, start everything, print the console's address
    python deploy/demo.py --stop      stop what the last start left running

Builds the servers and the simulators, puts a generated factory site (`data/reference_seeds`)
into the Solution server, promotes it as a person would from the console, and starts the
fleet, the site's virtual robots and the order simulator on it.

Every start is a new run. The databases are containers of the demo's own
(`docker-compose.demo.yml`), named after this checkout, and go with each stop; the logs in
`storages/demo` stay until the next start. The development stack's containers are not touched,
but its servers use the same ports, so only one of the two runs at a time.

Everything listens on this machine only, without TLS; the databases take a password made up at
each start.

Needs Rust (rustup), protoc, Node.js 24 or later, Docker and Python 3.11 or later.
"""

import argparse
import ctypes
import hashlib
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

# The data tier's own project, one per checkout: what is taken down is what this checkout put up.
COMPOSE = ["docker", "compose", "-f", ROOT / "deploy" / "docker-compose.demo.yml",
           "-p", f"probe-demo-{hashlib.sha256(str(ROOT).encode()).hexdigest()[:8]}"]
CONSOLE = "http://127.0.0.1:5173"
# Every port the demo binds, by who binds it. The data tier's are the compose file's.
PORTS = {
    8080: "Solution", 27420: "Solution", 27421: "Solution",
    8081: "fleet", 21061: "fleet", 1883: "fleet", 8443: "fleet",
    21111: "robot-sim", 21071: "order-sim", 21081: "order-sim", 21091: "order-sim",
    5173: "console",
    25432: "PostgreSQL", 25433: "TimescaleDB", 26379: "Redis",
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
    # Named, as the environment or cargo's own settings may put builds elsewhere.
    command = ["cargo", "build", "--release", "--target-dir", ROOT / "target", "--features", ",".join(FEATURES)]
    for package, names in BINARIES.items():
        command += ["-p", package]
        for name in names:
            command += ["--bin", name]
    run(*command)
    if not (ROOT / "client" / "node_modules").is_dir():
        say("installing the console's packages")
        run(shutil.which("npm"), "ci", "--no-audit", "--no-fund", cwd=ROOT / "client")


# --- data tier ---------------------------------------------------------------------------

def start_data_tier() -> str:
    """Starts the databases, emptied by the stop before; their password."""
    say("starting the databases")
    password = secrets.token_hex(16)
    run(*COMPOSE, "up", "--detach", "--wait", "--wait-timeout", 180,
        env=os.environ | {"DEMO_PASSWORD": password})
    return password


def stop_data_tier() -> bool:
    """Removes the demo's containers with their data; whether there were any."""
    if not shutil.which("docker"):
        return False
    # A question that fails ends the script: no answer is not that nothing is there.
    if not output(*COMPOSE, "ps", "--all", "--quiet"):
        return False
    run(*COMPOSE, "down", "--volumes", capture_output=True, text=True, encoding="utf-8")
    say("removed the databases")
    return True


# --- programs ----------------------------------------------------------------------------

class Programs:
    """The programs started, kept on disk so that a later `--stop` finds them."""

    def __init__(self):
        self.started: list[tuple[str, subprocess.Popen, Path]] = []
        self.kept: list[dict] = []

    def start(self, name: str, command: list, env: dict, cwd: Path = ROOT):
        log = RUN / f"{name}.log"
        apart = ({"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP | subprocess.CREATE_NO_WINDOW}
                 if WINDOWS else {"start_new_session": True})
        with log.open("wb") as out:
            process = subprocess.Popen([str(c) for c in command], cwd=cwd, stdin=subprocess.DEVNULL,
                                       stdout=out, stderr=subprocess.STDOUT,
                                       env=os.environ | {k: str(v) for k, v in env.items()}, **apart)
        self.started.append((name, process, log))
        self.kept.append({"name": name, "pid": process.pid, "began": began(process.pid)})
        keep(self.kept)

    def check(self):
        for name, process, log in self.started:
            if process.poll() is not None:
                tail = "\n".join(log.read_text(encoding="utf-8", errors="replace").splitlines()[-15:])
                print(tail, file=sys.stderr)
                sys.exit(f"[demo] {name} ended (exit code {process.returncode}); its log is {log}")

    def wait_for(self, what: str, ready, seconds: int):
        deadline = time.monotonic() + seconds
        while not ready():
            self.check()
            if time.monotonic() > deadline:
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


def began(pid: int) -> str | None:
    """When the process `pid` started, which tells it from a later one given the same id; `None`
    when it has ended."""
    if WINDOWS:
        return began_on_windows(pid)
    stat = Path(f"/proc/{pid}/stat")
    if Path("/proc/self/stat").exists():
        try:
            # What follows the program's name, which may hold spaces: the state, and as the
            # twentieth the start in clock ticks since boot.
            fields = stat.read_text(encoding="utf-8", errors="replace").rpartition(")")[2].split()
            boot = Path("/proc/sys/kernel/random/boot_id").read_text(encoding="utf-8").strip()
        except OSError:
            return None
        return None if fields[0] in "ZX" else f"{boot} {fields[19]}"
    # Written in the reader's language and time zone, either of which may change meanwhile.
    listed = subprocess.run(["ps", "-o", "stat=,lstart=", "-p", str(pid)], capture_output=True,
                            text=True, env=os.environ | {"LC_ALL": "C", "TZ": "UTC"}).stdout.split()
    return None if not listed or listed[0].startswith("Z") else " ".join(listed[1:])


def began_on_windows(pid: int) -> str | None:
    from ctypes import wintypes

    query_limited_information, synchronize, signaled = 0x1000, 0x100000, 0
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
    kernel.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    process = kernel.OpenProcess(query_limited_information | synchronize, False, pid)
    if not process:
        return None
    try:
        # An ended process keeps its id while anyone, this script included, holds a handle to it.
        if kernel.WaitForSingleObject(process, 0) == signaled:
            return None
        times = [wintypes.FILETIME() for _ in range(4)]
        if not kernel.GetProcessTimes(process, *(ctypes.byref(t) for t in times)):
            return None
        return str(times[0].dwHighDateTime << 32 | times[0].dwLowDateTime)
    finally:
        kernel.CloseHandle(process)


def end(pid: int):
    if WINDOWS:
        subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True)
    else:
        os.killpg(pid, signal.SIGTERM)


def keep(records: list[dict]):
    """Writes down which programs run, whole or not at all."""
    beside = PIDS.with_suffix(".new")
    beside.write_text(json.dumps(records), encoding="utf-8")
    beside.replace(PIDS)


def stop_programs() -> bool:
    """Stops the programs on record that still run; whether there was a record. One that does not
    stop stays on it, and ends this script."""
    if not PIDS.exists():
        return False
    try:
        records = json.loads(PIDS.read_text(encoding="utf-8"))
    except ValueError:
        records = []
        say(f"{PIDS} cannot be read: a program that still holds a port has to be ended by hand")
    left = []
    for one in reversed(records):
        def runs(one=one) -> bool:
            # One recorded without its start cannot be told from a later one with its id.
            return one.get("began") is not None and began(one["pid"]) == one["began"]
        if not runs():
            continue
        end(one["pid"])
        # Its ports are free only once it is gone.
        deadline = time.monotonic() + 15
        while runs() and time.monotonic() < deadline:
            time.sleep(0.2)
        if runs():
            left.insert(0, one)
        else:
            say(f"stopped {one['name']}")
    if left:
        keep(left)
        sys.exit("[demo] still running: " + ", ".join(f"{o['name']} (pid {o['pid']})" for o in left)
                 + "; end them, then run --stop again")
    PIDS.unlink()
    return True


def stop() -> bool:
    """Takes the last run down; whether there was anything of it."""
    programs = stop_programs()
    return stop_data_tier() or programs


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


def start(site_name: str, password: str):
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
        "DATABASE_URL": f"postgresql://probe:{password}@127.0.0.1:25432/probe_demo_solution",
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
        "FLEET_LEDGER_DATABASE_URL": f"postgresql://probe:{password}@127.0.0.1:25433/probe_demo_fleet",
        "REDIS_URL": f"redis://:{password}@127.0.0.1:26379",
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
    started = time.monotonic()
    check_tools()
    stop()
    check_ports()
    if not args.no_build:
        build()
    try:
        start(args.site, start_data_tier())
    except BaseException as why:
        say("the start did not come through: taking down what it had started")
        try:
            stop()
        except SystemExit as also:
            print(also, file=sys.stderr)
        raise why
    say(f"ready after {round(time.monotonic() - started)} s")
    print(f"\n  {CONSOLE}    sign in as admin / admin\n\n"
          f"  logs   {RUN}\n  stop   python deploy/demo.py --stop\n")


if __name__ == "__main__":
    main()
