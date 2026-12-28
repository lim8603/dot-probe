"""Checks the dev host is ready for a drill on the dev stack, and says how to fix what is not.

A drill on run-local-stack.ps1 needs more than the stack: the data tier up with
its caps, the stack's ports free, the solution the drill's cells live in running
as the one the fleet is handed, a stack already up running its robots under
the ids Solution has for them, and no orders or held missions left from an
earlier run to hold its robots. Each was a stop on the way to a drill (TASK-206
S6, Pulse #522): Redis down, four fleet installs on one host so the fleet named
none and was refused, a solution left Stopping by a fleet that was not there to
let it go, and orders of an earlier run held across a restart.

The check reads only: it starts, stops and settles nothing. Each line is ok, a
warning (!) or a stop (x), with the command or call that fixes it. Exit 1 when a
stop stands.

  python deploy/drills/drill_preflight.py
  python deploy/drills/drill_preflight.py --solution dev-robot-cells --models boot-normal.toml,boot-slow-device.toml
"""

import argparse
import socket
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DATA_TIER = ("probe-postgres", "probe-redis", "probe-timescale")
REDIS_CAP = 3 * 1024**3
STACK_PORTS = {8080: "Solution", 8081: "fleet HTTP", 1883: "MQTT broker", 21061: "fleet gRPC", 5173: "vite"}
FLEET_HTTP = "http://127.0.0.1:8081"
# The dev robots, in the order run-local-stack.ps1 records their ids in stack.robots.
SERIALS = ("CONDUIT-01", "CONDUIT-02")
STACK_ROBOTS = REPO / "storages" / "local-stack" / "stack.robots"


class Report:
    def __init__(self):
        self.stops = 0
        self.warnings = 0

    def ok(self, what: str) -> None:
        print(f"  ok  {what}")

    def warn(self, what: str, fix: str) -> None:
        self.warnings += 1
        print(f"  !   {what}\n        → {fix}")

    def stop(self, what: str, fix: str) -> None:
        self.stops += 1
        print(f"  x   {what}\n        → {fix}")


def run(*args: str) -> str | None:
    """A command's output, None when it fails or is not there."""
    try:
        out = subprocess.run(list(args), capture_output=True, text=True, encoding="utf-8", errors="replace")
    except OSError:
        return None
    return out.stdout if out.returncode == 0 else None


def sql(container: str, db: str, query: str) -> list[list[str]] | None:
    out = run("docker", "exec", container, "psql", "-U", "probe", "-d", db, "-AtF", "|", "-c", query)
    return None if out is None else [line.split("|") for line in out.splitlines() if line]


def env_file() -> Path | None:
    """The deploy/.env that sets the data tier's caps: this checkout's, else the main checkout's."""
    own = REPO / "deploy" / ".env"
    if own.exists():
        return own
    listed = run("git", "-C", str(REPO), "worktree", "list", "--porcelain") or ""
    for line in listed.splitlines():
        if line.startswith("worktree "):
            main = Path(line.split(" ", 1)[1]) / "deploy" / ".env"
            return main if main.exists() else None
    return None


def compose_up(services: str) -> str:
    env = env_file()
    if env is None:
        return f"docker compose -f deploy/docker-compose.yml up -d {services} (no deploy/.env: the caps fall back to the defaults)"
    return f"docker compose -f {env.parent / 'docker-compose.yml'} --env-file {env} up -d {services}"


def data_tier(report: Report) -> bool:
    out = run("docker", "ps", "-a", "--format", "{{.Names}}|{{.Status}}")
    if out is None:
        report.stop("docker does not answer", "start Docker Desktop")
        return False
    status = dict(line.split("|", 1) for line in out.splitlines() if "|" in line)
    down = [name for name in DATA_TIER if not status.get(name, "").startswith("Up")]
    unhealthy = [name for name in DATA_TIER if name not in down and "unhealthy" in status.get(name, "")]
    if down or unhealthy:
        names = " ".join(n.removeprefix("probe-") for n in down + unhealthy)
        report.stop(f"data tier not up: {', '.join(down + unhealthy)}", compose_up(names))
        return False
    report.ok("data tier up: " + ", ".join(DATA_TIER))
    cap = run("docker", "exec", "probe-redis", "redis-cli", "config", "get", "maxmemory")
    try:
        cap_bytes = int((cap or "").split()[-1])
    except (IndexError, ValueError):
        cap_bytes = None
    if cap_bytes is None:
        report.warn("Redis cap unread", "docker exec probe-redis redis-cli config get maxmemory")
    elif cap_bytes and cap_bytes < REDIS_CAP:
        report.warn(f"Redis cap {cap_bytes / 1024**3:.1f} GB, under 3 GB (a worktree without deploy/.env brought it up)",
                    compose_up("redis"))
    else:
        report.ok(f"Redis cap {'none' if cap_bytes == 0 else f'{cap_bytes / 1024**3:.0f} GB'}")
    return True


def listening(port: int) -> bool:
    with socket.socket() as s:
        s.settimeout(0.3)
        return s.connect_ex(("127.0.0.1", port)) == 0


def ports(report: Report) -> bool:
    taken = {port: what for port, what in STACK_PORTS.items() if listening(port)}
    if not taken:
        report.ok("stack ports free: " + ", ".join(map(str, STACK_PORTS)))
        return False
    listed = ", ".join(f"{port} ({what})" for port, what in taken.items())
    report.stop(f"stack ports in use: {listed}",
                "a stack is up: if it is yours, powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Stop; "
                "if another seat's, ask Forge before anything (it may be measuring)")
    return 8081 in taken


def solutions(report: Report, wanted: str, solution_id: str | None = None) -> None:
    """Whether `wanted` can run on this host's fleet install, named by its live solution,
    or by `solution_id` when given.

    Every redraw retires the solution it replaces under the same name, so the name
    alone picks among many; a retired one cannot start again (the Solution answers
    409), and a draft is one a redraw left part way, which the seed goes on from.
    A solution is live per background, so one name may be live twice, on two
    backgrounds and installs: then the name does not say which one the drill runs,
    and no start is named until `solution_id` does. Any other solution running is
    told apart by its id, not its name.
    """
    host = socket.gethostname()
    rows = sql("probe-postgres", "probe_solution",
               "SELECT s.id, s.name, s.state, s.fleet_sw_instance_id, s.lifecycle FROM solutions s "
               "JOIN sw_instances i ON i.id = s.fleet_sw_instance_id "
               f"WHERE upper(i.host_name) = upper('{host}') ORDER BY s.name")
    if rows is None:
        report.warn("solutions unread", "is probe-postgres up?")
        return
    named = [r for r in rows if r[1] == wanted]
    if not named:
        report.stop(f"no solution {wanted} with a fleet install on {host}",
                    "seed it (deploy/seed-protocol-port.ps1) or name the drill's solution with --solution")
        return
    if solution_id is not None:
        chosen = [r for r in named if r[0] == solution_id]
        if not chosen:
            report.stop(f"no solution {wanted} of id {solution_id} with a fleet install on {host}",
                        f"--solution-id takes one of: {', '.join(r[0] for r in named)}")
            return
        named = chosen
    live = [r for r in named if r[4] == "live"]
    if len(live) > 1:
        listed = ", ".join(f"{r[0]} ({r[2]}, install {r[3]})" for r in live)
        report.stop(f"{len(live)} live {wanted}, on different backgrounds: the name does not say which the drill runs",
                    f"name it with --solution-id: {listed}")
        return
    if not live:
        kinds = sorted({r[4] for r in named})
        report.stop(f"no live {wanted} ({len(named)} of the name, {', '.join(kinds)})",
                    "once the stack is up, seed it again (deploy/seed-protocol-port.ps1 -Redraw with the "
                    "drill's switches): it promotes a new one, and a stack started before must start again")
        return
    sid, _, state, install, _ = live[0]
    running = [r for r in rows if r[2].startswith("Running") or r[2] == "Stopping"]
    if len({r[3] for r in rows}) > 1:
        report.warn(f"{len({r[3] for r in rows})} fleet installs on {host}: a fleet that names none is refused",
                    f"start the stack with -SwInstanceId {install}")
    for other_id, name, other_state, _, _ in running:
        if other_id == sid:
            continue
        if other_state == "Stopping":
            report.stop(f"{name} is Stopping: no fleet of its install is there to let it go",
                        f"POST /api/v1/solutions/{other_id}/confirm-stop (audited · a main-seat resource: ask Forge first)")
        else:
            report.stop(f"{name} is {other_state}: {wanted} cannot start beside it",
                        f"POST /api/v1/solutions/{other_id}/stop (a main-seat resource: ask Forge first, and start it "
                        "again after the drill)")
    if state.startswith("Running"):
        report.ok(f"{wanted} is {state}")
    else:
        report.warn(f"{wanted} is {state}",
                    f"once the stack is up: POST /api/v1/solutions/{sid}/start (or the console's start)")


def ledger(report: Report) -> None:
    rows = sql("probe-timescale", "probe_fleet",
               "SELECT state, count(*) FROM ledger.orders WHERE finished_at IS NULL GROUP BY state ORDER BY state")
    if rows is None:
        report.warn("fleet ledger unread", "is probe-timescale up?")
        return
    open_ = sum(int(n) for _, n in rows)
    if open_ == 0:
        report.ok("no unfinished orders in the fleet ledger")
        return
    report.warn(f"{open_} unfinished orders in the fleet ledger ({', '.join(f'{s} {n}' for s, n in rows)}): "
                "the stack restores them, and those of an earlier drill may hold its robots",
                "once the stack is up, cancel a drill's own orders (OrderService/CancelOrder by external id); "
                "-ResetLedger empties the ledger only with Forge's word")


def robots(report: Report) -> None:
    """Whether the running stack's robots are the ones Solution has under their serials.

    The fleet gives an instance's name and declarations to the robot of its id alone,
    so a stack started before the seed made the instances has no CONDUIT-01 to order.
    """
    running = STACK_ROBOTS.read_text(encoding="utf-8").split() if STACK_ROBOTS.exists() else []
    if not running:
        return
    listed = ", ".join(f"'{s}'" for s in SERIALS)
    rows = sql("probe-postgres", "probe_solution",
               f"SELECT serial_number, id FROM robot_instances WHERE serial_number IN ({listed})")
    if rows is None:
        report.warn("robot instances unread", "is probe-postgres up?")
        return
    instance = dict(rows)
    wrong = [f"{serial} runs as {robot}, Solution has {instance.get(serial, 'none')}"
             for serial, robot in zip(SERIALS, running) if instance.get(serial) != robot]
    if wrong:
        report.stop(f"the stack's robots are not Solution's: {'; '.join(wrong)}",
                    "seed the solution if it has none, then -Stop the stack and start it again")
    else:
        report.ok("the stack runs its robots under Solution's ids")


def held(report: Report) -> None:
    try:
        from drive_limits_drill import http, token
        missions = http("GET", f"{FLEET_HTTP}/missions/held", token()) or []
    except Exception as e:  # noqa: BLE001 - any failure here is the check's finding
        report.warn(f"held missions unread ({type(e).__name__})", "the fleet's HTTP answers at 8081 once the stack is up")
        return
    if not missions:
        report.ok("no held missions")
        return
    listed = ", ".join(f"{m.get('mission_id')} (order {m.get('external_id')})" for m in missions[:5])
    report.stop(f"{len(missions)} held missions hold their robots: {listed}",
                f"a person says where each payload is: POST {FLEET_HTTP}/missions/<id>/settle "
                '{"outcome": "returned_to_origin"} for a drill\'s simulated payload')


def models(report: Report, names: str) -> None:
    for name in [n.strip() for n in names.split(",") if n.strip()]:
        if (REPO / "deploy" / "robot-sim" / name).exists():
            report.ok(f"model deploy/robot-sim/{name}")
        else:
            report.stop(f"no model deploy/robot-sim/{name}", "-RobotModels takes files under deploy/robot-sim")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--solution", default="dev-robot-cells", help="the solution the drill's cells live in")
    parser.add_argument("--solution-id", help="the drill's solution by id, when its name is live on more than one background")
    parser.add_argument("--models", default="", help="the -RobotModels the drill starts the stack with")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    report = Report()
    print("drill preflight")
    if data_tier(report):
        solutions(report, args.solution, args.solution_id)
        ledger(report)
    if ports(report):
        robots(report)
        held(report)
    if args.models:
        models(report, args.models)
    print(f"{report.stops} to fix, {report.warnings} to mind")
    return 1 if report.stops else 0


if __name__ == "__main__":
    sys.exit(main())
