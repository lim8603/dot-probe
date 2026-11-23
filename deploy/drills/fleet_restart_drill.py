"""The fleet restart drill: the fleet killed mid-flight and started again on the same ledger, through the real Solution, fleet and robot-sim.

The fleet brings back after a restart what its order ledger holds and takes
the rest from the robots' reports (See ADR-051). Some of what it decided no
robot can report: an order named to a robot that has not started it, a move
the fleet sent a robot outside any order, a task it cancelled to send the
robot elsewhere, a dispatch it holds for a robot it cannot hear, an alarm a
robot reported once. Each scene kills the fleet with one of these under way and
starts it again (`run-local-stack.ps1 -RestartFleet`), Solution and robot-sim
running on. The scenes need three seeds, one run each:

--run e, the curve seed with its lane with no way round, each scene starting
with the robots idle at its wait nodes, CONDUIT-01 at W2 and CONDUIT-02 at W1,
scene 3 at the lane's ends:

  1 named       CONDUIT-01 is sent cell 1's pick and drop, and while it works
                cell 2's, named to it as well; the fleet is restarted with the
                second not started: CONDUIT-01 carries both, CONDUIT-02, idle
                at W1 by cell 2, takes neither
  2 moved aside CONDUIT-01 is sent to N1 to stand idle there, in the work
                area, and CONDUIT-02 to N1 after it; the fleet is restarted
                once CONDUIT-01 reports the move aside the fleet sent it: the
                move goes on as the fleet's own, its route held by traffic,
                and CONDUIT-02 reaches N1
  3 giving way  on the lane with no way round, CONDUIT-01 at Y1 is sent to
                Y5 and CONDUIT-02 at Y6, once the fleet has dispatched
                CONDUIT-01, to Y2; CONDUIT-01's link goes deaf, its reports
                still heard, as it passes Y3 into the middle, where the two
                wait for each other; the fleet is restarted as soon as it
                cancels CONDUIT-01's task to have it give way, and the link
                comes back with the new run up: the cancel reaches the robot
                after the restart and is not read as a failure, and both
                orders complete
  4 unanswered  CONDUIT-01's link fades and an order for cell 1 comes in; the
                fleet is restarted once it holds the unanswered dispatch for
                CONDUIT-01, and the link comes back with the new run up: the
                order goes to no other robot and no task is taken twice

--run charge, the charge seed with a wait node by each charger, CONDUIT-01 a
robot that charges and checks itself at K1 and waits at W2, CONDUIT-02 one that
never needs a charge, idle at W1 out of the work area all run:

  6 charging    the fleet is restarted while CONDUIT-01 charges at K1: the
                charge runs to its end, the checks pass and CONDUIT-01 drives
                to the wait node W2
  5 to charge   run down again at W2, CONDUIT-01 is sent back to K1; the fleet
                is restarted with it on the way and no other robot standing
                in the work area: the move goes on as the fleet's own, its
                route held by traffic, and it charges at K1

--run memory, the charge seed with a wait node by each charger, CONDUIT-01 a
robot that never needs a charge, idle at W2 out of the work area all run,
CONDUIT-02 one that charges and loses little standing or driving:

  7 memory      CONDUIT-02's charger at K2 gives no current; the robot stops
                the charge and the fleet stands robot_charge_stopped, to send
                it to charge again after a wait, to another charger first; the
                fleet is restarted within that wait:
    7-1 stopped        the charge is read as stopped on K2's charger
    7-2 alarm          the new run stands it again, on the same charger
    7-3 wait           CONDUIT-02 is not sent to charge again before the wait
                       the ledger kept is over, from when the new run read it,
                       and is sent within a minute of its end
    7-4 other charger  it is sent to K1's charger, free all the while
    7-5 cleared        it charges there to the fleet's target, and that full
                       charge clears the alarm

--run door, the door seed, the robots idle at N1 and N3:

  8 left open   CONDUIT-02 drives through the door pl-8, stuck open; the fleet is
                restarted once it hears the door was not closed: the new run
                stands door_left_open again, and a pass after the fault is
                fixed clears it

After every restart, until the scene's work ends:

  - no robot_task_mismatch is raised: the fleet knows each task a robot
    reports as one it sent
  - no robot is paused: no handover verdict stood a robot still for a person
  - the fleet's banner says what the ledger brought back

and through each run no robot touches another and no task is taken twice.

A scene restarted outside the gap it is for says NOT REACHED and does not pass,
or FAIL when something went wrong anyway, an order lost to the restart above
all:
CONDUIT-01 off its first order's task at the kill, or on the second's already
(1, read by mission from robot-sim's takes and the orders' linked missions),
a robot that ends the move before the new run hears it (2, 5), a robot that
answered the cancel before the kill or is asked to give way again by the new
run (3), a held dispatch that never reaches CONDUIT-01 once its link is back
(4: the link's relay holds what the dead fleet sent, and whether it passes it
on after the fleet's broker went with the fleet is what the scene shows).

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill -GiveWayCorridor -WorkDone stay -DriveLimits
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -Signal deploy/robot-sim/signal-dev.toml -SwInstanceId <install id>
  python deploy/drills/fleet_restart_drill.py --run e --sw-instance-id <install id>

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -ChargeDrill -SecondWaitNode -WhenDone wait_node
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -RobotModels dev-amr-charge.toml,dev-amr.toml -RobotStarts ",3:20" -SwInstanceId <install id>
  python deploy/drills/fleet_restart_drill.py --run charge --sw-instance-id <install id>

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -ChargeDrill -SecondWaitNode -WhenDone wait_node
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -RobotModels dev-amr.toml,dev-amr-charge-memory.toml -RobotStarts "3:23" -SwInstanceId <install id>
  python deploy/drills/fleet_restart_drill.py --run memory --sw-instance-id <install id>

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -DoorDrill
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -SwInstanceId <install id>
  python deploy/drills/fleet_restart_drill.py --run door --sw-instance-id <install id>

Start the charge run as soon as its stack is up: CONDUIT-01 sets off to charge
at once. The robot of a charge or memory run that never charges starts at its
wait node (-RobotStarts); the drill refuses a run that starts it in the work
area. The drill kills the fleet itself, by the pid in the stack's
`stack.pids`, so the kill lands within a frame of what it waits for; the stack
script then starts it again. The fleet's log of each run before a restart is
kept beside it as `fleet-restart-<n>.log`, the last run's removed at the
start. Exit 0 = every expectation held.
"""

import argparse
import math
import re
import shutil
import subprocess
import sys
import time
import uuid
from datetime import datetime, timezone

from door_drill import DOOR, LEFT_OPEN, RobotLog, WayRound, door
from drive_limits_drill import FLEET_HTTP, http, token
from link_loss_drill import (
    C1, C2, CELLS, HOME_ORDER, NODES, ROBOT_SIM, START_ORDER, Link, World, carry, collisions,
    declared_payload, home, hold, move, settle, took_twice, try_move,
)
from robot_sim_orders import REPO, STACK, grpc

TASK_MISMATCH = "robot_task_mismatch"
DRIVE_STALLED = "robot_drive_stalled"
# What a restart in a charge must not leave: the charge stopped, failed or
# taken for one people ended.
CHARGE_BROKEN = ("robot_charge_stopped", "robot_charge_failed", "robot_pulled_off_charger")
MOVED_ASIDE = re.compile(r"moving an idle robot out of the way robot=(\S+)")
GIVES_WAY = re.compile(r"gives way off the others' ways robot=(\S+) task=(\S+)")
NO_ANSWER = re.compile(r"no answer to a dispatch: held for the robot until it is heard task=(\S+) robot=(\S+)")
NOT_CLOSED = re.compile(r"a robot drove through a door and could not get it closed")
CANCELLED = re.compile(r"^(\S+?)Z .*fleet link: task (\S+) cancelled")
ANSI = re.compile(r"\x1b\[[0-9;]*m")
# The charge seed's chargers (each robot's contact node) and its wait node.
CHARGERS = {C1: ("K1", (12.5, 31.5)), C2: ("K2", (14.0, 8.0))}
# Each charger's placement, by its contact node, as the fleet's charge alarms
# name it.
CHARGER_OF = {"K1": "pl-6", "K2": "pl-7"}
# Each charger's contact node's (x, y), by its placement.
CHARGER_AT = {CHARGER_OF[node]: at for node, at in CHARGERS.values()}
# The robot of a charge or memory run that never needs a charge, the wait node it
# stands idle at all run, out of the work area, and the stack's -RobotStarts that
# starts it there: started in the work area, it holds the other robot's way to
# its charger restart or none.
RESTING = {
    "charge": (C2, "W1", (3.0, 20.0), '-RobotStarts ",3:20"'),
    "memory": (C1, "W2", (3.0, 23.0), '-RobotStarts "3:23"'),
}
# How far below the fleet's charge target a robot reads charged, 0 – 1: the
# fleet lets it go at the target, a reading or two short of it at most.
FULL_SLACK = 0.005
# What the memory run reads of a charge robot-sim takes the current from: the
# robot's alarm, then the fleet's.
NO_CURRENT = "CHARGE_NO_CURRENT"
STOPPED = "robot_charge_stopped"
# The SoC at or below which the memory run stops CONDUIT-02's charge: just
# begun, so the wait after it ends with the SoC below the fleet's low SoC.
MEMORY_START_SOC = 0.36
# How early and how late around the end of the wait the ledger kept a robot
# whose charge stopped may be sent to charge again, s: the end is read from
# when the drill saw the restart through, a few seconds off the fleet's.
SENT_EARLY_S = 30.0
SENT_LATE_S = 60.0
# CONDUIT-01's wait node in the charge seed, W2, the one nearest K1.
C1_WAIT = (3.0, 23.0)
# The charge seed's one traffic zone, z1, the work area every way from a wait
# node to a charger enters, as its (x, y) corners, m.
WORK_AREA = ((6.0, 6.0), (22.0, 34.0))
# A robot ends a move short of a node by its arrival radius (0.2 m), m.
AT_M = 0.35
# How far from its charger a robot is restarted on its way there, m: it drives
# on through the restart, a few seconds.
ON_THE_WAY_M = 5.0
# How much a battery reading must rise to read as charging, 0 – 1.
SOC_RISE = 0.005
# How long a scene waits for the fleet to decide what it restarts on, s.
DECIDE_S = 60.0
# How long the robots are watched after a restart before their work is
# settled, s: the fleet hands each robot over again within a few frames.
RECLAIM_WATCH_S = 10.0
# How long the fleet takes from deciding a move to the robot reporting it, s.
ON_THE_MOVE_S = 5.0


class RestartWorld(World):
    """The frames, with the wall time of the newest one taken, each shown to the
    restart being watched as it is taken.

    The fleet's event stream carries the frames of every run in order, so the
    first frames read after a restart are the killed run's last ones; only a
    frame stamped after the kill is the new run's. One read returns many
    frames: a robot paused in one and let go in the next, or its first task's
    route, shows only to a watch that sees every frame.
    """

    def __init__(self, still_s: float):
        super().__init__(still_s)
        self.wall_ms = 0
        self.after: AfterRestart | None = None
        # The parameters of each alarm the newest frame stands, by (source, code).
        self.alarm_params: dict[tuple[str, str], dict] = {}

    def take(self, t: float, frame: dict) -> None:
        self.wall_ms = max(self.wall_ms, int(frame.get("wall_time_ms") or 0))
        super().take(t, frame)
        if "robots" in frame:
            self.alarm_params = {(str(a.get("source")), str(a.get("code"))): a.get("params") or {}
                                 for a in frame.get("alarms", [])}
        if self.after:
            self.after.watch(frame)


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
            m = pattern.search(ANSI.sub("", line))
            if m:
                return m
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
        # The started fleet inherits the script's output handles: read through a
        # pipe, the output would not end until the new fleet does.
        out_path = STACK / f"fleet-restart-{self.count}.out"
        with open(out_path, "wb") as out_file:
            subprocess.run(cmd, stdout=out_file, stderr=subprocess.STDOUT, check=False)
        out = out_path.read_text(errors="replace")
        banner = next((line.strip() for line in out.splitlines() if "restart recovery" in line), None)
        self.banners.append(banner or "")
        self.w.say(f"fleet started again: {banner or 'no recovery banner'}")
        self.log.restarted()
        return naive_utc(killed)


class AfterRestart:
    """What the new run's frames showed of the robots after a restart.

    Watches once set as the world's `after`, frame by frame, until the next
    restart takes its place.
    """

    def __init__(self, w: RestartWorld, killed_ms: int):
        self.w = w
        self.killed_ms = killed_ms
        self.raised_from = len(w.raised)
        self.paused: set[str] = set()
        # Each robot's task in the new run's first frame that had it on one.
        self.first_task: dict[str, str] = {}
        # The tasks a frame of the new run showed each robot on with a route
        # held. The new run takes the world in a moment after it starts, and
        # its frames before that carry no route for any robot.
        self.routed: dict[str, set[str]] = {}
        # The robots the new run's traffic held each robot for, named by its
        # drive-stall alarm.
        self.held_by: dict[str, set[str]] = {}
        # Each alarm the new run stood, by (robot, code), with its parameters
        # the first time.
        self.alarms_seen: dict[tuple[str, str], dict] = {}

    def new_run(self) -> bool:
        return self.w.wall_ms > self.killed_ms

    def watch(self, frame: dict) -> None:
        if not self.new_run():
            return
        for a in frame.get("alarms", []):
            params = a.get("params") or {}
            who = self.w.serial_of.get(str(a.get("source")), str(a.get("source")))
            self.alarms_seen.setdefault((who, str(a.get("code"))), params)
            if a.get("code") == DRIVE_STALLED and str(params.get("variant", "")).startswith("traffic"):
                holders = {h.strip() for h in str(params.get("holders", "")).split(",") if h.strip()}
                serial = self.w.serial_of.get(str(a.get("source")), str(a.get("source")))
                self.held_by.setdefault(serial, set()).update(holders)
        for serial, r in self.w.robot.items():
            if r.get("paused"):
                self.paused.add(serial)
            task = r.get("current_task")
            if not task:
                continue
            self.first_task.setdefault(serial, str(task))
            if r.get("route"):
                self.routed.setdefault(serial, set()).add(str(task))

    def held_route(self, serial: str, task: str) -> bool:
        """Whether a frame of the new run showed `serial` on `task` with a route held."""
        return task in self.routed.get(serial, set())

    def raised(self, codes) -> list[str]:
        return [f"{code} raised on {who}" for _, who, code, _ in self.w.raised[self.raised_from:]
                if code in codes]

    def failures(self) -> list[str]:
        f = self.raised((TASK_MISMATCH,))
        f += [f"{s} paused after the restart" for s in sorted(self.paused)]
        return f


def naive_utc(when: datetime) -> datetime:
    return when.astimezone(timezone.utc).replace(tzinfo=None)


def wait_for(w: World, log: FleetLog, pattern: re.Pattern) -> re.Match | None:
    """Pumps the frames until the fleet logs `pattern`, up to `DECIDE_S`."""
    deadline = time.monotonic() + DECIDE_S
    while time.monotonic() < deadline:
        w.pump()
        m = log.find(pattern)
        if m:
            return m
        time.sleep(0.1)
    return None


def settle_until(w: World, done, timeout_s: float = 60.0) -> bool:
    """Pumps the frames until `done()` holds, up to `timeout_s`."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        w.pump()
        if done():
            return True
        time.sleep(0.2)
    return False


def distance(r: dict, at: tuple[float, float]) -> float:
    return math.hypot(r["x"] - at[0], r["y"] - at[1])


def on_its_way_to_charge(r: dict, serial: str) -> bool:
    """`serial` drives a task whose route ends at its charger, still far from it."""
    node, at = CHARGERS[serial]
    route = r.get("route") or []
    return bool(r.get("current_task")) and bool(route) and route[-1] == node and distance(r, at) > ON_THE_WAY_M


def in_the_way(w: World, serial: str) -> list[str]:
    """The other robots standing in the work area other than to charge: traffic
    lets `serial` in only once they leave, restart or none. A robot charging at
    its dock does not hold the zone. See ADR-103.
    """
    (x0, y0), (x1, y1) = WORK_AREA
    return sorted(s for s, r in w.robot.items()
                  if s != serial and x0 <= r["x"] <= x1 and y0 <= r["y"] <= y1
                  and r.get("status") != "Charging")


def sim_cause(robot_id: str, name: str, params: dict | None) -> None:
    """Puts robot-sim's cause `name` on the robot with `params`, or fixes it
    (`None`), logging in afresh: a run outlasts a token."""
    url = f"{ROBOT_SIM}/robots/{robot_id}/causes/{name}"
    if params is None:
        http("DELETE", url, token())
    else:
        http("PUT", url, token(), params)


def wait_left_s(wait_s: float, since_stop_s: float) -> float:
    """What the ledger keeps of a charge wait when the fleet is killed: what is
    left of it, rounded up to 10 s. The new run waits that from when it reads
    the ledger. See ADR-051.
    """
    return math.ceil(max(0.0, wait_s - since_stop_s) / 10.0) * 10.0


def charge_charger(r: dict) -> str | None:
    """The charger a robot's task takes it to, by its route's last node; None
    on no task or one to no charger."""
    route = r.get("route") or []
    return CHARGER_OF.get(route[-1]) if r.get("current_task") and route else None


def sent_verdict(sent_at: float | None, end: float, soc_low: bool) -> tuple[list[str], list[str]]:
    """Failures and gaps for when a robot whose charge stopped was sent to charge
    again, `sent_at`, against the end of the wait the ledger kept, `end`, on one
    clock, s; `soc_low` whether its SoC was below the fleet's low SoC by then.

    Sent early, the restart lost the wait; never sent with the SoC low, it lost
    the robot. A SoC that stayed above the low SoC asks for no charge, so it says
    nothing of the wait.
    """
    if sent_at is None:
        if not soc_low:
            return [], ["its SoC stayed above the fleet's low SoC through the wait"]
        return [f"it was not sent to charge again within {SENT_LATE_S:.0f} s of the wait's end"], []
    if sent_at < end - SENT_EARLY_S:
        return [f"it was sent to charge again {end - sent_at:.0f} s before the wait's end"], []
    if sent_at > end + SENT_LATE_S:
        return [f"it was sent to charge again {sent_at - end:.0f} s after the wait's end"], []
    return [], []


def charger_verdict(sent_to: str, stopped_on: str, other_free: bool) -> tuple[list[str], list[str]]:
    """Failures and gaps for the charger a robot whose charge stopped on
    `stopped_on` was sent to again: another one first, when one is free."""
    if not other_free:
        return [], [f"the other charger was taken when it was sent to {sent_to}"]
    if sent_to == stopped_on:
        return [f"it was sent back to {stopped_on}, the charger its charge stopped on, "
                "with the other free"], []
    return [], []


class Charging:
    """Whether a robot stands on its charger with its battery rising.

    A frame reads Charging from when the robot is sent to charge, on its way
    too, so standing at the charger and the battery's rise are read as well.
    """

    def __init__(self, serial: str):
        self.serial = serial
        self.lowest: float | None = None

    def __call__(self, r: dict) -> bool:
        _, at = CHARGERS[self.serial]
        if r.get("status") != "Charging" or distance(r, at) > AT_M or abs(r.get("velocity") or 0.0) > 1e-3:
            self.lowest = None
            return False
        battery = float(r["battery"])
        self.lowest = battery if self.lowest is None else min(self.lowest, battery)
        return battery >= self.lowest + SOC_RISE


class FullCharge:
    """Whether a robot was seen at the charger `placement` charged to `target`.

    Latches: the fleet lets a charged robot go, and it drives off with its
    charge read as done; an alarm the charge clears is judged against this.
    """

    def __init__(self, placement: str, target: float):
        self.at = CHARGER_AT[placement]
        self.target = target
        self.seen = False

    def __call__(self, r: dict) -> bool:
        if (not self.seen and distance(r, self.at) <= AT_M
                and float(r.get("battery") or 0.0) >= self.target - FULL_SLACK):
            self.seen = True
        return self.seen


def cleared_after_full_charge(full: FullCharge, r: dict, standing: bool) -> bool:
    """Whether an alarm a full charge clears is down after one: an alarm gone
    from a frame with the robot not yet charged is no clearing."""
    return full(r) and not standing


def resting_out_of_the_way(w: World, run: str) -> str | None:
    """Why the run's robot that never charges cannot start where it stands, or
    None: in the work area it holds the other robot's way to its charger."""
    if run not in RESTING:
        return None
    serial, node, at, starts = RESTING[run]
    (x0, y0), (x1, y1) = WORK_AREA
    r = w.robot[serial]
    if x0 <= r["x"] <= x1 and y0 <= r["y"] <= y1:
        return (f"{serial} stands in the work area at ({r['x']:.1f}, {r['y']:.1f}): "
                f"start the stack with {starts} to start it at {node} {at}")
    return None


def took_after(robot_log: RobotLog, task: str, since: datetime) -> bool:
    """Whether robot-sim's log has a robot taking `task` after `since`, UTC."""
    return any(what == "took" and t == task and when > since for when, t, what in robot_log.lines())


def cancelled_at(task: str) -> datetime | None:
    """When robot-sim's log says `task` was cancelled, UTC, or None."""
    text = (STACK / "robot-sim.log").read_bytes().decode("utf-8", errors="replace")
    for line in text.splitlines():
        m = CANCELLED.match(ANSI.sub("", line))
        if m and m.group(2) == task:
            return datetime.fromisoformat(m.group(1)[:26])
    return None


def fade_passing(w: World, link: Link, y: float, timeout_s: float = DECIDE_S) -> bool:
    """Makes CONDUIT-01's link deaf once it drives on a task past `y`, north up
    the lane; whether it did within `timeout_s`.

    The fleet asks it to give way a tick after it stops in the middle of the
    lane, so the link must be deaf by then; and not long before, as the
    robot's keep-alive goes unanswered while deaf and the fleet reads its link
    lost some 17 s on, after which it asks no robot it cannot hear.
    """
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        w.pump()
        r = w.robot[C1]
        if r.get("current_task") and r["y"] >= y:
            link.fade("deaf")
            return True
        time.sleep(0.01)
    return False


def has_link(w: World) -> bool:
    """Whether CONDUIT-01 reports a link the drill can fade."""
    return (w.robot[C1].get("link") or {}).get("signal_dbm") is not None


NO_LINK = f"{C1} reports no link: start the stack with -Signal deploy/robot-sim/signal-dev.toml"
# The giving-way scene's lane ends, in the order the robots are sent there:
# CONDUIT-02 to the far end first, past CONDUIT-01's.
LANE_ENDS = ((C2, "Y6"), (C1, "Y1"))
NO_LANE = "the fleet refused a move to Y6: seed with -CurveDrill -GiveWayCorridor"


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


def order_missions(order: str) -> set[str]:
    """The missions the fleet links to `order`."""
    return set(grpc("GetOrderStatus", {"order_id": order}).get("linkedMissionIds") or [])


def named_gap(took: list[tuple[datetime, str, str | None]], doing: str | None, killed_at: datetime,
              first: set[str], second: set[str]) -> list[str]:
    """Why scene 1's kill missed its gap, or nothing when it did not.

    The scene asks whether a named order the robot has not begun outlives a
    restart, so the kill must find CONDUIT-01 on a task of its first order's
    missions (`doing`, the last task its frames showed) and no task of the
    second's taken yet. Anything less passes on the robot's own report of work
    it already holds. `took` is robot-sim's takes as (UTC time, task, mission).
    """
    mission_of = {task: mission for _, task, mission in took}
    gap = []
    if doing is None:
        gap.append(f"{C1} held no task at the kill")
    elif mission_of.get(doing) is None:
        gap.append(f"robot-sim's log names no mission for {C1}'s task {doing[:8]}")
    elif mission_of[doing] not in first:
        gap.append(f"{C1}'s task {doing[:8]} at the kill was not its first order's")
    early = [task for when, task, mission in took if when <= killed_at and mission in second]
    if early:
        gap.append(f"the second order's task {early[0][:8]} was taken before the kill")
    return gap


def scene_verdict(failures: list[str], gap: list[str]) -> str:
    return "FAIL" if failures else ("NOT REACHED" if gap else "PASS")


def completed(ends: dict[str, str]) -> list[str]:
    return [f"{name} {state}" for name, state in ends.items() if state != "ORDER_COMPLETED"]


class Drill:
    """One run's frames, logs, restarts and scene results."""

    def __init__(self, args):
        self.args = args
        self.bearer = token()
        self.w = RestartWorld(still_s=60.0)
        self.robot_log = RobotLog()
        self.fleet_log = FleetLog()
        self.restarts = Restarts(self.w, self.fleet_log, args.sw_instance_id)
        self.touched_before = len(collisions(self.bearer))
        # Only the curve seed has a wait node for each robot; on the others the
        # robots stay at the nodes the stack starts them at.
        self.homes = HOME_ORDER if args.run == "e" else START_ORDER
        self.results: list[tuple[str, str, list[str]]] = []

    def scene(self, name: str, failures: list[str], gap: list[str] = ()) -> None:
        """Records a scene: FAIL on any failure, else NOT REACHED when `gap` says
        why the restart missed the gap the scene is for, else PASS.

        A failure stands even outside the gap: an order lost to a restart is
        lost whenever the kill came.
        """
        verdict = scene_verdict(failures, gap)
        said = list(failures) + [f"not reached: {g}" for g in gap]
        self.results.append((name, verdict, said))
        self.w.say(f"scene {name}: {verdict}" + (" " + "; ".join(said) if said else ""))

    def home(self) -> list[str]:
        f = home(self.w, self.args.timeout, self.homes)
        self.fleet_log.mark()
        return f

    def restart(self, after_start=None) -> tuple[datetime, AfterRestart]:
        """Restarts the fleet and watches the new run's first frames; `after_start` runs once it is up."""
        killed_at = self.restarts.now()
        after = AfterRestart(self.w, self.restarts.killed_ms)
        self.w.after = after
        if after_start:
            after_start()
        hold(self.w, RECLAIM_WATCH_S)
        return killed_at, after

    def settle(self, orders: dict[str, str]) -> dict[str, str]:
        return settle(self.w, orders, self.args.timeout)

    def wait_for_robots(self) -> None:
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline and not (self.w.robot.get(C1) and self.w.robot.get(C2)):
            self.w.pump()
            time.sleep(0.5)
        if not (self.w.robot.get(C1) and self.w.robot.get(C2)):
            sys.exit("FAIL: the fleet's frames carry no CONDUIT-01 and CONDUIT-02: start the stack first")

    def finish(self, f: list[str]) -> int:
        f += took_twice(self.robot_log)
        # A fresh token: a run outlasts the one the drill started with.
        touched = collisions(token())[self.touched_before:]
        for c in touched:
            self.w.say(f"collision {c}")
        if touched:
            f.append(f"{len(touched)} collision(s)")
        f += [f"restart {i + 1} printed no recovery banner"
              for i, b in enumerate(self.restarts.banners) if not b]
        self.scene("whole run", f)
        print()
        print("| scene | result | what went wrong |")
        print("|---|---|---|")
        for name, verdict, failures in self.results:
            print(f"| {name} | {verdict} | {'; '.join(failures)} |")
        passed = all(v == "PASS" for _, v, _ in self.results)
        print("PASS" if passed else "FAIL")
        return 0 if passed else 1


def run_giving_way(d: Drill, f: list[str]) -> None:
    """Scene 3 from the robots standing at the lane's ends, `f` what went wrong
    getting them there."""
    w = d.w
    d.fleet_log.mark()
    link = Link(w)
    m = None
    try:
        orders = {"to Y5": move(w, C1, "Y5")}
        if settle_until(w, lambda: bool(w.robot[C1].get("current_task")), timeout_s=ON_THE_MOVE_S):
            orders["to Y2"] = move(w, C2, "Y2")
            if fade_passing(w, link, NODES["Y3"][1]):
                m = wait_for(w, d.fleet_log, GIVES_WAY)
    finally:
        if link.faded() and (m is None or m.group(1) != w.robot_id(C1)):
            link.back()
    if "to Y2" not in orders:
        ends = settle(w, orders, d.args.timeout)
        d.scene("3 giving way", f + completed(ends),
                [f"the fleet did not dispatch {C1}'s move within {ON_THE_MOVE_S:.0f} s"])
        return
    if m is None or m.group(1) != w.robot_id(C1):
        ends = settle(w, orders, d.args.timeout)
        why = (f"no robot gave way within {DECIDE_S:.0f} s" if m is None else
               f"{w.serial_of.get(m.group(1), m.group(1))} gave way, not {C1}, whose link is held")
        d.scene("3 giving way", f + completed(ends), [why])
        return
    task = m.group(2)
    killed_at, after = d.restart(after_start=link.back)
    ends = d.settle(orders)
    f += after.failures() + completed(ends)
    answered = cancelled_at(task)
    again = d.fleet_log.find(GIVES_WAY)
    gap = []
    if answered is None:
        gap.append(f"the robot never cancelled {task[:8]}: the kill came before the cancel reached it")
    elif answered <= killed_at:
        gap.append(f"the robot cancelled {task[:8]} before the kill")
    if again is not None and again.group(2) == task:
        gap.append(f"the new run asked {task[:8]} to give way again")
    d.scene("3 giving way", f, gap)


def run_e(d: Drill) -> int:
    w = d.w
    payload = declared_payload()

    # 1 named: the second order, named to CONDUIT-01, waits for it across the restart.
    f = d.home()
    taken_by_c2 = set(w.tasks[C2])
    first = carry_named(w, CELLS[C1], payload, C1)
    started = settle_until(w, lambda: bool(w.robot[C1].get("current_task")))
    second = carry_named(w, CELLS[C2], payload, C1)
    hold(w, 2.0)
    if not started:
        f.append(f"{C1} took no task of its first order")
    first_missions, second_missions = order_missions(first), order_missions(second)
    w.pump()
    doing = w.robot[C1].get("current_task")
    killed_at, after = d.restart()
    ends = d.settle({"first": first, "second": second})
    f += after.failures() + completed(ends)
    f += [f"{C2} took task {t[:8]}" for t in sorted(w.tasks[C2] - taken_by_c2)]
    gap = named_gap(d.robot_log.took(), str(doing) if doing else None, killed_at,
                    first_missions, second_missions | order_missions(second))
    d.scene("1 named", f, gap)

    # 2 moved aside: CONDUIT-01's move to a wait node goes on as the fleet's own.
    f = d.home()
    f += completed(settle(w, {"to N1 first": move(w, C1, "N1")}, d.args.timeout))
    d.fleet_log.mark()
    order = move(w, C2, "N1")
    m = wait_for(w, d.fleet_log, MOVED_ASIDE)
    on_it = m is not None and m.group(1) == w.robot_id(C1) and settle_until(
        w, lambda: bool(w.robot[C1].get("current_task")), ON_THE_MOVE_S)
    if not on_it:
        ends = settle(w, {"to N1": order}, d.args.timeout)
        d.scene("2 moved aside", f + completed(ends),
                [f"{C1} was not heard on a move aside within {DECIDE_S:.0f} s"])
    else:
        aside = str(w.robot[C1]["current_task"])
        _, after = d.restart()
        ends = d.settle({"to N1": order})
        f += after.failures() + completed(ends)
        if after.first_task.get(C1) != aside:
            d.scene("2 moved aside", f, [f"{C1} ended its move aside before the new run heard it"])
        else:
            if not after.held_route(C1, aside):
                f.append(f"{C1} was heard on its move aside with no route held for it")
            d.scene("2 moved aside", f)

    # 3 giving way: the cancel that sends a robot aside is not read as a failure.
    # The robot answers a cancel within milliseconds of the fleet deciding it,
    # far inside the time the drill takes to read the decision, so CONDUIT-01's
    # link goes deaf on its way into the middle of the lane: its reports still
    # reach the fleet, which decides on them, but the cancel waits in the link
    # until the new run is up, as one sent over a wireless link fading on its
    # way down does. A link faded both ways would keep the fleet from hearing
    # the robot on its move, and the fleet has no robot it cannot hear give way.
    # What the fleet makes of a robot that does not answer meanwhile is scene
    # 4's, and is not counted here.
    #
    # The robots meet on a lane with no way round, sent from its two ends past
    # each other, each to the node short of the other's end: each holds the
    # three nodes of its release window and they wait for each other in the
    # middle, whichever the fleet dispatches first. Sent to the other's end, a
    # robot finds the other standing idle on its way, and the fleet moves that
    # one aside before its own order comes. CONDUIT-01 goes first and CONDUIT-02
    # once the fleet has dispatched it, so CONDUIT-02 waits from its first node
    # and CONDUIT-01, which waits less, is the one asked. Both sent at once land
    # in one tick or two by chance, and in two the first holds its whole way and
    # the other waits for it.
    f = d.home()
    if not has_link(w):
        d.scene("3 giving way", f, [NO_LINK])
        return d.finish(d.home())
    far = try_move(w, C2, "Y6")
    if far is None:
        d.scene("3 giving way", f, [NO_LANE])
    else:
        f += completed(settle(w, {"to Y6 first": far}, d.args.timeout))
        f += home(w, d.args.timeout, LANE_ENDS)
        run_giving_way(d, f)

    # 4 unanswered: the dispatch held for CONDUIT-01 goes to no other robot.
    f = d.home()
    if not has_link(w):
        d.scene("4 unanswered", [], [NO_LINK])
        return d.finish(d.home())
    link = Link(w)
    taken_by_c2 = set(w.tasks[C2])
    # Its own log: the run's whole one stays marked from the start for `finish`.
    scene_log = RobotLog()
    link.fade()
    back_at: list[datetime] = []

    def link_back() -> None:
        link.back()
        back_at.append(naive_utc(datetime.now(timezone.utc)))

    m = None
    try:
        order = carry(w, CELLS[C1], payload)
        m = wait_for(w, d.fleet_log, NO_ANSWER)
    finally:
        if m is None or m.group(2) != w.robot_id(C1):
            link.back()
    if m is None or m.group(2) != w.robot_id(C1):
        ends = settle(w, {"cell 1": order}, d.args.timeout)
        d.scene("4 unanswered", f + completed(ends),
                [f"the fleet held no dispatch for {C1} within {DECIDE_S:.0f} s"])
    else:
        held = m.group(1)
        _, after = d.restart(after_start=link_back)
        ends = d.settle({"cell 1": order})
        f += after.failures() + completed(ends)
        f += [f"{C2} took task {t[:8]}" for t in sorted(w.tasks[C2] - taken_by_c2)]
        f += took_twice(scene_log)
        gap = [] if took_after(scene_log, held, back_at[0]) else [
            f"the dispatch {held[:8]} the killed run held never reached {C1} once its link was back"]
        d.scene("4 unanswered", f, gap)
    return d.finish(d.home())


def run_charge(d: Drill) -> int:
    w = d.w
    charging = Charging(C1)

    # 6 charging: the fleet restarted with CONDUIT-01 charging at K1.
    f: list[str] = []
    if not settle_until(w, lambda: charging(w.robot[C1]), timeout_s=180):
        d.scene("6 charging", [], [f"{C1} never stood charging at K1 within 180 s"])
        return d.finish([])
    _, after = d.restart()
    at_w1 = settle_until(
        w, lambda: distance(w.robot[C1], C1_WAIT) < AT_M and not w.robot[C1].get("current_task"),
        timeout_s=900)
    f += after.failures() + after.raised(CHARGE_BROKEN)
    if not at_w1:
        f.append(f"{C1} never reached W2 after its charge: at ({w.robot[C1]['x']:.1f}, {w.robot[C1]['y']:.1f})")
    d.scene("6 charging", f)

    # 5 to charge: CONDUIT-01's way back to K1 goes on as the fleet's own.
    # The fleet is restarted only with the work area clear: a robot standing in
    # it other than to charge, on its way to or from its charger or faulted
    # there, holds CONDUIT-01 out of it restart or none, and the scene could not
    # tell the restart's doing from the traffic's.
    f = []
    blocked: set[str] = set()
    blocked_since: list[float] = []

    def ready() -> bool:
        if not on_its_way_to_charge(w.robot[C1], C1):
            return False
        others = in_the_way(w, C1)
        if not others:
            return True
        blocked.update(others)
        blocked_since[:] = blocked_since or [time.monotonic()]
        return time.monotonic() - blocked_since[0] > DECIDE_S

    if not settle_until(w, ready, timeout_s=600):
        d.scene("5 to charge", [], [f"{C1} was not seen on its way to K1 within 600 s"])
        return d.finish([])
    if in_the_way(w, C1):
        d.scene("5 to charge", [], [f"{', '.join(sorted(blocked))} stood in the work area on "
                                    f"{C1}'s way to K1 for {DECIDE_S:.0f} s"])
        return d.finish([])
    going = str(w.robot[C1]["current_task"])
    _, after = d.restart()
    charging = Charging(C1)
    charged = settle_until(w, lambda: charging(w.robot[C1]), timeout_s=300)
    if after.held_by.get(C1):
        # What follows from traffic holding it is no restart's to answer for.
        d.scene("5 to charge", after.failures(), [
            f"the new run's traffic held {C1} for {', '.join(sorted(after.held_by[C1]))}"])
        return d.finish([])
    f += after.failures() + after.raised(CHARGE_BROKEN)
    if after.first_task.get(C1) != going:
        d.scene("5 to charge", f, [f"{C1} ended its way to K1 before the new run heard it"])
        return d.finish([])
    if not after.held_route(C1, going):
        f.append(f"{C1} was heard on its way to K1 with no route held for it")
    if not charged:
        f.append(f"{C1} never stood charging at K1 after the restart")
    d.scene("5 to charge", f)
    return d.finish([])


def run_memory(d: Drill) -> int:
    """Scene 7: a charge CONDUIT-02 stopped is remembered across a restart."""
    w = d.w
    charge = http("GET", f"{FLEET_HTTP}/policy/applied", token())["policy"]["charge"]
    low, target = float(charge["low_soc"]), float(charge["target_soc"])
    stopped_on = CHARGER_OF["K2"]

    # 7-1 stopped: its charge stops on no current, and the fleet is restarted
    # within the wait that follows.
    charging = Charging(C2)
    if not settle_until(w, lambda: charging(w.robot[C2]) and float(w.robot[C2]["battery"]) <= MEMORY_START_SOC,
                        timeout_s=600):
        d.scene("7-1 stopped", [], [f"{C2} was not seen charging at K2 at or below "
                                    f"{MEMORY_START_SOC} within 600 s"])
        return d.finish([])
    robot = w.robot_id(C2)
    sim_cause(robot, "charger_no_current", {})
    try:
        stood = (settle_until(w, lambda: (robot, NO_CURRENT) in w.standing, 60)
                 and settle_until(w, lambda: (robot, STOPPED) in w.standing, 30))
    finally:
        sim_cause(robot, "charger_no_current", None)
    if not stood:
        d.scene("7-1 stopped", [f"{C2}'s charge was not read as stopped: no {NO_CURRENT} "
                                f"then {STOPPED} within 90 s"])
        return d.finish([])
    stopped_at = time.monotonic()
    params = w.alarm_params.get((robot, STOPPED), {})
    f = [] if params.get("charger") == stopped_on else [
        f"{STOPPED} named the charger {params.get('charger')}, not {stopped_on}"]
    d.scene("7-1 stopped", f)
    up: list[float] = []
    killed_at = time.monotonic()
    _, after = d.restart(after_start=lambda: up.append(time.monotonic()))
    end = up[0] + wait_left_s(float(params.get("wait_s", 0)), killed_at - stopped_at)

    # 7-2 alarm: the new run stands the stopped charge again, on the same charger.
    f = after.failures()
    seen = after.alarms_seen.get((C2, STOPPED))
    if seen is None:
        f.append(f"the new run did not stand {STOPPED} on {C2} within {RECLAIM_WATCH_S:.0f} s")
    elif seen.get("charger") != stopped_on:
        f.append(f"the new run's {STOPPED} named the charger {seen.get('charger')}, not {stopped_on}")
    d.scene("7-2 alarm", f)

    # 7-3 wait: CONDUIT-02 is sent to charge again only once the wait is over.
    sent: dict = {}

    def sent_or_over() -> bool:
        to = charge_charger(w.robot[C2])
        if to:
            sent.update(at=time.monotonic(), to=to,
                        other_free=distance(w.robot[C1], CHARGERS[C1][1]) > AT_M)
            return True
        return time.monotonic() > end + SENT_LATE_S

    settle_until(w, sent_or_over, timeout_s=max(0.0, end + SENT_LATE_S - time.monotonic()) + 5)
    f, gap = sent_verdict(sent.get("at"), end, float(w.robot[C2]["battery"]) < low)
    d.scene("7-3 wait", f, gap)
    if not sent:
        return d.finish([])

    # 7-4 other charger: sent to the other one when it was free.
    d.scene("7-4 other charger", *charger_verdict(sent["to"], stopped_on, sent["other_free"]))

    # 7-5 cleared: a full charge at the charger it was sent to clears the
    # stopped charge.
    full = FullCharge(sent["to"], target)
    cleared = settle_until(
        w, lambda: cleared_after_full_charge(full, w.robot[C2], (robot, STOPPED) in w.standing),
        timeout_s=900)
    if cleared:
        f = []
    elif full.seen:
        f = [f"{STOPPED} still stood on {C2} after it charged to {target} at {sent['to']}"]
    else:
        f = [f"{C2} was not seen charged to {target} at {sent['to']} within 900 s: at "
             f"({w.robot[C2]['x']:.1f}, {w.robot[C2]['y']:.1f}), battery {float(w.robot[C2]['battery']):.3f}"]
    d.scene("7-5 cleared", f)
    return d.finish([])


def run_door(d: Drill) -> int:
    """The door scene, with the way round the door off so DA to DB runs through it."""
    with WayRound():
        return run_door_scene(d)


def run_door_scene(d: Drill) -> int:
    w = d.w

    # 8 left open: door_left_open stands again in the new run.
    f = d.home()
    door("DELETE", "stuck_open", d.bearer)
    ends = settle(w, {"to DA": move(w, C2, "DA")}, d.args.timeout)
    f += completed(ends)
    d.fleet_log.mark()
    door("PUT", "stuck_open", d.bearer)
    order = move(w, C2, "DB")
    m = wait_for(w, d.fleet_log, NOT_CLOSED)
    if m is None:
        door("DELETE", "stuck_open", d.bearer)
        ends = settle(w, {"to DB": order}, d.args.timeout)
        d.scene("8 left open", f + completed(ends),
                [f"the fleet never heard {DOOR} left open within {DECIDE_S:.0f} s"])
        return d.finish(d.home())
    _, after = d.restart()
    stands = settle_until(w, lambda: after.new_run() and (DOOR, LEFT_OPEN) in w.standing,
                          timeout_s=RECLAIM_WATCH_S)
    ends = d.settle({"to DB": order})
    f += after.failures() + completed(ends)
    if not stands:
        f.append(f"{LEFT_OPEN} not standing against {DOOR} in the new run")
    door("DELETE", "stuck_open", d.bearer)
    ends = d.settle({"back to DA": move(w, C2, "DA")})
    f += completed(ends)
    if not settle_until(w, lambda: (DOOR, LEFT_OPEN) not in w.standing, timeout_s=10):
        f.append(f"{LEFT_OPEN} still standing after a pass that closed the door")
    d.scene("8 left open", f)
    return d.finish(d.home())


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--run", choices=("e", "charge", "memory", "door"), required=True,
                        help="which seed's scenes the stack is set up for")
    parser.add_argument("--timeout", type=float, default=300, help="for each scene's orders, s")
    parser.add_argument("--sw-instance-id", default="",
                        help="the install the stack's fleet names (-SwInstanceId), if it was given one")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    left = http("GET", f"{FLEET_HTTP}/missions/held", token()) or []
    if left:
        sys.exit(f"FAIL: {len(left)} mission(s) held from before: settle them first")
    # A run's fleet logs are kept by restart number: the last run's would pass
    # for this one's past its last restart.
    for stale in STACK.glob("fleet-restart-*"):
        stale.unlink()
    d = Drill(args)
    d.wait_for_robots()
    misplaced = resting_out_of_the_way(d.w, args.run)
    if misplaced:
        sys.exit(f"FAIL: {misplaced}")
    return {"e": run_e, "charge": run_charge, "memory": run_memory, "door": run_door}[args.run](d)


if __name__ == "__main__":
    sys.exit(main())
