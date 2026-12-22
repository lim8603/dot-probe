"""The rename drill: robots' serials corrected while the fleet runs them, through the real Solution, fleet and robot-sim.

A robot's serial is a name a person may correct (`PUT /robot-instances/{id}`);
the fleet, Solution and the console know the robot by its instance id (See
ADR-068). Each scene corrects one with something hanging on the robot:

  a at work     CONDUIT-01 carries cell 1's pick and drop as its serial is
                corrected: it ends the order itself, the frames name it anew,
                the fleet sends it no settings, least of all empty ones, and it
                holds the ones it had; an order for the new name is carried out
                and one for the old name ends rejected as UNKNOWN_ROBOT
  b switched off CONDUIT-02, switched off for a repair, has its serial
                corrected and then a link's override set and cleared, so the
                fleet is sent the whole layer again: CONDUIT-02 stays off and
                takes neither the order named to it nor one it stands nearest;
                the same through a fleet restart; switched on, it carries out
                the order that waited for it
  c updating    CONDUIT-01 is held at its wait node for a software update:
    c-1 failed      its serial is corrected before the install ends, and the
                    failure stands sw_update_failed on it, still held
    c-2 installed   its serial is corrected again, and the install's success
                    ends the hold and the alarm, and it works again

Scene c needs a robot that takes the task an update holds it by. The robot server
takes none (it refuses `software-update`), so with robot-sim's CONDUIT-01 no hold
stands, Solution's outcomes find nothing to end and the scene says NOT REACHED.
The update order then stays open, for nothing cancels a console's order the robot
refuses, and keeps the robot from other work: start the next run with -ResetLedger.
With --stand-in the drill runs the conduit stand-in (`conduit-robot`) as
CONDUIT-01, which takes any task and reports it done after STAND_IN_TASK_S: a
stack of its own, scene c alone.

Scene c installs nothing. The robots run no software Solution knows of, so the
install really fails, for that reason; its success the drill writes into
Solution's update ledger itself (`installed`, still owed to the fleet), and from
there Solution's worker tells the fleet as it does after an install.

Through the run no robot touches another, no task is taken twice, no robot that
holds a task stands a minute with no alarm on it, and after the restart no robot
is paused and no task the fleet does not know is reported. However the run ends,
the serials, the overrides and the drill's open orders and updates are put back.

Needs the plaintext conduit stack, its order ledger emptied, on the curve seed:

  python deploy/drills/drill_preflight.py
  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill -WorkDone stay -DriveLimits
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -SwInstanceId <install id>
  python deploy/drills/rename_drill.py --sw-instance-id <install id>

  cargo build -p probe-fleet-interface-conduit --bin conduit-robot
  (the same stack with -FirstRobotOutside)
  python deploy/drills/rename_drill.py --scenes c --stand-in

What the fleet and CONDUIT-01 said of its settings is kept in
storages/rename-drill/settings.log. Exit 0 = every expectation held.
"""

import argparse
import json
import os
import subprocess
import sys
import time
import urllib.error
import uuid
from collections import defaultdict
from pathlib import Path

from door_drill import RobotLog
from drill_common import BIN, psql, solution_sql, stack_robot_id
from drive_limits_drill import FLEET_HTTP, SOLUTION, http, token
from fleet_restart_drill import (
    RECLAIM_WATCH_S, AfterRestart, FleetLog, RestartWorld, Restarts, carry_named, completed,
    settle_until,
)
from handover_drill import Interrupts, fields_of
from link_loss_drill import (
    C1, C2, CELLS, NODES, carry, collisions, declared_payload, hold, home, move, settle, took_twice,
)
from link_switch_off_drill import bearer, live_solution
from robot_sim_orders import ENDED, REPO, grpc

KEPT = REPO / "storages" / "rename-drill"
# What each robot is renamed to.
NEW = {C1: "CONDUIT-01-R", C2: "CONDUIT-02-R"}
# Each robot's wait node on the curve seed; both are service points, where a
# robot is held for a software update.
WAITS_AT = {C1: "W2", C2: "W1"}
# The link whose override is set and cleared to have the whole layer sent again:
# off every way the scenes drive.
OTHER_LINK = "L-CH-C1A"
RELEASE_OF = "dev-protocol-port-fleet"
FAILED = "sw_update_failed"
REFUSED = "fleet_dispatch_refused"
UNKNOWN = "UNKNOWN_ROBOT"
# How long the stand-in takes over each task, s: longer than scene c needs of the hold.
STAND_IN_TASK_S = 40
# How long a change made in Solution may take to show in the fleet's frames, s.
HEARD_WITHIN_S = 15.0
# How long a robot switched off is watched with an order waiting for it, s.
STAYS_OFF_S = 20.0
# How long an update may take from its order to the robot held, s: the stand-in's
# drive there alone takes STAND_IN_TASK_S.
HOLD_WITHIN_S = 120.0
# How long Solution's worker may take to end an update and tell the fleet, s: it
# looks every 5 s.
SETTLED_WITHIN_S = 30.0
# How many update orders c-1 may take to correct the serial before the install ends.
UPDATE_TRIES = 3


class RenameWorld(RestartWorld):
    """The frames, each robot also by its id: a serial says only what it was called then."""

    def __init__(self, still_s: float):
        super().__init__(still_s)
        self.live: dict[str, dict] = {}
        self.tasks_of: dict[str, set[str]] = defaultdict(set)
        # The robots that must read switched off, and how many frames read each on.
        self.off: set[str] = set()
        self.read_on: dict[str, int] = defaultdict(int)

    def take(self, t: float, frame: dict) -> None:
        super().take(t, frame)
        for r in frame.get("robots", []):
            rid = str(r["robot_id"])
            self.live[rid] = r
            if r.get("current_task"):
                self.tasks_of[rid].add(str(r["current_task"]))
            if rid in self.off and r.get("enabled") is not False:
                self.read_on[rid] += 1

    def named(self, rid: str) -> str | None:
        return self.live.get(rid, {}).get("serial_number")

    def alarms_on(self, rid: str) -> set[str]:
        return {code for source, code in self.standing if source == rid}


class Settings(Interrupts):
    """The settings the fleet sends one robot, and the hash of the ones the robot
    says it holds."""

    LEAVES = {"init": "init", "sync": "sync", "state": "state"}
    # The field of each message that carries the settings, by conduit.proto:
    # `InitRobot.robot_settings` and `SyncRobot.robot_settings`.
    SETTINGS = {"init": 12, "sync": 6}
    # `RobotState.robot_settings_hash`.
    HELD = 23

    def sent_settings(self) -> list[tuple[float, bytes]]:
        """Each message of settings sent the robot, as (when, the settings' bytes)."""
        return [(t, f[self.SETTINGS[what]]) for t, what, f in list(self.heard)
                if what in self.SETTINGS and self.SETTINGS[what] in f]

    def held(self) -> list[tuple[float, str]]:
        """The settings hash the robot said it held, each time it changed."""
        said: list[tuple[float, str]] = []
        for t, what, f in list(self.heard):
            if what != "state":
                continue
            value = f.get(self.HELD, b"").decode("ascii", "replace")
            if not said or said[-1][1] != value:
                said.append((t, value))
        return said

    def keep(self, path: Path, renamed_at: float) -> None:
        with path.open("w", encoding="utf-8") as out:
            states = sum(1 for _, what, _ in list(self.heard) if what == "state")
            out.write(f"{states} states heard; times from the rename\n")
            for t, body in self.sent_settings():
                out.write(f"{t - renamed_at:+.1f} s sent settings of {len(body)} bytes, "
                          f"fields {sorted(fields_of(body))}\n")
            for t, value in self.held():
                out.write(f"{t - renamed_at:+.1f} s the robot holds {value or 'none'}\n")


def judge_settings(sent: list[tuple[float, bytes]], held: list[tuple[float, str]],
                   renamed_at: float) -> list[str]:
    """What went wrong with a robot's settings over its rename: it is to hold the
    ones it held, and to be sent nothing, least of all none."""
    before = [value for t, value in held if t < renamed_at]
    if not before or not before[-1]:
        return ["the robot did not hold the fleet's settings before the rename"]
    f = []
    after = [value for t, value in held if t >= renamed_at]
    if after:
        f.append(f"the robot's settings changed after the rename: {before[-1][:8]} -> "
                 + " -> ".join(value[:8] or "none" for value in after))
    late = [body for t, body in sent if t >= renamed_at]
    empty = sum(1 for body in late if not body)
    if empty:
        f.append(f"the fleet sent empty settings {empty} time(s) after the rename")
    if len(late) > empty:
        f.append(f"the fleet sent settings the robot held {len(late) - empty} time(s) after the rename")
    return f


def judge_refused(answer: dict, status: dict) -> list[str]:
    """What went wrong with an order for a name no robot has: it is to be refused as
    such, at once or once the fleet judged it."""
    refused = status.get("state") == "ORDER_REJECTED" or not answer.get("success")
    if refused and UNKNOWN in json.dumps([answer, status]):
        return []
    return [f"an order for the old name was not rejected as {UNKNOWN}: {answer} {status}"]


class Master:
    """What a person corrects and switches in Solution. Each call logs in afresh:
    the drill outlasts a token."""

    def __init__(self, w: RenameWorld):
        self.w = w
        self.solution = live_solution()

    def rename(self, rid: str, serial: str) -> None:
        url = f"{SOLUTION}/api/v1/robot-instances/{rid}"
        key = bearer()
        row = http("GET", url, key)
        # The update replaces the whole row, so the rest goes back as it was.
        body = {k: row.get(k) for k in ("model_id", "capabilities_override", "capability_params_override",
                                        "seed_pose", "organization_id")}
        http("PUT", url, key, {**body, "serial_number": serial})
        self.w.say(f"{row['serial_number']} is now {serial}")

    def switch(self, kind: str, object_id: str, enabled: bool | None) -> None:
        """Sets the override, or clears it (`None`)."""
        url = f"{SOLUTION}/api/v1/solutions/{self.solution}/overrides/{kind}/{object_id}"
        if enabled is None:
            http("DELETE", url, bearer())
        else:
            http("PUT", url, bearer(), {"enabled": enabled, "reason": "rename drill"})
        self.w.say(f"override {kind} {object_id}: {'cleared' if enabled is None else enabled}")

    def delivered(self) -> bool:
        """Whether the fleet has answered for the newest overrides."""
        url = f"{SOLUTION}/api/v1/solutions/{self.solution}/overrides/delivery"
        return http("GET", url, bearer()).get("pending") is False


class Drill:
    """The run's frames, logs and scene results, and what each robot is called now."""

    def __init__(self, args):
        self.args = args
        self.w = RenameWorld(still_s=60.0)
        self.id = {C1: stack_robot_id(0), C2: stack_robot_id(1)}
        self.called = {C1: C1, C2: C2}
        self.master = Master(self.w)
        self.robot_log = RobotLog()
        self.fleet_log = FleetLog()
        self.restarts = Restarts(self.w, self.fleet_log, args.sw_instance_id)
        self.touched = len(collisions(token()))
        self.payload = declared_payload()
        self.open: list[str] = []
        self.results: list[tuple[str, str, list[str]]] = []

    def scene(self, name: str, failures: list[str], gap: str | None = None) -> None:
        """Records a scene: FAIL on any failure, else NOT REACHED when `gap` says what
        kept the scene from what it is for, else PASS."""
        verdict = "FAIL" if failures else "NOT REACHED" if gap else "PASS"
        said = failures + ([f"not reached: {gap}"] if gap else [])
        self.results.append((name, verdict, said))
        self.w.say(f"scene {name}: {verdict} {'; '.join(said)}")

    def rename(self, robot: str, serial: str) -> list[str]:
        """Corrects the robot's serial and waits for the frames to say it; what failed."""
        rid = self.id[robot]
        self.master.rename(rid, serial)
        self.called[robot] = serial
        if settle_until(self.w, lambda: self.w.named(rid) == serial, HEARD_WITHIN_S):
            return []
        return [f"the frames still call the robot {self.w.named(rid)}, not {serial}, after {HEARD_WITHIN_S:.0f} s"]

    def home(self, *robots: str) -> list[str]:
        """Sends the robots to their wait nodes under the names they go by now."""
        return home(self.w, self.args.timeout, tuple((self.called[r], WAITS_AT[r]) for r in robots))

    def order(self, order: str) -> str:
        """Notes `order` as open, to be cancelled if the run ends before it does."""
        self.open.append(order)
        return order

    def settle(self, orders: dict[str, str]) -> list[str]:
        ends = settle(self.w, orders, self.args.timeout)
        self.open = [o for o in self.open if o not in orders.values()]
        return completed(ends)

    def taken(self, robot: str, had: set[str]) -> list[str]:
        """Each task the robot was seen on beyond `had`, as a failure."""
        more = self.w.tasks_of[self.id[robot]] - had
        return [f"{self.called[robot]} took task {t[:8]}" for t in sorted(more)]


def order_for(w: RenameWorld, serial: str) -> tuple[dict, dict]:
    """Orders `serial` to N3; the fleet's answer, and the order's status once it
    ended or the drill cancelled it."""
    answer = grpc("SubmitOrder", {
        "order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
        "kind": "ORDER_KIND_MOVE", "dest_zone_id": "N3", "robot": serial,
    })
    status: dict = {}
    order = answer.get("orderId")
    if order:
        def ended() -> bool:
            status.clear()
            status.update(grpc("GetOrderStatus", {"order_id": order}))
            return status.get("state") in ENDED

        if not settle_until(w, ended, HEARD_WITHIN_S):
            grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": order})
    w.say(f"an order for {serial}: {status.get('state') or 'not taken'} "
          f"{status.get('rejectionReason') or answer.get('rejectionReason') or ''}")
    return answer, status


def scene_a(d: Drill) -> None:
    w, rid, name = d.w, d.id[C1], "a at work"
    f = d.home(C2, C1)
    listener = Settings(rid)
    try:
        if not settle_until(w, lambda: any(value for _, value in listener.held()), HEARD_WITHIN_S):
            return d.scene(name, f + [f"{C1} never said it holds the fleet's settings"])
        others = set(w.tasks_of[d.id[C2]])
        first = d.order(carry_named(w, CELLS[C1], d.payload, C1))
        if not settle_until(w, lambda: w.live[rid].get("run_state") == "Navigating", HEARD_WITHIN_S):
            return d.scene(name, f + d.settle({"first": first}), f"{C1} was not seen driving")
        hold(w, 1.0)
        renamed_at = time.monotonic()
        f += d.rename(C1, NEW[C1])
        state = grpc("GetOrderStatus", {"order_id": first}).get("state")
        if state in ENDED:
            return d.scene(name, f, f"its order had ended ({state}) before the rename")
        f += judge_refused(*order_for(w, C1))
        second = d.order(move(w, NEW[C1], "N1"))
        f += d.settle({"first": first, "for the new name": second})
        place = grpc("GetOrderStatus", {"order_id": first}).get("payloadLocation", {}).get("target")
        if place != CELLS[C1]["drop"]:
            f.append(f"the payload ended at {place}, not {CELLS[C1]['drop']}")
        f += d.taken(C2, others)
        report = http("GET", f"{FLEET_HTTP}/robots/{rid}/drive-limits", token()).get("reported") or {}
        if report.get("without_settings") is not False:
            f.append(f"the robot drives without the fleet's settings: {report.get('without_settings')}")
        f += listener.lost()
        f += judge_settings(listener.sent_settings(), listener.held(), renamed_at)
        listener.keep(KEPT / "settings.log", renamed_at)
        d.scene(name, f)
    finally:
        listener.stop(KEPT / "broker.log")


def scene_b(d: Drill) -> None:
    w, rid = d.w, d.id[C2]
    f = d.home(C2, C1)
    had = set(w.tasks_of[rid])
    d.master.switch("robot", rid, False)
    if not settle_until(w, lambda: w.live[rid].get("enabled") is False, HEARD_WITHIN_S):
        return d.scene("b switched off", f + ["the frames never read it switched off"])
    w.off.add(rid)
    f += d.rename(C2, NEW[C2])
    for enabled in (False, None):
        d.master.switch("link", OTHER_LINK, enabled)
        if not settle_until(w, d.master.delivered, HEARD_WITHIN_S):
            f.append("the fleet never took the overrides sent again")
    waiting = d.order(move(w, NEW[C2], "N3"))
    near = d.order(carry(w, CELLS[C2], d.payload))
    hold(w, STAYS_OFF_S)
    f += d.settle({"cell 2's, named to no one": near})
    f += d.home(C1)
    f += d.taken(C2, had)
    if w.read_on[rid]:
        f.append(f"{w.read_on[rid]} frame(s) read it switched on")
    d.scene("b switched off", f)

    # The new run's frames before it was handed the overrides may read the robot on,
    # so they are not judged; a task it took then would be.
    w.off.clear()
    w.read_on.clear()
    d.restarts.now()
    after = AfterRestart(w, d.restarts.killed_ms)
    w.after = after
    f = []
    if not settle_until(w, lambda: after.new_run() and w.live[rid].get("enabled") is False, 60):
        f.append(f"the new run never read it switched off: enabled {w.live[rid].get('enabled')}")
    w.off.add(rid)
    hold(w, max(STAYS_OFF_S, RECLAIM_WATCH_S))
    w.off.clear()
    f += after.failures() + d.taken(C2, had)
    if w.read_on[rid]:
        f.append(f"{w.read_on[rid]} frame(s) of the new run read it switched on again")
    if w.named(rid) != NEW[C2]:
        f.append(f"the new run calls it {w.named(rid)}, not {NEW[C2]}")
    state = grpc("GetOrderStatus", {"order_id": waiting}).get("state")
    if state in ENDED:
        f.append(f"the order waiting for it ended {state} while it was off")
    d.scene("b restarted", f)

    d.master.switch("robot", rid, None)
    f = d.settle({"the order that waited": waiting})
    if w.live[rid].get("enabled") is False:
        f.append("it still reads switched off")
    if not d.taken(C2, had):
        f.append("it took no task")
    d.scene("b switched on", f)


def signal_of(rid: str, since: str) -> tuple[str, str, bool] | None:
    """The robot's newest update signal past `since` (Solution's clock): its id, its
    status and whether the fleet answered for its outcome."""
    row = solution_sql(
        "SELECT id, status, fleet_reported_at IS NOT NULL FROM sw_update_signals "
        f"WHERE robot_instance_id = '{rid}' AND signaled_at > '{since}' ORDER BY signaled_at DESC LIMIT 1")
    if not row:
        return None
    signal, status, answered = row.split("|")
    return signal, status, answered == "t"


def release() -> str:
    found = solution_sql("SELECT r.id FROM sw_releases r JOIN sw_packages p ON p.id = r.package_id "
                         f"WHERE p.name = '{RELEASE_OF}' ORDER BY r.created_at DESC LIMIT 1")
    if not found:
        sys.exit(f"FAIL: no release of {RELEASE_OF}: seed the solution first")
    return found


def update_ended(w: RenameWorld, order: str) -> str:
    """The state the update order ended in, or its state after `SETTLED_WITHIN_S`.

    Read from the fleet's ledger: the order service answers for its own system's
    orders only, not the console's.
    """
    def state() -> str:
        return psql("probe-timescale", "probe_fleet",
                    f"SELECT state FROM ledger.orders WHERE order_id = '{uuid.UUID(order)}'")

    settle_until(w, lambda: state() in ("completed", "cancelled", "failed"), SETTLED_WITHIN_S)
    w.say(f"update order {order[:8]} {state()}")
    return state()


def stand_in(rid: str) -> subprocess.Popen:
    """The conduit stand-in as the robot `rid`, standing at CONDUIT-01's wait node."""
    x, y = NODES[WAITS_AT[C1]]
    exe = BIN / ("conduit-robot.exe" if os.name == "nt" else "conduit-robot")
    env = {**os.environ, "CONDUIT_ROBOT_ID": rid, "CONDUIT_BROKER_HOST": "127.0.0.1",
           "CONDUIT_BROKER_PORT": "1883", "CONDUIT_ROBOT_START_X": str(x), "CONDUIT_ROBOT_START_Y": str(y),
           "CONDUIT_ROBOT_DRIVE_MS": str(STAND_IN_TASK_S * 1000)}
    with (KEPT / "stand-in.log").open("wb") as log:
        return subprocess.Popen([str(exe)], env=env, stdin=subprocess.DEVNULL, stdout=log,
                                stderr=subprocess.STDOUT)


def cancel_update(signal: str) -> None:
    """Cancels the update unless it ended otherwise already."""
    try:
        http("POST", f"{SOLUTION}/api/v1/sw-update-signals/{signal}/cancel", bearer(), {})
    except urllib.error.HTTPError as e:
        if e.code != 409:
            raise


def scene_c(d: Drill) -> None:
    w, rid, name = d.w, d.id[C1], "c-1 failed"
    f = d.home(C2, C1)
    was = d.called[C1]
    other = C1 if was == NEW[C1] else NEW[C1]
    in_time = False
    for _ in range(UPDATE_TRIES):
        since = solution_sql("SELECT now()")
        answer = http("POST", f"{FLEET_HTTP}/orders", token(),
                      {"kind": "software_update", "release_id": release(), "robots": [was]})
        if not answer.get("accepted"):
            return d.scene(name, f + [f"the update order was refused: {answer}"])
        order = answer["order_id"]
        w.say(f"update order {order} for {was}")
        # Read without a pause: the serial is to be corrected before the worker's
        # next look, within 5 s.
        until = time.monotonic() + HOLD_WITHIN_S
        while not (found := signal_of(rid, since)) and time.monotonic() < until:
            pass
        if not found:
            return d.scene(name, f + [f"the robot was not signalled held within {HOLD_WITHIN_S:.0f} s"])
        signal = found[0]
        f += d.rename(C1, other)
        renamed_at = solution_sql(f"SELECT updated_at FROM robot_instances WHERE id = '{rid}'")
        settle_until(w, lambda: signal_of(rid, since)[1] == "failed", SETTLED_WITHIN_S)
        in_time = solution_sql(f"SELECT completed_at > '{renamed_at}' FROM sw_update_signals "
                               f"WHERE id = '{signal}'") == "t"
        if in_time:
            break
        w.say("the install had ended before the rename: once more")
        cancel_update(signal)
        update_ended(w, order)
        f += d.rename(C1, was)
    if not in_time:
        return d.scene(name, f, f"the install ended before the rename {UPDATE_TRIES} times")
    settle_until(w, lambda: {FAILED, REFUSED} & w.alarms_on(rid), SETTLED_WITHIN_S)
    if REFUSED in w.alarms_on(rid):
        return d.scene(name, f, "the robot refuses the task the update holds it by")
    if FAILED not in w.alarms_on(rid):
        f.append(f"{FAILED} never stood on the robot")
    if not settle_until(w, lambda: signal_of(rid, since)[2], SETTLED_WITHIN_S):
        f.append("the fleet never answered for the failure")
    hold(w, 3.0)
    if not w.live[rid].get("current_task"):
        f.append("the robot is no longer held after the failure")
    d.scene(name, f)

    name = "c-2 installed"
    f = d.rename(C1, was)
    marked = solution_sql("UPDATE sw_update_signals SET status = 'installed', failure_reason = NULL, "
                          "completed_at = now(), fleet_reported_at = NULL "
                          f"WHERE id = '{signal}' AND status = 'failed' RETURNING id")
    if signal not in marked:
        return d.scene(name, f, f"the update was no failed one any more: {signal_of(rid, since)}")
    w.say(f"update {signal} written installed")
    ended = update_ended(w, order)
    if ended != "completed":
        f.append(f"the update order is {ended}, not completed")
    if not settle_until(w, lambda: FAILED not in w.alarms_on(rid) and not w.live[rid].get("current_task"),
                        HEARD_WITHIN_S):
        f.append(f"the robot is still held: task {w.live[rid].get('current_task')}, "
                 f"alarms {sorted(w.alarms_on(rid))}")
    f += d.settle({"work after the update": d.order(move(w, was, "N1"))})
    d.scene(name, f)


def put_back(d: Drill) -> list[str]:
    """Leaves Solution and the fleet as the drill found them; what could not be."""
    left = []

    def attempt(what: str, do, *args) -> None:
        # Each step is tried whatever became of the others.
        try:
            do(*args)
        except Exception as e:  # noqa: BLE001
            left.append(f"{what} not put back: {e!r}")

    for order in d.open:
        attempt(f"order {order}", grpc, "CancelOrder",
                {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": order})
    for signal in solution_sql("SELECT id FROM sw_update_signals WHERE status IN ('pending', 'failed') "
                               f"AND robot_instance_id = '{d.id[C1]}'").split():
        attempt(f"update {signal}", cancel_update, signal)
    attempt("the robot's override", d.master.switch, "robot", d.id[C2], None)
    attempt("the link's override", d.master.switch, "link", OTHER_LINK, None)
    for robot in (C1, C2):
        if d.called[robot] != robot:
            attempt(robot, d.master.rename, d.id[robot], robot)
            d.called[robot] = robot
    return left


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--scenes", default="abc", help="the scenes to run, in this order (default abc)")
    parser.add_argument("--timeout", type=float, default=300, help="for each scene's orders, s")
    parser.add_argument("--sw-instance-id", default="",
                        help="the install the stack's fleet names (-SwInstanceId), if it was given one")
    parser.add_argument("--stand-in", action="store_true",
                        help="run the conduit stand-in as CONDUIT-01 (scene c, a stack with -FirstRobotOutside)")
    args = parser.parse_args()
    if args.stand_in and args.scenes != "c":
        parser.error("--stand-in runs scene c alone: the stand-in drives no route")
    sys.stdout.reconfigure(line_buffering=True)
    held = http("GET", f"{FLEET_HTTP}/missions/held", token()) or []
    if held:
        sys.exit(f"FAIL: {len(held)} mission(s) held from before: settle them first")
    KEPT.mkdir(parents=True, exist_ok=True)
    robot = stand_in(stack_robot_id(0)) if args.stand_in else None
    try:
        return run(args)
    finally:
        if robot:
            robot.kill()
            robot.wait()


def run(args) -> int:
    d = Drill(args)
    w = d.w

    def named() -> bool:
        return all(w.named(rid) == serial for serial, rid in d.id.items())

    if not settle_until(w, named, 30):
        sys.exit(f"FAIL: the fleet calls {list(d.id.values())} {[w.named(i) for i in d.id.values()]}, "
                 f"not {[C1, C2]}: see drill_preflight.py")
    try:
        for scene in args.scenes:
            {"a": scene_a, "b": scene_b, "c": scene_c}[scene](d)
    finally:
        f = put_back(d)
        for what in f:
            w.say(what)
    if not settle_until(w, named, HEARD_WITHIN_S):
        f.append("the frames do not call the robots by the names put back")
    f += d.home(C2, C1)
    f += took_twice(d.robot_log)
    f += [f"{serial} stood {s:.0f} s on its task with no alarm" for _, serial, s in w.unexplained]
    touched = collisions(token())[d.touched:]
    if touched:
        f.append(f"{len(touched)} collision(s): {touched}")
    f += [f"restart {i + 1} printed no recovery banner" for i, b in enumerate(d.restarts.banners) if not b]
    d.scene("whole run", f)
    print("\n| scene | result | what went wrong |\n|---|---|---|")
    for name, verdict, said in d.results:
        print(f"| {name} | {verdict} | {'; '.join(said)} |")
    print(f"alarms raised: {sorted({(who, code) for _, who, code, _ in w.raised})}")
    passed = all(verdict == "PASS" for _, verdict, _ in d.results)
    print("PASS" if passed else "FAIL")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
