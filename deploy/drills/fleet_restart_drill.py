"""The fleet restart drill: the fleet killed mid-flight and started again on the same ledger, through the real Solution, fleet and robot-sim.

The fleet brings back after a restart what its order ledger holds and takes
the rest from the robots' reports (See ADR-051). Some of what it decided no
robot can report: an order named to a robot that has not started it, a move
the fleet sent a robot outside any order, a task it cancelled to send the
robot elsewhere. Each scene kills the fleet with one of these under way and
starts it again (`run-local-stack.ps1 -RestartFleet`), Solution and robot-sim
running on:

  1 named       CONDUIT-01 is sent cell 1's pick and drop, and while it works
                cell 2's, named to it as well; the fleet is restarted with the
                second not started: CONDUIT-01 carries both, CONDUIT-02, idle
                at N3 by cell 2, takes neither
  2 moved aside CONDUIT-02 is sent to N1, where CONDUIT-01 stands idle; the
                fleet is restarted as soon as it moves CONDUIT-01 aside: the
                move goes on as the fleet's own, its route held by traffic,
                and CONDUIT-02 reaches N1. The fleet is killed only once
                CONDUIT-01 reports the move; one it ended before the new run
                heard it did not reach what the scene is for
  3 giving way  the robots are sent to each other's nodes at once; the fleet is
                restarted as soon as it cancels one robot's task to have it
                give way: the cancel is not read as a failure, and both
                orders complete. The scene reached what it is for only if
                the robot ended the cancel after the kill and the new run
                did not ask it to give way again; otherwise it says so

After every restart, until the scene's orders end:

  - no robot_task_mismatch is raised: the fleet knows each task a robot
    reports as one it sent
  - no robot is paused: no handover verdict stood a robot still for a person
  - the fleet's banner says what the ledger brought back

and through the whole drill no robot touches another and no task is taken
twice.

Needs the plaintext conduit stack started on the curve seed with robots that
stay where their work ends, and its order ledger emptied (as the link loss
drill):

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill -WorkDone stay -DriveLimits
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -SwInstanceId <install id>
  python deploy/drills/fleet_restart_drill.py --sw-instance-id <install id>

The drill kills the fleet itself, by the pid in the stack's `stack.pids`, so the
kill lands within a frame of what it waits for; the stack script then starts it
again. The fleet's log of each run before a restart is kept beside it as
`fleet-restart-<n>.log`. Exit 0 = every expectation held.
"""

import argparse
import re
import shutil
import subprocess
import sys
import time
import uuid
from datetime import datetime, timezone

from door_drill import RobotLog
from drive_limits_drill import FLEET_HTTP, http, token
from link_loss_drill import (
    C1, C2, CELLS, World, collisions, declared_payload, home, hold, move, settle,
    took_twice,
)
from robot_sim_orders import REPO, STACK, grpc

TASK_MISMATCH = "robot_task_mismatch"
MOVED_ASIDE = re.compile(r"moving an idle robot out of the way robot=(\S+)")
GIVES_WAY = re.compile(r"gives way off the others' ways robot=(\S+) task=(\S+)")
CANCELLED = re.compile(r"^(\S+?)Z .*fleet link: task (\S+) cancelled")
# How long a scene waits for the fleet to decide what it restarts on, s.
DECIDE_S = 60.0
# How long the robots are watched after a restart before their orders are
# settled, s: the fleet hands each robot over again within a few frames.
RECLAIM_WATCH_S = 10.0
# How long the fleet takes from deciding a move aside to the robot reporting it, s.
ON_THE_MOVE_S = 5.0


class RestartWorld(World):
    """The frames, with the wall time of the newest one read.

    The fleet's event stream carries the frames of every run in order, so the
    first frames read after a restart are the killed run's last ones; only a
    frame stamped after the kill is the new run's.
    """

    def __init__(self, still_s: float):
        super().__init__(still_s)
        self.wall_ms = 0

    def pump(self) -> None:
        frames = self.stream.frames

        def tapped() -> list[dict]:
            got = frames()
            for frame in got:
                self.wall_ms = max(self.wall_ms, int(frame.get("wall_time_ms") or 0))
            return got

        self.stream.frames = tapped
        try:
            super().pump()
        finally:
            self.stream.frames = frames


class FleetLog:
    """The running fleet's log, read from a mark on; started afresh with each run."""

    def __init__(self):
        self.path = STACK / "fleet.log"
        self.mark()

    def mark(self) -> None:
        self.at = self.path.stat().st_size if self.path.exists() else 0

    def restarted(self) -> None:
        self.at = 0

    def find(self, pattern: re.Pattern) -> re.Match | None:
        with self.path.open("rb") as f:
            f.seek(self.at)
            text = f.read().decode("utf-8", errors="replace")
        for line in text.splitlines():
            m = pattern.search(re.sub(r"\x1b\[[0-9;]*m", "", line))
            if m:
                return m
        return None


def wait_for(w: World, log: FleetLog, pattern: re.Pattern, during=None) -> re.Match | None:
    """Pumps the frames until the fleet logs `pattern`, up to `DECIDE_S`."""
    deadline = time.monotonic() + DECIDE_S
    while time.monotonic() < deadline:
        w.pump()
        if during:
            during()
        m = log.find(pattern)
        if m:
            return m
        time.sleep(0.1)
    return None


class Restarts:
    """Kills the stack's fleet and starts it again, keeping each run's log."""

    def __init__(self, w: World, log: FleetLog, sw_instance_id: str):
        self.w, self.log = w, log
        self.sw_instance_id = sw_instance_id
        self.count = 0
        self.killed_ms = 0
        self.banners: list[str] = []

    def fleet_pid(self) -> int:
        for line in (STACK / "stack.pids").read_text().splitlines():
            parts = line.split()
            if len(parts) == 2 and parts[1] == "fleet":
                return int(parts[0])
        sys.exit("FAIL: no fleet pid in the stack's stack.pids: start the stack first")

    def now(self) -> datetime:
        """Kills the fleet, starts it again; the kill's UTC time, naive like the logs'."""
        pid = self.fleet_pid()
        killed = datetime.now(timezone.utc)
        self.killed_ms = int(killed.timestamp() * 1000)
        killed_at = killed.replace(tzinfo=None)
        subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True, check=False)
        self.count += 1
        for name in ("fleet.log", "fleet.err.log"):
            src = STACK / name
            if src.exists():
                shutil.copy(src, STACK / name.replace("fleet", f"fleet-restart-{self.count}"))
        self.w.say(f"killed the fleet (pid {pid}): restart {self.count}")
        cmd = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
               str(REPO / "deploy" / "run-local-stack.ps1"), "-RestartFleet", "-Plaintext", "-NoPatrol"]
        if self.sw_instance_id:
            cmd += ["-SwInstanceId", self.sw_instance_id]
        out = subprocess.run(cmd, capture_output=True, text=True, errors="replace", check=False).stdout
        banner = next((line.strip() for line in out.splitlines() if "restart recovery" in line), None)
        self.banners.append(banner or "")
        self.w.say(f"fleet started again: {banner or 'no recovery banner'}")
        self.log.restarted()
        return killed_at


class AfterRestart:
    """What the new run's frames showed of the robots after a restart."""

    def __init__(self, w: RestartWorld, killed_ms: int):
        self.w = w
        self.killed_ms = killed_ms
        self.raised_from = len(w.raised)
        self.paused: set[str] = set()
        # Each robot's task and route in the new run's first frame that had it on one.
        self.first_task: dict[str, tuple[str, list]] = {}

    def watch(self) -> None:
        if self.w.wall_ms <= self.killed_ms:
            return
        for serial, r in self.w.robot.items():
            if r.get("paused"):
                self.paused.add(serial)
            if r.get("current_task") and serial not in self.first_task:
                self.first_task[serial] = (str(r["current_task"]), list(r.get("route") or []))

    def failures(self) -> list[str]:
        f = [f"{code} raised on {who}" for _, who, code, _ in self.w.raised[self.raised_from:]
             if code == TASK_MISMATCH]
        f += [f"{s} paused after the restart" for s in sorted(self.paused)]
        return f


def restart_and_settle(w: RestartWorld, restarts: Restarts, orders: dict[str, str],
                       timeout_s: float) -> tuple[datetime, AfterRestart, dict[str, str]]:
    killed_at = restarts.now()
    after = AfterRestart(w, restarts.killed_ms)
    until = time.monotonic() + RECLAIM_WATCH_S
    while time.monotonic() < until:
        w.pump()
        after.watch()
        time.sleep(0.2)
    ends = settle(w, orders, timeout_s, after.watch)
    return killed_at, after, ends


def carry_named(w: World, cell: dict, payload: str, serial: str) -> str:
    """Orders a cell's pick and drop of `payload`, named to `serial`."""
    answer = grpc("SubmitOrder", {
        "order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
        "source_zone_id": cell["pick"], "dest_zone_id": cell["drop"], "payload_type": payload,
        "robot": serial,
        "steps": [{"kind": "STEP_PICK", "target": cell["pick"]},
                  {"kind": "STEP_DROP", "target": cell["drop"]}],
    })
    if not answer.get("success"):
        sys.exit(f"FAIL: order {cell['pick']} -> {cell['drop']} for {serial} refused: {answer}")
    w.say(f"order {answer['orderId']}: pick {cell['pick']}, drop {cell['drop']}, named to {serial}")
    return answer["orderId"]


def cancelled_at(task: str) -> datetime | None:
    """When robot-sim's log says `task` was cancelled, UTC, or None."""
    text = (STACK / "robot-sim.log").read_bytes().decode("utf-8", errors="replace")
    for line in text.splitlines():
        m = CANCELLED.match(re.sub(r"\x1b\[[0-9;]*m", "", line))
        if m and m.group(2) == task:
            return datetime.fromisoformat(m.group(1)[:26])
    return None


def completed(ends: dict[str, str]) -> list[str]:
    return [f"{name} {state}" for name, state in ends.items() if state != "ORDER_COMPLETED"]


def settle_until(w: World, done, timeout_s: float = 60.0) -> bool:
    """Pumps the frames until `done()` holds, up to `timeout_s`."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        w.pump()
        if done():
            return True
        time.sleep(0.2)
    return False


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--timeout", type=float, default=300, help="for each scene's orders, s")
    parser.add_argument("--sw-instance-id", default="",
                        help="the install the stack's fleet names (-SwInstanceId), if it was given one")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    bearer = token()
    left = http("GET", f"{FLEET_HTTP}/missions/held", bearer) or []
    if left:
        sys.exit(f"FAIL: {len(left)} mission(s) held from before: settle them first")
    w = RestartWorld(still_s=60.0)
    robot_log = RobotLog()
    fleet_log = FleetLog()
    restarts = Restarts(w, fleet_log, args.sw_instance_id)
    touched_before = len(collisions(bearer))
    payload = declared_payload()
    results: list[tuple[str, str, list[str]]] = []

    def scene(name: str, failures: list[str], reached: bool = True) -> None:
        verdict = "NOT REACHED" if not reached else ("PASS" if not failures else "FAIL")
        results.append((name, verdict, failures))
        w.say(f"scene {name}: {verdict}" + (" " + "; ".join(failures) if failures else ""))

    def start_home() -> list[str]:
        f = home(w, args.timeout)
        fleet_log.mark()
        return f

    deadline = time.monotonic() + 30
    while time.monotonic() < deadline and not (w.robot.get(C1) and w.robot.get(C2)):
        w.pump()
        time.sleep(0.5)
    if not (w.robot.get(C1) and w.robot.get(C2)):
        sys.exit("FAIL: the fleet's frames carry no CONDUIT-01 and CONDUIT-02: start the stack first")

    # 1 named: the second order, named to CONDUIT-01, waits for it across the restart.
    f = start_home()
    taken_by_c2 = set(w.tasks[C2])
    first = carry_named(w, CELLS[C1], payload, C1)
    started = settle_until(w, lambda: bool(w.robot[C1].get("current_task")))
    second = carry_named(w, CELLS[C2], payload, C1)
    hold(w, 2.0)
    if not started:
        f.append(f"{C1} took no task of its first order")
    _, after, ends = restart_and_settle(w, restarts, {"first": first, "second": second}, args.timeout)
    f += after.failures() + completed(ends)
    f += [f"{C2} took task {t[:8]}" for t in sorted(w.tasks[C2] - taken_by_c2)]
    scene("1 named", f)

    # 2 moved aside: CONDUIT-01's move to a wait node goes on as the fleet's own.
    f = start_home()
    c1_id = w.robot_id(C1)
    order = move(w, C2, "N1")
    m = wait_for(w, fleet_log, MOVED_ASIDE)
    on_it = m is not None and m.group(1) == c1_id and settle_until(
        w, lambda: bool(w.robot[C1].get("current_task")), ON_THE_MOVE_S)
    if not on_it:
        f.append(f"{C1} was not heard on a move aside within {DECIDE_S:.0f} s")
        ends = settle(w, {"to N1": order}, args.timeout)
        scene("2 moved aside", f + completed(ends), reached=False)
    else:
        aside = str(w.robot[C1]["current_task"])
        _, after, ends = restart_and_settle(w, restarts, {"to N1": order}, args.timeout)
        f += after.failures() + completed(ends)
        task, route = after.first_task.get(C1, ("", []))
        if task != aside:
            scene("2 moved aside", f + [f"{C1} ended its move aside before the new run heard it"],
                  reached=False)
        else:
            if not route:
                f.append(f"{C1} was heard on its move aside with no route held for it")
            scene("2 moved aside", f)

    # 3 giving way: the cancel that sends a robot aside is not read as a failure.
    f = start_home()
    orders = {"to N3": move(w, C1, "N3"), "to N1": move(w, C2, "N1")}
    m = wait_for(w, fleet_log, GIVES_WAY)
    if m is None:
        ends = settle(w, orders, args.timeout)
        scene("3 giving way", f + completed(ends) + [f"no robot gave way within {DECIDE_S:.0f} s"],
              reached=False)
    else:
        task = m.group(2)
        killed_at, after, ends = restart_and_settle(w, restarts, orders, args.timeout)
        f += after.failures() + completed(ends)
        answered = cancelled_at(task)
        again = fleet_log.find(GIVES_WAY)
        gap = []
        if answered is None:
            gap.append(f"the robot never cancelled {task[:8]}: the kill came before the cancel reached it")
        elif answered <= killed_at:
            gap.append(f"the robot cancelled {task[:8]} before the kill")
        if again is not None and again.group(2) == task:
            gap.append(f"the new run asked {task[:8]} to give way again")
        scene("3 giving way", f + gap, reached=not gap)

    f = home(w, args.timeout)
    f += took_twice(robot_log)
    touched = collisions(bearer)[touched_before:]
    for c in touched:
        w.say(f"collision {c}")
    if touched:
        f.append(f"{len(touched)} collision(s)")
    f += [f"restart {i + 1} printed no recovery banner" for i, b in enumerate(restarts.banners) if not b]
    scene("whole drill", f)

    print()
    print("| scene | result | what went wrong |")
    print("|---|---|---|")
    for name, verdict, failures in results:
        print(f"| {name} | {verdict} | {'; '.join(failures)} |")
    passed = all(v == "PASS" for _, v, _ in results)
    print("PASS" if passed else "FAIL")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
