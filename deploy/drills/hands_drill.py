"""The hands drill: people step in, by hand, by an emergency stop and by a change of mind, through the real Solution, fleet and robot-sim.

Robots with work are turned to manual and driven elsewhere, stopped and let go
again, sent to another place with the payload aboard, set anew from the console
and switched off laden. Whatever a person does, the work goes on with the robot
that has it: no order is lost, no payload is picked up twice, nobody moves
before they may, and a robot that stands says why (See ADR-018, ADR-088).

--run hands, both robots in robot-sim (hands-drill.toml):

  1 empty       CONDUIT-01 is taken over on its way to its pick, driven off its
                path to its wait node and given back: it takes a new way to the
                pick from there
  2 laden       the same on its way to its drop: it is not sent to pick again
  3 on its path taken over and given back where it stands: it goes on
  4 off the net driven to where no way starts and given back: it keeps its
                order and stands under an alarm; driven back, it goes on
  5 restart     as 2, the fleet killed while the robot is on manual
  6 stopped     the fleet's emergency stop with CONDUIT-01 laden on its way and
                CONDUIT-02 sent to its pick, which the restart that reads it back
                also puts the fleet's death into. The order whose payload is not
                aboard yet ends, and the upstream is told that it was the stop and
                that the payload is where it was; the laden one is held.
                Released, nobody moves. Before the resume CONDUIT-01's key is
                turned to manual and CONDUIT-02 has something in its protective
                field: resumed, both stand and the fleet says why. Each cause
                gone, CONDUIT-01 ends its order and CONDUIT-02 a new one
  7 one stopped CONDUIT-01, idle, is stopped by itself under the fleet's stop,
                which holds CONDUIT-02 laden. The fleet's is released and
                resumed: CONDUIT-02 goes on alone and ends its order, and
                CONDUIT-01 takes one once its own is
  8 destination a withdrawal of a laden order is refused, the payload aboard,
                and the order goes on; sent to cell 1's drop instead it ends
                there. The same with the order held after an emergency stop of
                its robot
  9 settings    an alarm's grade, the battery's temperatures, a check the robot
                cannot make and the time for a first pose are saved on the
                robots' model: the robots run by the first two and grade the
                alarm so when it is raised, refuse the third and wait with the
                fourth. What the model set before is put back. Then the side the
                robots hand payloads over is changed with CONDUIT-01 on manual on
                its way to its drop: it keeps its own until the payload is down,
                and has the new one then
  11 told wrong CONDUIT-01 loses its place on its way to its drop and is told one
                5 m off from the console: it takes the word, finds nothing by it
                and stands on with its alarm, its order kept. Finding itself
                later, it goes on
  12 told right the same, told a place half a metre from where it stands: it is
                found where it stands, not where it was pointed at, and goes on
  13 blocked    something stands in CONDUIT-02's protective field for longer than
                three minutes: it stops at once under a warning that rises to a
                danger as the time is up. The field clear, it goes on by itself
                after the resume hold and its order ends
  14 sooner     the fleet is set to tell of a block as a danger after a minute.
                The robot says it runs by that, and still does after a restart of
                the fleet; blocked again, its alarm rises after that minute. Put
                back, the robot runs by what it did before

--run reboot, CONDUIT-01 a robot server of its own (handover-reboot.toml):

  21 switched off  killed laden on its way to its drop, and started again on its
                data folder with the payload still on its conveyor: its order is
                held for a person, who resumes it, and it ends; what the model
                was set to while the robot was off waits until the payload is
                down

A scene that did not come to what it is for reads NOT REACHED, never PASS. Every
run also fails on a robot that stood a minute on its task with no alarm, on a
collision and on a task taken twice.

A cell's pick and drop lie face to face, so a robot is in a dock nearly all the
way from one to the other, and one that is stopped in a dock needs a person at
it (See ADR-085). A robot that is to be laden on its way is therefore sent from
its own cell's pick to the other cell's drop. Only one robot works in the two
cells at a time.

Not here: VDA 5050 robots, which this stack does not run. A mixed run has them
(vda_mix.py, whose behaviours `driven_manual` and `driven_intervened` have a
person drive the robot; vda_report.py judges).

The curve seed with -DriveLimits, for its wait nodes and a payload; the host
checked first, the stack started afresh for each run:

  python deploy/drills/drill_preflight.py
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -RobotModels hands-drill.toml,hands-drill.toml -SwInstanceId <id>
  powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill -DriveLimits
  python deploy/drills/hands_drill.py --run hands --sw-instance-id <id>

and for the other run, with the robot server built
(`cargo build -p probe-robot-server --bin robot-serve`), the stack with
-FirstRobotOutside in place of -RobotModels:

  python deploy/drills/hands_drill.py --run reboot --sw-instance-id <id>

--scenes 1,2 runs only those. Exit 0 = every scene passed.
"""

import argparse
import json
import math
import re
import sys
import threading
import time
import urllib.error
import urllib.request
import uuid

import handover_drill
from boot_check_drill import close
from drive_limits_drill import FLEET_HTTP, SOLUTION, http, token
from fleet_restart_drill import Drill, RestartWorld, carry_named, completed, order_missions, sim_cause
from link_loss_drill import C1, C2, CELLS, HOME_ORDER, NODES, ROBOT_SIM, declared_payload
from order_upstream import Upstream, judge_told_of_stop
from robot_sim_orders import ENDED, grpc

# Where CONDUIT-01 is put by hand: its wait node, and a place no way leads from.
ELSEWHERE = NODES["W2"]
OFF_NET = (24.0, 27.0)
# The place CONDUIT-01's order for cell 2's drop is sent to instead.
OTHER_DROP = CELLS[C1]["drop"]
OTHER_DROP_NODE = "N1"
# Where each robot picks, and how long the dock it backs out of from there is, m.
PICK_NODE = {C1: NODES["N2"], C2: NODES["N6"]}
DOCK_M = 4.0
# How far from where it set off a robot counts as on its way, m.
UNDER_WAY_M = 1.5
MOVING_MPS = 0.2
# A robot that moved less than this has not moved, m.
STOOD_M = 0.05
# How long nobody may move once a stop is released, or a robot whose own cause
# stands is watched after the resume, s.
WATCH_S = 10
# How long a robot is given to come to a state, s: under way, on manual, going on.
WITHIN_S = 90
# How long a hand takes at most, s.
BY_HAND_S = 180
MANUAL, AUTOMATIC = "Manual", "Automatic"
# How long a robot stands before its alarm, and before it is a danger.
STALL = f"{FLEET_HTTP}/config/drive-stall"
NOT_ONE_PICK = "picked its payload up {n} times"
PICK_DONE = re.compile(r"fleet link: took task (\S+) \(pick\) of mission (\S+)")
TASK_DONE = re.compile(r"fleet link: task (\S+) done")
# How far from where it stands a lost robot is told that it is, m: far past what a robot
# takes for near (1 m), and well within it.
WRONG_BY, RIGHT_BY = 5.0, 0.5
# How long a robot looks for itself by a place it is told, s: its estimates have to agree
# for a second.
LOOKS_S = 10
# How near where it stood a found robot is, m.
FOUND_M = 0.1
LOST = "LOCALIZATION_LOST"
# What scene 9 saves, and what the robot is to say of it.
GRADED, GRADE = "BMS_COMMUNICATION_LOST", "Emergency"
SETTINGS = {
    "alarms": {"codes": [{"code": GRADED, "grade": GRADE}]},
    "battery_temperature": {"warning_c": 48, "danger_c": 53, "emergency_c": 58, "low_c": -5},
    "after_charge": {"contactor": True},
    "start_up": {"first_pose_timeout_ms": 45_000},
}
REFUSES, WAITS = "after_charge.contactor", "start_up.first_pose_timeout_ms"
# The side the robots hand payloads over that scene 9 saves with a payload aboard: the
# left, where no port of the seed takes one from them.
SIDE, OTHER_SIDE = "faces.transfer_mrad", [1571]
# The alarm of a robot its protective field stopped, and after how long a fleet tells of it
# as a danger: by default, and as scene 14 sets it. The default is never sent to a robot,
# so only another value shows that what the fleet is set to reaches it.
FIELD, DANGER_AFTER_S, SOONER_S = "SAFETY_FIELD_SW_PROTECTIVE", 180, 60
# How early and how late the rise may show, s: the robot counts on its own clock, and its
# reports and the fleet's frames each come some time after.
RISE_EARLY_S, RISE_LATE_S = 2.0, 6.0
# How long a robot blocked for more than 10 s stands once its field is clear, s: the resume
# hold, its start warning inside it. Read off frames, it shows somewhat later than it is.
GOES_AFTER_S, GOES_LATE_S = (2.5, 8.0), 60
# How soon a breach shows, and the robot stands still, s.
SHOWS_S = 5.0


class HandsWorld(RestartWorld):
    """The frames, with the fleet's emergency stops as the newest one gives them."""

    def __init__(self, still_s: float):
        super().__init__(still_s)
        self.estop: dict = {}
        # The robot traced, by serial, and what each frame says of it since: when, the grade
        # of its field's alarm or None, where it is and how fast it drives.
        self.traced: str | None = None
        self.trace: list[tuple[float, str | None, float, float, float]] = []

    def trace_from_now(self, serial: str) -> None:
        self.traced, self.trace = serial, []

    def take(self, t: float, frame: dict) -> None:
        super().take(t, frame)
        if "robots" in frame:
            self.estop = frame.get("estop") or {}
            r = self.robot.get(self.traced or "")
            if r and frame.get("wall_time_ms"):
                grade = self.standing.get((r["robot_id"], FIELD))
                self.trace.append((frame["wall_time_ms"] / 1000, grade, r["x"], r["y"], abs(r.get("velocity") or 0.0)))

    def standing_for(self, serial: str) -> str | None:
        """Why the fleet says `serial` still stands after a stop; None when it says nothing."""
        robot = self.robot_id(serial)
        return next((s["reason"] for s in self.estop.get("standing", []) if str(s["robot_id"]) == robot), None)

    def alarms_on(self, serial: str) -> list[str]:
        robot = self.robot_id(serial)
        return sorted(code for source, code in self.standing if str(source) == robot)


# ── what a scene is judged by ──────────────────────────────────────────


def judge_kept(state: str | None, others: list[str], picks: int, laden: bool) -> list[str]:
    """What failed of an order whose robot a person moved: it ends completed, no other
    robot had a task of it, and its payload was picked up once. `laden` tells whether the
    payload was aboard as the person took over, for how a second pick is told."""
    failed = []
    if state != "ORDER_COMPLETED":
        failed.append(f"the order ended {state}")
    if others:
        failed.append(f"another robot took {len(others)} of its tasks")
    if picks != 1:
        when = "with it aboard" if laden else "before it was aboard"
        failed.append(f"{NOT_ONE_PICK.format(n=picks)}, moved {when}")
    return failed


def judge_off_net(order_goes_on: bool, moved_m: float, alarms: list[str]) -> list[str]:
    """What failed of a robot given back where no way starts: its order goes on, it does not
    set off, and an alarm says it stands."""
    failed = []
    if not order_goes_on:
        failed.append("its order did not go on while it stood off the net")
    if moved_m > STOOD_M:
        failed.append(f"it drove {moved_m:.2f} m from a place no way starts at")
    if not alarms:
        failed.append("it stands off the net with no alarm")
    return failed


def judge_told_wrong(request: str | None, found: bool, alarmed: bool, drove: bool, kept_task: bool) -> list[str]:
    """What failed of a lost robot told a wrong place: it takes the word, is not found by
    it, and stands with its alarm and its task."""
    failed = [] if request == "taken" else [f"the place told it reads {request}, not taken"]
    if found:
        failed.append("it was found by a wrong place")
    if not alarmed:
        failed.append(f"no {LOST} says why it stands")
    if drove:
        failed.append("it drove while it was lost")
    if not kept_task:
        failed.append("it let its task go while it was lost")
    return failed


def judge_told_right(found_off_m: float | None) -> list[str]:
    """What failed of a lost robot told a place near it: it is found, where it stood."""
    if found_off_m is None:
        return ["it was not found by a place near it"]
    return [f"it was found {found_off_m:.2f} m from where it stood"] if found_off_m > FOUND_M else []


def judge_released(moved: dict[str, float]) -> list[str]:
    """What failed between the release of a stop and the resume: nobody moves."""
    return [f"{serial} moved {m:.2f} m after the release, before the resume"
            for serial, m in sorted(moved.items()) if m > STOOD_M]


def judge_held_back(serial: str, moved_m: float, said: str | None, expected: set[str]) -> list[str]:
    """What failed of a robot with a cause of its own as the others were resumed: it
    stands, and the fleet gives that cause."""
    failed = []
    if moved_m > STOOD_M:
        failed.append(f"{serial} moved {moved_m:.2f} m though {' or '.join(sorted(expected))}")
    if said not in expected:
        failed.append(f"the fleet says {serial} stands for {said}, not {' or '.join(sorted(expected))}")
    return failed


def judge_blocked(trace, blocked_at: float, cleared_at: float, danger_after_s: float) -> tuple[list[str], list[str]]:
    """What failed of a robot blocked by its field from `blocked_at` to `cleared_at`, by its
    `trace`, and why it was not blocked at all: it stands at once under a warning, which
    rises to a danger once `danger_after_s` is over and not before, and with the field clear
    the alarm goes and the robot sets off after the resume hold."""
    blocked = [p for p in trace if blocked_at <= p[0] < cleared_at]
    warned = next((p for p in blocked if p[1]), None)
    if warned is None:
        return [], [f"no {FIELD} was raised"]
    failed = []
    if warned[0] - blocked_at > SHOWS_S:
        failed.append(f"{FIELD} was raised {warned[0] - blocked_at:.0f} s after the breach")
    if warned[1] != "Warning":
        failed.append(f"{FIELD} was raised as {warned[1]}, not as a warning")
    if any(p[1] is None for p in blocked if p[0] > warned[0]):
        failed.append(f"{FIELD} went down with the field still breached")
    risen = next((p for p in blocked if p[1] == "Danger"), None)
    if risen is None:
        failed.append(f"{FIELD} never rose to a danger in {cleared_at - warned[0]:.0f} s")
    elif not danger_after_s - RISE_EARLY_S <= risen[0] - warned[0] <= danger_after_s + RISE_LATE_S:
        failed.append(f"{FIELD} rose after {risen[0] - warned[0]:.0f} s, not after {danger_after_s:.0f}")
    still = [p for p in blocked if p[0] > warned[0] + 1.0]
    far = max((math.dist(p[2:4], still[0][2:4]) for p in still), default=0.0)
    if far > STOOD_M:
        failed.append(f"it moved {far:.2f} m with its field breached")
    after = [p for p in trace if p[0] >= cleared_at]
    down = next((p for p in after if p[1] is None), None)
    if down is None or down[0] - cleared_at > SHOWS_S:
        failed.append(f"{FIELD} still stood {SHOWS_S:.0f} s after the field cleared")
    went = next((p for p in after if p[4] > MOVING_MPS), None)
    if went is None:
        failed.append("it never went on with the field clear")
    elif not GOES_AFTER_S[0] <= went[0] - cleared_at <= GOES_AFTER_S[1]:
        failed.append(f"it went on {went[0] - cleared_at:.1f} s after the field cleared")
    return failed, []


def judge_told_danger_after(answer: dict, seconds: float) -> list[str]:
    """What failed of a fleet's time for a block reaching a robot, by what is said of its
    settings: it was sent, and the robot runs by it."""
    wanted = round(seconds * 1000)
    of = {k: ((answer.get(k) or {}).get("alarms") or {}).get("blocked_danger_ms") for k in ("sent", "in_force")}
    return [f"a block is a danger after {ms} ms by what is {k}, not {wanted}" for k, ms in of.items() if ms != wanted]


def judge_refused_cancel(refusal: str | None, state: str | None) -> list[str]:
    """What failed of the withdrawal of an order whose payload is aboard."""
    failed = []
    if refusal != "CANCEL_REFUSAL_PAYLOAD_ABOARD":
        failed.append(f"the withdrawal was answered {refusal}, not CANCEL_REFUSAL_PAYLOAD_ABOARD")
    if state in ENDED:
        failed.append(f"the withdrawal ended the order {state}")
    return failed


def judge_settings(answer: dict) -> list[str]:
    """What failed of what a robot says of SETTINGS: it runs by the grade and the
    temperatures, refuses the check it cannot make and waits with the first pose."""
    failed = []
    runs = answer.get("in_force") or {}
    graded = {c["code"]: c.get("grade") for c in (runs.get("alarms") or {}).get("codes", [])}
    if graded.get(GRADED) != GRADE:
        failed.append(f"it grades {GRADED} {graded.get(GRADED)}, not {GRADE}")
    if runs.get("battery_temperature") != SETTINGS["battery_temperature"]:
        failed.append(f"it runs by the battery temperatures {runs.get('battery_temperature')}")
    refused = [r["path"] for r in answer.get("refused", [])]
    if refused != [REFUSES]:
        failed.append(f"it refuses {refused}, not {REFUSES} alone")
    waiting = [w["path"] for w in answer.get("waiting", [])]
    if waiting != [WAITS]:
        failed.append(f"it waits with {waiting}, not {WAITS} alone")
    return failed


def runs_side(answer: dict) -> list[int] | None:
    """The sides a robot says it hands payloads over."""
    return ((answer.get("in_force") or {}).get("faces") or {}).get("transfer_mrad")


def waits_with_side(answer: dict) -> bool:
    return SIDE in [w["path"] for w in answer.get("waiting") or []]


def judge_side(before: dict, laden: dict, down: dict) -> list[str]:
    """What failed of a side changed with a payload aboard, by what the robot said before
    it was saved, after, and with the payload down."""
    failed = []
    if not waits_with_side(laden):
        failed.append(f"laden it does not wait with {SIDE}")
    if runs_side(laden) != runs_side(before):
        failed.append(f"laden it hands over at {runs_side(laden)}, not at {runs_side(before)}")
    if waits_with_side(down) or runs_side(down) != OTHER_SIDE:
        failed.append(f"with the payload down it hands over at {runs_side(down)}, not at {OTHER_SIDE}")
    return failed


def judge_ended_by_stop(status: dict) -> list[str]:
    """What failed of the end of an order whose payload was not aboard when the stop came."""
    said = (status.get("state"), status.get("endReason"))
    return [] if said == ("ORDER_FAILED", "END_REASON_EMERGENCY_STOP") else [
        f"the order whose payload was not aboard is {said[0]} by {said[1]}, not ended by the stop"]


def picks_done(log: str, missions: set[str]) -> int:
    """How many picks of `missions` robot-sim's `log` shows done."""
    picks = {m.group(1) for m in PICK_DONE.finditer(log) if m.group(2) in missions}
    return len(picks & {m.group(1) for m in TASK_DONE.finditer(log)})


# ── the hands ──────────────────────────────────────────────────────────


class Hands(Drill):
    """One run: the frames, the people's doings and the scenes' results."""

    world = HandsWorld

    def __init__(self, args):
        super().__init__(args)
        self.homes = HOME_ORDER
        self.payload = declared_payload()
        self.upstream = Upstream()

    def wait_for_robots(self) -> None:
        # The robot of a run of its own comes only with its scene.
        if self.args.run == "hands":
            super().wait_for_robots()

    def until(self, holds, within: float = WITHIN_S) -> bool:
        return handover_drill.until(self.w, holds, within)

    def at(self, serial: str) -> tuple[float, float]:
        return handover_drill.at(self.w, serial)

    def moved(self, serial: str, since: tuple[float, float]) -> float:
        return math.dist(self.at(serial), since)

    def watch(self, seconds: float, serials=(C1, C2)) -> dict[str, float]:
        """The farthest each of `serials` got in `seconds` from where it stands now, m."""
        since = {s: self.at(s) for s in serials}
        far = dict.fromkeys(serials, 0.0)

        def look() -> bool:
            for s in serials:
                far[s] = max(far[s], self.moved(s, since[s]))
            return False

        self.until(look, seconds)
        return far

    def key(self, serial: str, manual: bool) -> bool:
        """Turns the robot's key; whether the fleet reads it so in time."""
        sim_cause(self.w.robot_id(serial), "switch_position", {"position": "manual"} if manual else None)
        self.w.say(f"{serial}'s key turned to {'manual' if manual else 'automatic'}")
        wanted = MANUAL if manual else AUTOMATIC
        return self.until(lambda: self.w.robot[serial].get("mode") == wanted, 15)

    def push(self, serial: str, place: tuple[float, float]) -> str | None:
        """Has a person drive `serial` to `place`, taking the frames in meanwhile; why it
        did not get there, or None."""
        request = urllib.request.Request(
            f"{ROBOT_SIM}/robots/{self.w.robot_id(serial)}/drive_by_hand",
            data=json.dumps({"x": place[0], "y": place[1]}).encode(), method="POST",
            headers={"content-type": "application/json", "authorization": f"Bearer {token()}"})
        ended: list[str | None] = []

        def drive() -> None:
            try:
                with urllib.request.urlopen(request, timeout=BY_HAND_S):
                    ended.append(None)
            except urllib.error.HTTPError as e:
                ended.append(f"{e.code} {e.read().decode(errors='replace')}")
            except OSError as e:
                ended.append(str(e))

        threading.Thread(target=drive, daemon=True).start()
        self.until(lambda: bool(ended), BY_HAND_S + 5)
        why = ended[0] if ended else "no answer"
        self.w.say(f"{serial} driven by hand to {place}: {why or 'there'}")
        return why

    def order(self, serial: str, cell: str | None = None) -> str:
        return carry_named(self.w, CELLS[cell or serial], self.payload, serial)

    def across(self, serial: str) -> str:
        """Orders a payload from `serial`'s own cell to the other one's drop."""
        other = C2 if serial == C1 else C1
        return carry_named(self.w, {**CELLS[serial], "drop": CELLS[other]["drop"]}, self.payload, serial)

    def under_way(self, serial: str, laden: bool) -> bool:
        """Waits until `serial` drives on a task, `laden` or not, away from where it was, and
        laden out of the dock it picked in."""
        since: list[tuple[float, float]] = []

        def drives() -> bool:
            r = self.w.robot[serial]
            fits = bool(r.get("current_task")) and bool(r.get("load")) == laden
            if not fits:
                since.clear()
                return False
            if not since:
                since.append(self.at(serial))
            if laden and self.moved(serial, PICK_NODE[serial]) < DOCK_M + UNDER_WAY_M:
                return False
            return (abs(r.get("velocity") or 0.0) > MOVING_MPS
                    and self.moved(serial, since[0]) > UNDER_WAY_M)

        return self.until(drives, self.args.timeout)

    def kept(self, order: str, laden: bool) -> list[str]:
        """Waits the order out; what failed of its staying CONDUIT-01's."""
        state = self.settle({"order": order})["order"]
        missions = order_missions(order)
        theirs = {task for _, task, mission in self.robot_log.took() if mission in missions}
        with self.robot_log.path.open("rb") as f:
            f.seek(self.robot_log.at)
            log = f.read().decode("utf-8", errors="replace")
        return judge_kept(state, sorted(theirs & self.w.tasks[C2]), picks_done(log, missions), laden)

    def tidy(self) -> None:
        """Whatever a scene left: keys back, fields clear, stops let go, robots reset."""
        for serial in (C1, C2):
            if serial not in self.w.robot:
                continue
            for cause in ("switch_position", "field_breach", "bms_silent", "place_lost"):
                try:
                    sim_cause(self.w.robot_id(serial), cause, None)
                except OSError as e:
                    self.w.say(f"{serial}'s {cause}: {e}")
        for verb in ("release", "resume"):
            self.stops(verb)

    def stops(self, verb: str, body: dict | None = None) -> str | None:
        """`POST /estop/{verb}`; what the fleet refused it with, or None."""
        try:
            http("POST", f"{FLEET_HTTP}/estop/{verb}", token(), body or {})
        except urllib.error.HTTPError as e:
            return f"{e.code} {e.read().decode(errors='replace')}"
        self.w.say(f"emergency stop: {verb}")
        return None

    def run(self, scenes) -> int:
        self.wait_for_robots()
        self.upstream.start()
        try:
            return self.play(scenes)
        finally:
            self.upstream.stop()

    def play(self, scenes) -> int:
        failed: list[str] = []
        for number, (name, scene) in scenes.items():
            if self.args.scenes and number not in self.args.scenes:
                continue
            self.w.say(f"── scene {number} {name}")
            self.robot_log.mark()
            away = self.home() if self.args.run == "hands" else []
            f, gap = [], [f"not home: {'; '.join(away)}"] if away else []
            if not away:
                try:
                    f, gap = scene(self)
                finally:
                    self.tidy()
            self.scene(f"{number} {name}", f, gap)
        failed += [f"{serial} stood {s:.0f} s on its task with no alarm" for _, serial, s in self.w.unexplained]
        return self.finish(failed)


# ── the scenes: each returns what failed, and why it was not reached ───


def taken_over(d: Hands, laden: bool, places, restart: bool = False) -> tuple[list[str], list[str]]:
    """CONDUIT-01 on its order is turned to manual, driven to each of `places` in turn and
    turned back."""
    order = d.across(C1) if laden else d.order(C1)
    if not d.under_way(C1, laden):
        close([order])
        return [], [f"{C1} was never on its way {'laden' if laden else 'empty'}"]
    if not d.key(C1, True):
        close([order])
        return [], [f"{C1} was not read on manual"]
    for place in places:
        if why := d.push(C1, place):
            close([order])
            return [], [f"{C1} was not driven to {place}: {why}"]
    failed = []
    if restart:
        _, after = d.restart()
        failed += after.failures()
    if not d.key(C1, False):
        failed.append(f"{C1} was not read back on automatic")
    return failed + d.kept(order, laden), []


def off_net(d: Hands) -> tuple[list[str], list[str]]:
    order = d.across(C1)
    if not d.under_way(C1, True):
        close([order])
        return [], [f"{C1} was never on its way laden"]
    d.key(C1, True)
    if why := d.push(C1, OFF_NET):
        close([order])
        return [], [f"{C1} was not driven off the net: {why}"]
    d.key(C1, False)
    # A path off the net back onto it is driven ten seconds after; see ADR-107.
    moved = d.watch(2 * WATCH_S + 10, (C1,))[C1]
    # The fleet calls the drive off and keeps the work for the robot, which shows no task meanwhile;
    # that nobody else had it is judged at the end. See ADR-018.
    under_way = grpc("GetOrderStatus", {"order_id": order}).get("state") == "ORDER_PROCESSING"
    failed = judge_off_net(under_way, moved, d.w.alarms_on(C1))
    d.key(C1, True)
    if why := d.push(C1, ELSEWHERE):
        failed.append(f"it was not driven back: {why}")
    d.key(C1, False)
    return failed + d.kept(order, True), []


def held(serial: str, d: Hands) -> list[dict]:
    """The orders held for a person with `serial`'s payload."""
    robot = d.w.robot_id(serial)
    return [m for m in http("GET", f"{FLEET_HTTP}/missions/held", token()) if str(m["robot_id"]) == robot]


def fleet_stop(d: Hands) -> tuple[handover_drill.Latch, list[str]]:
    """Puts the whole fleet's emergency stop on, as a restart of the fleet reads it back."""
    latch = handover_drill.Latch()
    if latch.engaged_before:
        sys.exit("FAIL: the fleet's emergency stop is on already: release it, then run again")
    d.restart(while_down=latch.engage)
    stopped = d.until(lambda: any(s.get("scope") == "fleet" for s in d.w.estop.get("stops", [])), 60)
    d.until(lambda: all(handover_drill.stands(d.w, s) for s in (C1, C2)), 30)
    return latch, [] if stopped else ["the fleet's emergency stop was not read back"]


def go_on(d: Hands, orders: dict[str, str]) -> list[str]:
    """Waits the orders out, those a stop ended held resumed by a person as they may be."""

    def resume() -> bool:
        for mission in http("GET", f"{FLEET_HTTP}/missions/held", token()):
            if mission["can_resume"] and mission["resumable"]:
                try:
                    http("POST", f"{FLEET_HTTP}/missions/{mission['mission_id']}/resume", token(), {})
                    d.w.say(f"held order {mission['external_id']} resumed")
                except urllib.error.HTTPError as e:
                    d.w.say(f"held order {mission['external_id']} not resumed: {e.code}")
        return all(grpc("GetOrderStatus", {"order_id": o}).get("state") in ENDED for o in orders.values())

    d.until(resume, d.args.timeout)
    return completed(d.settle(orders))


def stopped(d: Hands) -> tuple[list[str], list[str]]:
    orders = {serial: order(serial) for serial, order in ((C1, d.across), (C2, d.order))}
    if not d.under_way(C1, True) or not d.w.robot[C2].get("current_task") or d.w.robot[C2].get("load"):
        close(list(orders.values()))
        return [], [f"{C1} was never on its way laden with {C2} sent to its pick"]
    latch, gap = fleet_stop(d)
    try:
        failed = judge_ended_by_stop(grpc("GetOrderStatus", {"order_id": orders[C2]}))
        d.until(lambda: not judge_told_of_stop(d.upstream.statuses, orders[C2]), 15)
        failed += judge_told_of_stop(d.upstream.statuses, orders[C2])
        failed += judge_released(d.watch(3))
        if refused := d.stops("release"):
            return [f"the release was refused: {refused}"], gap
        failed += judge_released(d.watch(WATCH_S))
        d.key(C1, True)
        sim_cause(d.w.robot_id(C2), "field_breach", {"field": "protective"})
        d.until(lambda: False, 2)
        if refused := d.stops("resume"):
            failed.append(f"the resume was refused: {refused}")
        moved = d.watch(WATCH_S)
        failed += judge_held_back(C1, moved[C1], d.w.standing_for(C1), {"not_automatic"})
        failed += judge_held_back(C2, moved[C2], d.w.standing_for(C2), {"field_occupied", "hw_protective"})
        sim_cause(d.w.robot_id(C2), "field_breach", None)
        d.key(C1, False)
        failed += go_on(d, {C1: orders[C1]})
        failed += completed(d.settle({C2: d.order(C2)}))
    finally:
        d.stops("release")
        d.stops("resume")
        latch.take_back()
    return failed, gap


def one_stopped(d: Hands) -> tuple[list[str], list[str]]:
    order = d.across(C2)
    if not d.under_way(C2, True):
        close([order])
        return [], [f"{C2} was never on its way laden"]
    own = http("POST", f"{FLEET_HTTP}/robots/{d.w.robot_id(C1)}/estop", token(), {})["stop_id"]
    latch, gap = fleet_stop(d)
    try:
        fleets = next((s["id"] for s in d.w.estop.get("stops", []) if s["scope"] == "fleet"), None)
        if fleets is None:
            return [], gap
        failed = []
        for verb, body in (("release", {"stop_id": fleets}), ("resume", None)):
            if refused := d.stops(verb, body):
                failed.append(f"the fleet's {verb} was refused: {refused}")
        since = d.at(C2)
        far = d.watch(WATCH_S, (C1,))[C1]
        failed += [f"{C1} moved {far:.2f} m under its own stop"] if far > STOOD_M else []
        if own not in [s["id"] for s in d.w.estop.get("stops", [])]:
            failed.append(f"{C1}'s own stop is no longer in force")
        failed += go_on(d, {C2: order})
        if d.moved(C2, since) <= STOOD_M:
            failed.append(f"{C2} never went on")
        for verb, body in (("release", {"stop_id": own}), ("resume", None)):
            if refused := d.stops(verb, body):
                failed.append(f"{C1}'s {verb} was refused: {refused}")
        failed += completed(d.settle({C1: d.order(C1)}))
    finally:
        d.stops("release")
        d.stops("resume")
        latch.take_back()
    return failed, gap


def redirected(d: Hands, order: str) -> list[str]:
    """Sends `order` to cell 1's drop and waits it out; what failed."""
    answer = grpc("ChangeOrderDestination", {
        "envelope": {"message_id": str(uuid.uuid4())}, "external_id": order, "destination": OTHER_DROP})
    d.w.say(f"destination of {order} to {OTHER_DROP}: {answer.get('refusal') or 'taken'}")
    if not answer.get("accepted"):
        close([order])
        return [f"the change of destination was refused: {answer.get('refusal')}"]
    failed = go_on(d, {"order": order})
    if not d.w.at(C1, OTHER_DROP_NODE):
        failed.append(f"it ended at {d.w.where(C1)}, not by {OTHER_DROP}")
    return failed


def destination(d: Hands) -> tuple[list[str], list[str]]:
    order = d.across(C1)
    if not d.under_way(C1, True):
        close([order])
        return [], [f"{C1} was never on its way laden"]
    grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": order})

    def status() -> dict:
        return grpc("GetOrderStatus", {"order_id": order})

    d.until(lambda: status().get("cancelRefusal") or status().get("state") in ENDED, 15)
    said = status()
    failed = judge_refused_cancel((said.get("cancelRefusal") or {}).get("reason"), said.get("state"))
    failed += redirected(d, order)

    d.home()
    order = d.across(C1)
    if not d.under_way(C1, True):
        close([order])
        return failed, [f"{C1} was never on its way laden for the order held"]
    http("POST", f"{FLEET_HTTP}/robots/{d.w.robot_id(C1)}/estop", token(), {})
    was_held = d.until(lambda: bool(held(C1, d)), 30)
    d.stops("release")
    d.stops("resume")
    failed += [f"held: {f}" for f in redirected(d, order)]
    return failed, [] if was_held else ["the stop held no order"]


def told(d: Hands, off_m: float) -> tuple[list[str], list[str]]:
    """CONDUIT-01 loses its place on its way laden and is told one `off_m` from where it
    came to stand."""
    order = d.across(C1)
    if not d.under_way(C1, True):
        close([order])
        return [], [f"{C1} was never on its way laden"]
    robot = d.w.robot_id(C1)
    sim_cause(robot, "place_lost", {})
    if not d.until(lambda: LOST in d.w.alarms_on(C1) and handover_drill.stands(d.w, C1), 15):
        close([order])
        return [], [f"{C1} never stood lost"]
    d.until(lambda: False, 2)
    stood, theta = d.at(C1), d.w.robot[C1]["theta"]
    http("POST", f"{FLEET_HTTP}/robots/{robot}/pose", token(), {"x": stood[0] + off_m, "y": stood[1], "theta": theta})
    d.w.say(f"{C1} told it is {off_m} m from where it stands")
    if off_m < WRONG_BY:
        found = d.until(lambda: d.w.robot[C1].get("localized"), LOOKS_S)
        return judge_told_right(d.moved(C1, stood) if found else None) + d.kept(order, True), []
    # Its pose in the frames is what it was told, so whether it drives is read off its speed.
    seen = {"found": False, "drove": False}

    def look() -> bool:
        seen["found"] |= bool(d.w.robot[C1].get("localized"))
        seen["drove"] |= not handover_drill.stands(d.w, C1)
        return False

    d.until(look, LOOKS_S)
    r = d.w.robot[C1]
    failed = judge_told_wrong((r.get("pose_request") or {}).get("state"), seen["found"], LOST in d.w.alarms_on(C1),
                              seen["drove"], bool(r.get("current_task")))
    sim_cause(robot, "place_lost", None)
    if not d.until(lambda: d.w.robot[C1].get("localized"), LOOKS_S):
        failed.append("it did not find itself once it could")
    return failed + d.kept(order, True), []


def solution_token() -> str:
    return http("POST", f"{SOLUTION}/api/v1/auth/login",
                body={"username": "developer", "password": "developer"})["access_token"]


class ModelSettings:
    """What a robot's model sets on its robots, put back as found."""

    def __init__(self, d: Hands, serial: str):
        bearer = solution_token()
        robot = http("GET", f"{SOLUTION}/api/v1/robot-instances/{d.w.robot_id(serial)}", bearer)
        self.url = f"{SOLUTION}/api/v1/robot-models/{robot['model_id']}/robot-settings"
        self.found = http("GET", self.url, bearer).get("settings") or {}

    def save(self, settings: dict) -> None:
        http("PUT", self.url, solution_token(), {"settings": settings})

    def __enter__(self):
        return self

    def __exit__(self, *_) -> None:
        self.save(self.found)


def says(d: Hands, serial: str) -> dict:
    return http("GET", f"{FLEET_HTTP}/robots/{d.w.robot_id(serial)}/settings", token())


def settings(d: Hands) -> tuple[list[str], list[str]]:
    failed: list[str] = []
    with ModelSettings(d, C1) as model:
        model.save(SETTINGS)
        d.until(lambda: not judge_settings(says(d, C1)), 30)
        failed += judge_settings(says(d, C1))
        robot = d.w.robot_id(C1)
        sim_cause(robot, "bms_silent", {})
        raised = d.until(lambda: GRADED in d.w.alarms_on(C1), 15)
        grade = next((g for (s, c), g in d.w.standing.items() if str(s) == robot and c == GRADED), None)
        if not raised or grade != GRADE:
            failed.append(f"{GRADED} raised {grade}, not {GRADE}")
        sim_cause(robot, "bms_silent", None)
        http("POST", f"{ROBOT_SIM}/robots/{robot}/reset", token())
    if not d.until(lambda: not d.w.alarms_on(C1), 30):
        failed.append(f"still standing after: {d.w.alarms_on(C1)}")
    more, gap = side_changed_laden(d)
    return failed + more, gap


def side_changed_laden(d: Hands) -> tuple[list[str], list[str]]:
    """The side CONDUIT-01 hands payloads over is changed while it has one aboard. It stands
    on manual meanwhile, so that it is not at its drop before what is saved reaches it."""
    before = says(d, C1)
    if runs_side(before) in (None, OTHER_SIDE):
        return [], [f"{C1} hands payloads over at {runs_side(before)} before anything is changed"]
    order = d.across(C1)
    if not d.under_way(C1, True):
        close([order])
        return [], [f"{C1} was never on its way laden"]
    if not d.key(C1, True):
        close([order])
        return [], [f"{C1} was not read on manual"]
    with ModelSettings(d, C1) as model:
        faces = {**(model.found.get("faces") or {}), "transfer_mrad": OTHER_SIDE}
        model.save({**model.found, "faces": faces})
        d.until(lambda: waits_with_side(says(d, C1)), 30)
        laden = says(d, C1)
        d.key(C1, False)
        failed = d.kept(order, True)
        d.until(lambda: runs_side(says(d, C1)) == OTHER_SIDE, 30)
        failed += judge_side(before, laden, says(d, C1))
    if not d.until(lambda: runs_side(says(d, C1)) == runs_side(before), 30):
        failed.append(f"put back, it still hands over at {runs_side(says(d, C1))}")
    return failed, []


def blocked(d: Hands, danger_after_s: float) -> tuple[list[str], list[str]]:
    """CONDUIT-02's protective field breached on its way to its pick until its alarm should
    have risen, then clear again."""
    order = d.order(C2)
    if not d.under_way(C2, False):
        close([order])
        return [], [f"{C2} was never on its way"]
    robot = d.w.robot_id(C2)
    d.w.trace_from_now(C2)
    blocked_at = time.time()
    sim_cause(robot, "field_breach", {"field": "protective"})
    d.until(lambda: False, danger_after_s + RISE_LATE_S + SHOWS_S)
    cleared_at = time.time()
    sim_cause(robot, "field_breach", None)
    d.until(lambda: d.w.robot[C2].get("velocity") and abs(d.w.robot[C2]["velocity"]) > MOVING_MPS, GOES_LATE_S)
    trace, d.w.traced = d.w.trace, None
    failed, gap = judge_blocked(trace, blocked_at, cleared_at, danger_after_s)
    return failed + completed(d.settle({"order": order})), gap


def blocked_by_default(d: Hands) -> tuple[list[str], list[str]]:
    set_to = http("GET", STALL, token())["danger_after_s"]
    if set_to != DANGER_AFTER_S:
        return [], [f"the fleet tells of a block as a danger after {set_to} s, not the default {DANGER_AFTER_S}"]
    return blocked(d, DANGER_AFTER_S)


def blocked_sooner(d: Hands) -> tuple[list[str], list[str]]:
    found = {k: v for k, v in http("GET", STALL, token()).items() if k in ("timeout_s", "danger_after_s")}
    if found["danger_after_s"] in (SOONER_S, None) or found["timeout_s"] >= SOONER_S:
        return [], [f"the fleet is set to {found}: a minute would show nothing or not be taken"]

    def reached() -> list[str]:
        d.until(lambda: not judge_told_danger_after(says(d, C2), SOONER_S), 30)
        return judge_told_danger_after(says(d, C2), SOONER_S)

    try:
        http("PUT", STALL, token(), {**found, "danger_after_s": SOONER_S})
        failed = reached()
        d.restart()
        failed += [f"after a restart, {f}" for f in reached()]
        more, gap = blocked(d, SOONER_S)
    finally:
        http("PUT", STALL, token(), found)

    def back() -> bool:
        runs = (says(d, C2).get("in_force") or {}).get("alarms") or {}
        return runs.get("blocked_danger_ms") == found["danger_after_s"] * 1000

    if not d.until(back, 30):
        failed.append(f"put back, a block is not a danger after {found['danger_after_s']} s again")
    return failed + more, gap


def switched_off(d: Hands) -> tuple[list[str], list[str]]:
    """CONDUIT-01 on its own, killed laden and started again with its payload."""
    robot = handover_drill.run_robot_of_its_own(fresh=True, boot=1)
    order = None
    try:
        if not d.until(lambda: C1 in d.w.robot and handover_drill.idle(d.w, C1), WITHIN_S):
            return [], [f"{C1} never stood idle"]
        order = d.across(C1)
        if not d.under_way(C1, True):
            return [], [f"{C1} was never on its way laden"]
        with ModelSettings(d, C1) as model:
            robot.kill()
            robot.wait()
            d.w.say(f"{C1} killed laden")
            model.save({"precise_drive": {"creep_mmps": 60}})
            robot = handover_drill.run_robot_of_its_own(fresh=False, boot=2, loaded=True)
            back = d.until(lambda: says(d, C1).get("waiting") or [], WITHIN_S)
            waiting = [w["path"] for w in says(d, C1).get("waiting") or []]
            failed = [] if back else ["what was set while it was off does not wait"]
            d.w.say(f"{C1} back, waiting with {waiting}")
            if not d.until(lambda: bool(held(C1, d)), WITHIN_S):
                failed.append("its order is not held for a person")
            failed += go_on(d, {"order": order})
            if not d.until(lambda: not says(d, C1).get("waiting"), 30):
                failed.append(f"with the payload down it still waits with {says(d, C1).get('waiting')}")
        return failed, []
    finally:
        if order:
            close([order])
        robot.kill()
        robot.wait()


HANDS = {
    1: ("empty", lambda d: taken_over(d, False, [ELSEWHERE])),
    2: ("laden", lambda d: taken_over(d, True, [ELSEWHERE])),
    3: ("on its path", lambda d: taken_over(d, True, [])),
    4: ("off the net", off_net),
    5: ("restart", lambda d: taken_over(d, True, [ELSEWHERE], restart=True)),
    6: ("stopped", stopped),
    7: ("one stopped", one_stopped),
    8: ("destination", destination),
    9: ("settings", settings),
    11: ("told wrong", lambda d: told(d, WRONG_BY)),
    12: ("told right", lambda d: told(d, RIGHT_BY)),
    13: ("blocked", blocked_by_default),
    14: ("sooner", blocked_sooner),
}
REBOOT = {21: ("switched off", switched_off)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--run", choices=("hands", "reboot"), required=True)
    parser.add_argument("--scenes", type=lambda s: {int(n) for n in s.split(",")}, default=set(),
                        help="only these, commas between")
    parser.add_argument("--timeout", type=float, default=300, help="for each scene's orders, s")
    parser.add_argument("--sw-instance-id", default="", help="the fleet install the stack names, for its restarts")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    return Hands(args).run(HANDS if args.run == "hands" else REBOOT)


if __name__ == "__main__":
    sys.exit(main())
