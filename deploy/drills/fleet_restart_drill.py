"""The fleet restart drill: the fleet killed mid-flight and started again on the same ledger, through the real Solution, fleet and robot-sim.

The fleet brings back after a restart what its order ledger holds and takes
the rest from the robots' reports (See ADR-051). Some of what it decided no
robot can report: an order named to a robot that has not started it, a move
the fleet sent a robot outside any order, a task it cancelled to send the
robot elsewhere, a dispatch it holds for a robot it cannot hear, an alarm a
robot reported once. Each scene kills the fleet with one of these under way and
starts it again (`run-local-stack.ps1 -RestartFleet`), Solution and robot-sim
running on. The scenes need three seeds, a stack started afresh for each run:

--run e, the curve seed, each scene starting with the robots idle at its wait
nodes, CONDUIT-01 at W2 and CONDUIT-02 at W1:

  1 named       CONDUIT-01 is sent cell 1's pick and drop, and while it works
                cell 2's, named to it as well; the fleet is restarted with the
                second not started: CONDUIT-01 carries both, CONDUIT-02, idle
                at W1 by cell 2, takes neither
  2 moved aside CONDUIT-01 is sent to N1 to stand idle there, in the work
                area, and CONDUIT-02 to N1 after it; the fleet is restarted
                once CONDUIT-01 reports the move aside the fleet sent it: the
                move goes on as the fleet's own, its route held by traffic,
                and CONDUIT-02 reaches N1
  4 unanswered  CONDUIT-01's link fades and an order for cell 1 comes in; the
                fleet is restarted once it holds the unanswered dispatch for
                CONDUIT-01, and the link comes back with the new run up: the
                order goes to no other robot and no task is taken twice

A robot asked to give way across a restart (3) is no scene here. The two
robots face each other with no way round only when both take their work in one
tick: one still idle when the other is sent stands in its way, holding the
lane it stands in both ways, and the fleet moves it aside in that same tick,
before the two can face (ADR-103). Orders sent through the Solution land in
one tick by chance, so a pass or a miss would say nothing of the restart. The fleet's tests cover it instead: the
traffic bench's facing_no_way_round (TC-12) has the two face and one give way,
and a_cancel_to_give_way_answered_after_a_restart_is_not_a_failure has the new
run read the robot's late answer as giving way and move it to its wait node.

--run route, the curve seed again, the robots idle at their wait nodes: the
fleet is killed with CONDUIT-01 driving cell 1's pick, past its first node, and
started again on the same ledger (See ADR-051, ADR-113):

  9 not in the ledger  the task's route is taken out of the ledger, wherever it is kept, while the
                fleet is down, as a kill between the dispatch and its commit
                leaves it: the new run asks CONDUIT-01 for its route, takes
                it back from the answer and holds the very route it was sent,
                with no pause, no cancel, no answer dropped, no release
                CONDUIT-01 drops for another route and no
                robot_route_unconfirmed
  10 in the ledger     the same with the route left in: the new run holds it
                from the ledger, neither asking nor taking it back

--run priority, the curve seed again, both robots on an order of their own and
four more waiting for a robot, all normal (See ADR-114):

  11 priority   the third is made urgent by its upstream (ChangeOrderPriority)
                and the fourth high by a Manager (POST /orders/{id}/priority),
                a change of an order a robot has is refused both ways, the
                second is made high by its upstream, then low by the Manager,
                and the fleet is restarted with the four still waiting: the new
                run reads each order's level and who set it as they were, sends
                them out third, fourth, first, second, and the ledger holds one
                PriorityChanged for each change, with the person for the
                Manager's; the upstream's change of the third asked anew is
                accepted and adds none, and its message about the second sent
                again, before the restart and after it, leaves the Manager's.
                The work area takes one robot at a time, so the one in it
                carries the four one after another and CONDUIT-02's own order
                waits for them: hence the longer --timeout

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
    7-6 not unfit      restarted with CONDUIT-02 at or below the fleet's low
                       SoC and no charger given to it, the new run never stands
                       robot_charge_held_unfit on it: it is fitted for both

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
a robot that ends the move before the new run hears it (2, 5), a held dispatch
that never reaches CONDUIT-01 once its link is back (4: the link's relay holds what the dead fleet sent, and whether it passes it
on after the fleet's broker went with the fleet is what the scene shows).

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill -WorkDone stay -DriveLimits
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -Signal deploy/robot-sim/signal-dev.toml -SwInstanceId <install id>
  python deploy/drills/fleet_restart_drill.py --run e --sw-instance-id <install id>

  (the same seed and stack, with -ResetLedger again)
  python deploy/drills/fleet_restart_drill.py --run route --sw-instance-id <install id>

  (the same seed and stack, with -ResetLedger again)
  python deploy/drills/fleet_restart_drill.py --run priority --timeout 900 --sw-instance-id <install id>

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -ChargeDrill -SecondWaitNode -WhenDone wait_node
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -RobotModels dev-amr-charge.toml,dev-amr-contactor.toml -RobotStarts ",3:20" -SwInstanceId <install id>
  python deploy/drills/fleet_restart_drill.py --run charge --sw-instance-id <install id>

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -ChargeDrill -SecondWaitNode -WhenDone wait_node
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -RobotModels dev-amr-contactor.toml,dev-amr-charge-memory.toml -RobotStarts "3:23" -SwInstanceId <install id>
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
import json
import math
import re
import secrets
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request
import uuid
from datetime import datetime, timezone

from door_drill import DOOR, LEFT_OPEN, RobotLog, WayRound, door
from drive_limits_drill import FLEET_HTTP, SOLUTION, http, token
from link_loss_drill import (
    C1, C2, CELLS, HOME_ORDER, ROBOT_SIM, START_ORDER, Link, World, carry, collisions,
    declared_payload, home, hold, move, settle, took_twice,
)
from drill_common import psql
from robot_sim_orders import REPO, STACK, grpc

TASK_MISMATCH = "robot_task_mismatch"
DRIVE_STALLED = "robot_drive_stalled"
# What a restart in a charge must not leave: the charge stopped, failed or
# taken for one people ended.
CHARGE_BROKEN = ("robot_charge_stopped", "robot_charge_failed", "robot_pulled_off_charger")
MOVED_ASIDE = re.compile(r"moving an idle robot out of the way robot=(\S+)")
NO_ANSWER = re.compile(r"no answer to a dispatch: held for the robot until it is heard task=(\S+) robot=(\S+)")
NOT_CLOSED = re.compile(r"a robot drove through a door and could not get it closed")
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
HELD_UNFIT = "robot_charge_held_unfit"
# The order levels of order.proto's `OrderPriority`, as the frames carry them.
LOW, NORMAL, HIGH, URGENT = 0, 1, 2, 3
# The SoC at or below which the memory run stops CONDUIT-02's charge: just
# begun, so the wait after it ends with the SoC below the fleet's low SoC.
MEMORY_START_SOC = 0.36
# How far below the fleet's low SoC a robot is when it reads low past doubt, 0 - 1.
LOW_ENOUGH = 0.003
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
# The fleet's alarm for a route it could not take back from the robot within
# its grace: what the route run must never see.
ROUTE_UNCONFIRMED = "robot_route_unconfirmed"
# The fleet's line for a route it took back from the robot's answer.
TAKEN_BACK = re.compile(r"route taken back from the robot that drives it robot=(\S+) task=(\S+)")
# The fleet's lines for an answer it dropped: one that does not fit the robot's
# frame, and, logged only at debug, one about other work than the robot's now.
ANSWER_DROPPED = re.compile(
    r"a route answer (?:does not fit the name the robot gives, the try the fleet holds or the "
    r"layout: dropped, asked again|about other work than the robot reports now is dropped) "
    r"robot=(\S+) task=(\S+)")
# robot-sim's line for its answer to the fleet's question about its route.
SAID_ROUTE = re.compile(r"fleet link: said the route held for task (\S*) \((\d+) nodes\)")
# robot-sim's line for a release it dropped, naming another route than the one
# it holds: one is a release lost until the fleet sends it again.
DROPPED_RELEASE = re.compile(r"fleet link: dropped a release of task (\S+) for route")
# The fleet's line for a release it sends again to a robot that says it holds
# less: every second while the robot does not take it.
SENT_AGAIN = re.compile(r"a robot holds less of its route than released: sent again robot=(\S+)")
# How many sends again of a release the route run lets pass after a restart:
# one or two are a release lost on the way, more a robot that drops what the
# fleet sends.
SENT_AGAIN_MAX = 2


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
        # Each order as the newest frame lists it, by the id its upstream submitted it
        # under, which is the one an order service answers; whether it still waits for
        # a robot; and the frame that first showed it does not, by its wall time, s.
        self.orders: dict[str, dict] = {}
        self.waits: dict[str, bool] = {}
        self.went: dict[str, float] = {}

    def _orders(self, t: float, frame: dict) -> None:
        waiting = {str(m["mission_id"]): bool(m.get("waiting_for_robot")) for m in frame.get("missions", [])}
        self.orders = {str(o["external_id"]): o for o in frame.get("orders", [])}
        for order, row in self.orders.items():
            missions = [waiting[str(m)] for m in row.get("mission_ids", []) if str(m) in waiting]
            if not missions:
                continue
            self.waits[order] = any(missions)
            if not self.waits[order]:
                self.went.setdefault(order, t)

    def take(self, t: float, frame: dict) -> None:
        self.wall_ms = max(self.wall_ms, int(frame.get("wall_time_ms") or 0))
        super().take(t, frame)
        if "robots" in frame:
            self._orders(int(frame.get("wall_time_ms") or 0) / 1000, frame)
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
        found = self.matches(pattern)
        return found[0] if found else None

    def matches(self, pattern: re.Pattern) -> list[re.Match]:
        """Every line from the mark on that `pattern` matches, in order."""
        return log_matches(self.path, self.at, pattern)


def log_matches(path, at: int, pattern: re.Pattern) -> list[re.Match]:
    """The lines of the log at `path` from byte `at` on that `pattern` matches,
    colour codes taken out."""
    if not path.exists():
        return []
    with path.open("rb") as f:
        f.seek(at)
        text = f.read().decode("utf-8", errors="replace")
    return [m for m in (pattern.search(ANSI.sub("", line)) for line in text.splitlines()) if m]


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

    def now(self, while_down=None) -> datetime:
        """Kills the fleet, starts it again; the kill's UTC time, naive like the logs'.

        `while_down` runs between the two, with no fleet writing the ledger.
        """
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
        if while_down:
            while_down()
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
        # The first route the new run held for each robot's task, by (robot, task).
        self.first_route: dict[tuple[str, str], list[str]] = {}
        # The robots the new run's traffic held each robot for, named by its
        # drive-stall alarm.
        self.held_by: dict[str, set[str]] = {}
        # Each alarm the new run stood, by (robot, code), with its parameters
        # the first time.
        self.alarms_seen: dict[tuple[str, str], dict] = {}
        # Each robot's battery in the frames that list chargers and give it none.
        self.uncharged: dict[str, list[float]] = {}
        # Each order in the first frame of the new run that listed it: its level, who
        # set that, and whether it waited for a robot.
        self.orders: dict[str, tuple] = {}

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
        for order, row in self.w.orders.items():
            self.orders.setdefault(order, (row.get("priority"), row.get("priority_by"), self.w.waits.get(order)))
        chargers = frame.get("chargers") or []
        taken = {str(c.get("robot_id")) for c in chargers}
        for serial, r in self.w.robot.items():
            if chargers and str(r["robot_id"]) not in taken and not math.isnan(soc(r)):
                self.uncharged.setdefault(serial, []).append(soc(r))
            if r.get("paused"):
                self.paused.add(serial)
            task = r.get("current_task")
            if not task:
                continue
            self.first_task.setdefault(serial, str(task))
            if r.get("route"):
                self.routed.setdefault(serial, set()).add(str(task))
                self.first_route.setdefault((serial, str(task)), list(r["route"]))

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


def soc(r: dict) -> float:
    """The robot's battery, 0 - 1; NaN, below and above nothing, when the frame says none."""
    battery = r.get("battery")
    return math.nan if battery is None else float(battery)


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


def unfit_verdict(uncharged: list[float], low: float, raised: list[str]) -> tuple[list[str], list[str]]:
    """Failures and gaps for a robot fitted for every charger, by its battery in the
    new run's frames that gave it no charger, `uncharged`, and the times it was named
    unfit for them, `raised`. The new run could go wrong only while it learned what
    the robot carries, so the first of those frames is the one that has to be low."""
    if raised:
        return raised, []
    if not uncharged:
        return [], ["no frame of the new run showed it with no charger given to it"]
    if uncharged[0] > low:
        return [], [f"its battery was {uncharged[0]:.3f}, above the low SoC {low}, when the new run first saw it"]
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
        battery = soc(r)
        if math.isnan(battery):
            return False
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


def has_link(w: World) -> bool:
    """Whether CONDUIT-01 reports a link the drill can fade."""
    return (w.robot[C1].get("link") or {}).get("signal_dbm") is not None


NO_LINK = f"{C1} reports no link: start the stack with -Signal deploy/robot-sim/signal-dev.toml"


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

    # What takes the frames in.
    world = RestartWorld

    def __init__(self, args):
        self.args = args
        self.bearer = token()
        self.w = self.world(still_s=60.0)
        self.robot_log = RobotLog()
        self.fleet_log = FleetLog()
        self.restarts = Restarts(self.w, self.fleet_log, args.sw_instance_id)
        self.touched_before = len(collisions(self.bearer))
        # Only the curve seed has a wait node for each robot; on the others the
        # robots stay at the nodes the stack starts them at.
        self.homes = HOME_ORDER if args.run in ("e", "route", "priority") else START_ORDER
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

    def restart(self, after_start=None, while_down=None) -> tuple[datetime, AfterRestart]:
        """Restarts the fleet and watches the new run's first frames; `while_down`
        runs with the fleet down, `after_start` once it is up."""
        killed_at = self.restarts.now(while_down)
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


# Takes the route out of one task of an order's missions in the fleet's ledger,
# the rest of each mission as it was: what a fleet killed between the dispatch
# and its commit leaves. Returns the orders changed.
STRIP_ROUTE = """
UPDATE ledger.orders o SET missions = COALESCE((
    SELECT jsonb_agg(jsonb_set(m, '{{dag,tasks}}', COALESCE((
        SELECT jsonb_agg(CASE WHEN t->>'id' = '{task}' THEN t - 'route' ELSE t END)
        FROM jsonb_array_elements(m->'dag'->'tasks') t), '[]'::jsonb)))
    FROM jsonb_array_elements(o.missions) m), '[]'::jsonb)
WHERE EXISTS (SELECT 1 FROM jsonb_array_elements(o.missions) m,
              jsonb_array_elements(m->'dag'->'tasks') t
              WHERE t->>'id' = '{task}' AND t ? 'route')
RETURNING o.order_id
"""


# The way each robot may be driving, which the fleet keeps by the robot as well, in the
# same tick: left there, the new run has the route from it and asks nobody.
STRIP_WAY = """
DELETE FROM ledger.fleet_state WHERE kind = 'unheard_way' AND body->>'task' = '{task}' RETURNING robot_id
"""


def strip_route(task: str) -> int:
    """Takes `task`'s route out of the stack's fleet ledger; the places it was in, 0 unless it was
    in both. Only with the fleet down: a running fleet writes the route back."""
    def taken(query: str) -> int:
        done = psql("probe-timescale", "probe_fleet", query.format(task=uuid.UUID(task)))
        return len([line for line in done.splitlines() if re.fullmatch(r"[0-9a-f-]{36}", line)])
    orders, ways = taken(STRIP_ROUTE), taken(STRIP_WAY)
    return orders + ways if orders and ways else 0


def route_verdict(strip: bool, stripped: int, before: list[str], after: list[str] | None,
                  said: int, taken_back: int, answers_dropped: int, dropped: int,
                  sent_again: int, alarms: set[str],
                  cancelled: bool) -> tuple[list[str], list[str]]:
    """What a route scene found: the failures, and why it missed its gap.

    With the route taken out of the ledger (`strip`) the new run is to ask the
    robot, take its answer and hold the very route it was sent; with the route
    left in, to hold it from the ledger without asking. Either way the robot
    keeps its task, no answer of it is dropped, no release is lost to a route
    the robot does not hold and no alarm says the route could not be confirmed.
    """
    failures, gap = [], []
    if strip and stripped == 0:
        gap.append("the ledger held no route for the task to take out")
    if strip and said == 0:
        failures.append(f"the fleet never asked {C1} for its route")
    if strip and taken_back == 0:
        failures.append(f"the fleet never took the route back from {C1}'s answer")
    if not strip and said:
        failures.append(f"the fleet asked {C1} {said} time(s) for a route its ledger held")
    if not strip and taken_back:
        failures.append(f"the fleet took back from {C1} a route its ledger held")
    if answers_dropped:
        failures.append(f"the fleet dropped {answers_dropped} answer(s) of {C1} about its route")
    if after is None:
        failures.append("the new run held no route for the task")
    elif after != before:
        failures.append(f"the new run held {'-'.join(after)}, not the route sent ({'-'.join(before)})")
    if dropped:
        failures.append(f"{C1} dropped {dropped} release(s) for another route")
    if sent_again > SENT_AGAIN_MAX:
        failures.append(f"the fleet sent a release again {sent_again} times")
    if ROUTE_UNCONFIRMED in alarms:
        failures.append(f"{ROUTE_UNCONFIRMED} raised on {C1}")
    if cancelled:
        failures.append(f"{C1}'s task was cancelled across the restart")
    return failures, gap


def driving_routed(r: dict) -> bool:
    """Whether a robot drives a task the fleet holds a route of two nodes or more for."""
    return (bool(r.get("current_task")) and len(r.get("route") or []) >= 2
            and r.get("run_state") == "Navigating")


def run_route(d: Drill) -> int:
    w = d.w
    payload = declared_payload()
    robot_sim_log = STACK / "robot-sim.log"
    for name, strip in (("9 route not in the ledger", True), ("10 route in the ledger", False)):
        f = d.home()
        scene_log = RobotLog()
        sim_at = robot_sim_log.stat().st_size if robot_sim_log.exists() else 0
        order = carry_named(w, CELLS[C1], payload, C1)
        if not settle_until(w, lambda: driving_routed(w.robot[C1]), DECIDE_S):
            ends = d.settle({name: order})
            d.scene(name, f + completed(ends),
                    [f"{C1} was not seen driving a routed task within {DECIDE_S:.0f} s"])
            continue
        # Past its first node, so the route the new run holds is told from one
        # planned anew from where the robot stands.
        hold(w, 2.0)
        w.pump()
        task = str(w.robot[C1]["current_task"])
        before = list(w.robot[C1].get("route") or [])
        stripped: list[int] = []
        _, after = d.restart(while_down=(lambda: stripped.append(strip_route(task))) if strip else None)
        ends = d.settle({name: order})
        f += after.failures() + completed(ends)
        if after.first_task.get(C1) != task:
            d.scene(name, f, [f"{C1} ended its task before the new run heard it"])
            continue
        robot = w.robot_id(C1)
        said = sum(1 for m in log_matches(robot_sim_log, sim_at, SAID_ROUTE) if m.group(1) == task)
        dropped = sum(1 for m in log_matches(robot_sim_log, sim_at, DROPPED_RELEASE)
                      if m.group(1) == task)
        sent_again = sum(1 for m in d.fleet_log.matches(SENT_AGAIN) if m.group(1) == robot)
        taken_back = sum(1 for m in d.fleet_log.matches(TAKEN_BACK) if m.groups() == (robot, task))
        answers_dropped = sum(1 for m in d.fleet_log.matches(ANSWER_DROPPED) if m.group(1) == robot)
        alarms = {code for (who, code) in after.alarms_seen if who == C1}
        cancelled = any(t == task and what == "cancelled" for _, t, what in scene_log.lines())
        failures, gap = route_verdict(strip, stripped[0] if stripped else 0, before,
                                      after.first_route.get((C1, task)), said, taken_back,
                                      answers_dropped, dropped, sent_again, alarms, cancelled)
        w.say(f"{name}: asked {said}, taken back {taken_back}, answers dropped {answers_dropped}, "
              f"releases dropped {dropped}, sent again {sent_again}, "
              f"route before {'-'.join(before)}, after {'-'.join(after.first_route.get((C1, task), []))}")
        d.scene(name, f + failures, gap)
    return d.finish(d.home())


def order_verdict(went: dict[str, float], expected: list[str]) -> list[str]:
    """What is wrong with the order the orders went to robots in: `went`, each one's
    time, against `expected`, by name. Two that went in one tick went in no order."""
    never = [name for name in expected if name not in went]
    if never:
        return [f"{', '.join(never)} never went to a robot"]
    late = [f"{first} went {went[first] - went[second]:.1f} s after {second}"
            for i, first in enumerate(expected) for second in expected[i + 1:] if went[first] > went[second]]
    return late


def ask_priority(external_id: str, level: int, message_id: str | None = None) -> dict:
    """The upstream's change of the order it submitted under `external_id`; the same
    message again when `message_id` is one it sent before."""
    return grpc("ChangeOrderPriority", {
        "envelope": {"message_id": message_id or str(uuid.uuid4())}, "external_id": external_id,
        "priority": level})


def set_priority(order: str, level: int, bearer: str) -> tuple[int, dict]:
    """A person's change of `order`; the status answered and its body."""
    request = urllib.request.Request(
        f"{FLEET_HTTP}/orders/{order}/priority", json.dumps({"priority": level}).encode(),
        {"content-type": "application/json", "authorization": f"Bearer {bearer}"}, method="POST")
    try:
        with urllib.request.urlopen(request, timeout=10) as answer:
            return answer.status, json.loads(answer.read() or b"{}")
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read() or b"{}")


class Manager:
    """A Solution account of the role Manager, made for the run and deleted after it."""

    def __init__(self):
        self.users = f"{SOLUTION}/api/v1/users"
        name, password = f"drill-manager-{int(time.time())}", secrets.token_urlsafe(18)
        self.id = http("POST", self.users, self._developer(),
                       {"username": name, "password": password, "role": "Manager"})["id"]
        self.bearer = http("POST", f"{SOLUTION}/api/v1/auth/login",
                           body={"username": name, "password": password})["fleet_token"]

    @staticmethod
    def _developer() -> str:
        return http("POST", f"{SOLUTION}/api/v1/auth/login",
                    body={"username": "developer", "password": "developer"})["access_token"]

    def delete(self) -> None:
        http("DELETE", f"{self.users}/{self.id}", self._developer())


def priority_events(order: str) -> list[dict]:
    """The ledger's PriorityChanged events of `order`, oldest first: what changed, by
    which way (`by`), and the person when one did."""
    query = ("SELECT json_build_object('body', body, 'sub', actor_sub, 'role', actor_role) "
             f"FROM ledger.order_events WHERE order_id = '{uuid.UUID(order)}' "
             "AND kind = 'PriorityChanged' ORDER BY seq")
    return [json.loads(line) for line in psql("probe-timescale", "probe_fleet", query).splitlines() if line]


def ask_after_restart(w: RestartWorld, second: str, third: str, message: str) -> tuple[list[str], list[str]]:
    """The upstream's two requests of the new run: the level the third has asked anew,
    and its message about the second sent again. What was refused, and what was not sent.

    The third's is sent whether or not it still waits: a level an order has already is
    granted a robot's order too. The second's says nothing of an order a robot has."""
    refused, unsent = [], []
    answer = ask_priority(third, URGENT)
    w.say(f"the upstream's change asked again after the restart: {answer}"
          + (" (a robot had it by then)" if third in w.went else ""))
    if not answer.get("accepted"):
        refused.append(f"the upstream's change asked again was refused: {answer}")
    if second in w.went:
        unsent.append("the second went to a robot before the upstream's message was sent again after the restart")
        return refused, unsent
    answer = ask_priority(second, HIGH, message)
    w.say(f"the upstream's message about the second sent again after the restart: {answer}")
    if not answer.get("accepted"):
        refused.append(f"the upstream's message sent again after the restart was refused: {answer}")
    return refused, unsent


def run_priority(d: Drill) -> int:
    w = d.w
    f = d.home()
    payload = declared_payload()
    manager = Manager()
    try:
        return priority_scene(d, f, payload, manager)
    finally:
        manager.delete()


def priority_scene(d: Drill, f: list[str], payload: str, manager: Manager) -> int:
    """Scene 11, from the robots at home; `f` is what went wrong on the way there."""
    name = "11 priority"
    w = d.w
    busy = {serial: carry_named(w, CELLS[serial], payload, serial) for serial in (C1, C2)}
    if not settle_until(w, lambda: all(o in w.went for o in busy.values()), DECIDE_S):
        d.scene(name, f, [f"the robots were not both at work within {DECIDE_S:.0f} s"])
        return d.finish([])
    names = ["first", "second", "third", "fourth"]
    orders = {n: carry(w, CELLS[c], payload) for n, c in zip(names, (C1, C2, C1, C2))}
    every = busy | orders

    def waiting() -> bool:
        return all(w.waits.get(o) for o in orders.values()) and not any(o in w.went for o in orders.values())

    if not settle_until(w, waiting, 10):
        d.settle(every)
        d.scene(name, f, ["the four orders were not seen waiting for a robot together"])
        return d.finish([])

    # The console and the ledger know an order by the fleet's own id.
    own = {n: str(w.orders[o]["order_id"]) for n, o in every.items()}
    second, third, taken = orders["second"], orders["third"], busy[C1]
    answer = ask_priority(third, URGENT)
    w.say(f"the third made urgent by its upstream: {answer}")
    if not answer.get("accepted"):
        f.append(f"the upstream's change was refused: {answer}")
    answered = set_priority(own["fourth"], HIGH, manager.bearer)
    w.say(f"the fourth made high by a Manager: {answered}")
    if answered[0] != 200:
        f.append(f"the Manager's change was refused: {answered}")
    # The upstream did not hear its answer and sends the message again, a person
    # having set the order otherwise in between.
    message = str(uuid.uuid4())
    answer = ask_priority(second, HIGH, message)
    answered = set_priority(own["second"], LOW, manager.bearer)
    w.say(f"the second made high by its upstream: {answer}; then low by a Manager: {answered}")
    if not answer.get("accepted") or answered[0] != 200:
        f.append(f"the two changes of the second were not both taken: {answer} {answered}")
    answer = ask_priority(second, HIGH, message)
    w.say(f"the upstream's message about the second sent again: {answer}")
    if not answer.get("accepted"):
        f.append(f"the upstream's message sent again was refused: {answer}")
    if len(priority_events(own["second"])) != 2:
        f.append(f"the upstream's message sent again changed the second: {priority_events(own['second'])}")
    answer = ask_priority(taken, URGENT)
    w.say(f"an order a robot has, by its upstream: {answer}")
    if answer.get("accepted") or answer.get("refusal") != "PRIORITY_REFUSAL_ASSIGNED":
        f.append(f"the upstream's change of an order a robot has was not refused as assigned: {answer}")
    answered = set_priority(own[C1], URGENT, manager.bearer)
    w.say(f"an order a robot has, by a Manager: {answered}")
    if answered[0] != 409 or answered[1].get("reason_code") != "fleet.order_assigned":
        f.append(f"the Manager's change of an order a robot has was not refused as assigned: {answered}")

    w.pump()
    gone = [n for n, o in orders.items() if o in w.went]
    if gone:
        d.settle(every)
        d.scene(name, f, [f"the {', '.join(gone)} went to a robot before the restart"])
        return d.finish([])
    _, after = d.restart()
    listed = settle_until(w, lambda: all(o in after.orders for o in orders.values()), 30)
    read = {n: after.orders[o] for n, o in orders.items() if o in after.orders}
    if not listed:
        f.append(f"the new run did not list every waiting order within 30 s: {sorted(read)}")
    w.say(f"the new run reads (level, set by, still waiting): {read}")
    expected = {"first": (NORMAL, "order"), "second": (LOW, "person"),
                "third": (URGENT, "upstream"), "fourth": (HIGH, "person")}
    f += [f"the new run reads the {n} at {read[n][:2]}, not {want}" for n, want in expected.items()
          if n in read and read[n][:2] != want]
    refused, unsent = ask_after_restart(w, second, third, message)
    f += refused

    ends = d.settle(every)
    f += after.failures() + completed(ends)
    went = {n: w.went[o] for n, o in orders.items() if o in w.went}
    w.say("sent to a robot, s after the first of them: "
          f"{ {n: round(went[n] - min(went.values()), 1) for n in sorted(went, key=went.get)} }")
    f += order_verdict(went, ["third", "fourth", "first", "second"])

    events = {n: priority_events(o) for n, o in own.items()}
    for n, rows in events.items():
        w.say(f"ledger, PriorityChanged of {n}: {rows}")
    f += [f"the ledger holds {len(events[n])} PriorityChanged of {n}, not {count}"
          for n, count in {**dict.fromkeys(every, 0), "second": 2, "third": 1, "fourth": 1}.items()
          if len(events[n]) != count]
    upstream, person = ("upstream", None, None), ("person", manager.id, "Manager")
    for n, setters in (("second", [upstream, person]), ("third", [upstream]), ("fourth", [person])):
        for row, setter in zip(events[n], setters):
            if (row["body"].get("by"), row["sub"], row["role"]) != setter:
                f.append(f"the ledger's change of the {n} names {row}, not {setter}")
    left = [n for n, r in read.items() if not r[2]]
    d.scene(name, f, unsent + ([f"the {', '.join(left)} was not seen waiting by the new run"] if left else []))
    return d.finish([])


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
    if not settle_until(w, lambda: charging(w.robot[C2]) and soc(w.robot[C2]) <= MEMORY_START_SOC,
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
    # Just off the low SoC it would be judged as needing no charge.
    settle_until(w, lambda: soc(w.robot[C2]) <= low - LOW_ENOUGH, 60)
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
    uncharged = after.uncharged.get(C2, [])
    w.say(f"{C2} with no charger given to it in {len(uncharged)} frames of the new run, "
          f"battery {[round(b, 4) for b in uncharged[:3]]} in the first, low SoC {low}")
    d.scene("7-6 not unfit", *unfit_verdict(uncharged, low, [
        r for r in after.raised((HELD_UNFIT,)) if r.endswith(C2)]))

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
    f, gap = sent_verdict(sent.get("at"), end, soc(w.robot[C2]) < low)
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
             f"({w.robot[C2]['x']:.1f}, {w.robot[C2]['y']:.1f}), battery {soc(w.robot[C2]):.3f}"]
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
    parser.add_argument("--run", choices=("e", "route", "priority", "charge", "memory", "door"), required=True,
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
    return {"e": run_e, "route": run_route, "priority": run_priority, "charge": run_charge, "memory": run_memory,
            "door": run_door}[args.run](d)


if __name__ == "__main__":
    sys.exit(main())
