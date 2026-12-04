"""The robot's start-up check as the fleet sees it on the dev stack (ADR-090).

A robot checks itself as it starts: every device answers within its first-answer
time, a safety scanner passes its self test, and only then does the robot leave
start-up. The fleet gives work to no robot still starting up or faulted
(`not_ready`), and shows the check's steps as the robot reports them. Each robot
runs a model under deploy/robot-sim that makes its start go one way:

  --run 1  CONDUIT-01 boot-normal.toml       (a) the check passes step by step;
                                                 work only once start-up is over
           CONDUIT-02 boot-slow-device.toml  (b) its battery is silent for 45 s,
                                                 within its 90 s: it waits in
                                                 start-up with no alarm and no
                                                 work, then goes on
  --run 2  CONDUIT-01 boot-dead-device.toml  (b) its battery is silent for 20 s,
                                                 past its 8 s: DEVICE_NO_ANSWER_AT_BOOT
                                                 and a fault the late answer does
                                                 not clear, and no work
           CONDUIT-02 boot-self-test-fails.toml (c) its scanner fails its self
                                                 test: a fault and no work
  --run 3  CONDUIT-01 boot-brake-unconfirmed.toml (d) no load sensor, so its brake
                                                 release test does not run:
                                                 BRAKE_REENGAGE_UNCONFIRMED stands
                                                 as a warning, it still takes a
                                                 move, and the warning goes once
                                                 that drive releases the brakes
                                                 and its stop engages them again
           CONDUIT-02 boot-brake-tested.toml (d) the same robot with a load
                                                 sensor: its brakes release and
                                                 engage again at start, and the
                                                 warning is never raised

Run 3 orders CONDUIT-01 a move, pinned to it, from its start node N1 to the hub
CH the seed's -CurveDrill adds: a move never goes into a dock, and without it the
seed's only other node is N3, where CONDUIT-02 stands with no work. A robot
started on a link facing across it stays stranded there, so the move starts at a
node.

A reset that runs the same check again is a new process: robot-sim refuses a
system reset, so a run is repeated by starting the stack again. Each run starts
the stack fresh, then the drill at once, so it sees the robots start; the host
is checked first:

  python deploy/drills/drill_preflight.py --models boot-normal.toml,boot-slow-device.toml
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -RobotModels boot-normal.toml,boot-slow-device.toml
  python deploy/drills/boot_check_drill.py --run 1

and run 3 on the seed with -CurveDrill applied:

  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -RobotModels boot-brake-unconfirmed.toml,boot-brake-tested.toml
  python deploy/drills/boot_check_drill.py --run 3

The drill reads the fleet's frames (Redis) from --since back (the stack's start;
120 s ago by default), orders a pick and a drop per cell, and watches each robot
until its expectations are settled. However it ends, it cancels every order it
took and waits a minute for each to end. Exit 0 = every order was taken and
ended, and every expectation held.
"""

import argparse
import sys
import time
import uuid

from drive_limits_drill import FLEET_HTTP, http, token
from pio_step_drill import Stream
from robot_sim_orders import CELLS, ENDED, grpc

# How long a robot that must get no work is watched, s.
NO_WORK_S = 60
WAITING = "DevicesAnswer"
NO_ANSWER = "DEVICE_NO_ANSWER_AT_BOOT"
SELF_TEST = "SafetySelfTest"
SELF_TEST_FAILED = "SAFETY_SELF_TEST_FAILED"
UNCONFIRMED = "BRAKE_REENGAGE_UNCONFIRMED"
RELEASE_TEST = "BrakeReleaseTest"
# How far a robot goes from where it left start-up before it has driven away, m.
MOVED_M = 0.5
# Below this speed a robot that drove stands, m/s: its brakes engage.
STILL_MPS = 0.01
# The node run 3's move goes to.
MOVE_TO = "CH"

RUNS = {
    1: {"CONDUIT-01": "normal", "CONDUIT-02": "slow"},
    2: {"CONDUIT-01": "dead", "CONDUIT-02": "self_test_fails"},
    3: {"CONDUIT-01": "brake_unconfirmed", "CONDUIT-02": "brake_tested"},
}


class Robot:
    """What one robot's frames showed from its start."""

    def __init__(self, serial: str, kind: str):
        self.serial = serial
        self.kind = kind
        self.robot_id = None
        self.first_seen = None
        self.starting_until = None
        self.started_at = None
        self.task_at = None
        self.task_while_starting = []
        self.raised: dict[str, float] = {}
        self.cleared: dict[str, float] = {}
        self.steps_seen: dict[str, set[str]] = {}
        self.waiting_for: set[str] = set()
        self.finished_check = None
        self.statuses: list[str] = []
        self.frame: dict = {}
        self.alarms: set[str] = set()
        # Every grade each alarm stood at in a frame: one standing at another grade
        # for a while fails, even when a later frame shows the right one.
        self.grades: dict[str, set[str]] = {}
        # The brake release test's step each time it changed, after start-up too:
        # an unconfirmed test turns passed once a later release and engage are seen.
        self.release_states: list[str] = []
        self.left_from = None
        self.moved_at = None
        self.stopped_at = None
        self.unconfirmed_seen_at = None
        self.unconfirmed_gone_at = None
        # The same moments as the robot's frames counted from its start: the frames
        # of one read share its time, and only their order tells them apart.
        self.frames_seen = 0
        self.moved_frame = None
        self.first_stop = None
        self.driving_again = None
        self.unconfirmed_seen_frame = None
        self.unconfirmed_gone_frame = None

    def starting(self, robot: dict) -> bool:
        check = robot.get("self_check") or {}
        boot_open = check.get("occasion") == "Boot" and not check.get("finished", True)
        return robot.get("run_state") == "Initializing" or boot_open

    def take(self, frame: dict, now: float) -> None:
        # The stream carries the fleet's alarm, order and mission records between
        # its frames; only a frame says what stands.
        if "robots" not in frame:
            return
        for robot in frame["robots"]:
            if robot.get("serial_number") != self.serial:
                continue
            status = robot.get("status")
            if status == "Offline":
                # What came before was an earlier process of the robot's: what
                # counts starts once it is heard again.
                if self.first_seen is not None:
                    self.__init__(self.serial, self.kind)
                continue
            self.robot_id = robot["robot_id"]
            self.frame = robot
            self.frames_seen += 1
            if self.first_seen is None:
                self.first_seen = now
            if not self.statuses or self.statuses[-1] != status:
                self.statuses.append(status)
            check = robot.get("self_check") or {}
            if check.get("occasion") == "Boot":
                for step in check.get("steps", []):
                    self.steps_seen.setdefault(step.get("item"), set()).add(step.get("state"))
                    if step.get("item") == WAITING:
                        self.waiting_for.update(step.get("waiting_for") or [])
                if check.get("finished") and self.finished_check is None:
                    self.finished_check = {s.get("item"): (s.get("state"), s.get("code"))
                                           for s in check.get("steps", [])}
            for step in check.get("steps", []):
                if step.get("item") == RELEASE_TEST and \
                        (not self.release_states or self.release_states[-1] != step.get("state")):
                    self.release_states.append(step.get("state"))
            if self.starting(robot):
                self.starting_until = now
            elif self.started_at is None and robot.get("run_state") not in (None, "Initializing"):
                self.started_at = now
                self.left_from = (robot.get("x"), robot.get("y"))
            if self.left_from is not None and None not in self.left_from:
                away = ((robot.get("x", 0) - self.left_from[0]) ** 2
                        + (robot.get("y", 0) - self.left_from[1]) ** 2) ** 0.5
                speed = abs(robot.get("velocity") or 0.0)
                if self.moved_at is None and away > MOVED_M:
                    self.moved_at = now
                    self.moved_frame = self.frames_seen
                elif self.moved_at is not None and self.stopped_at is None and speed < STILL_MPS:
                    self.stopped_at = now
                    self.first_stop = self.frames_seen
                elif self.first_stop is not None and self.driving_again is None and speed >= STILL_MPS:
                    self.driving_again = self.frames_seen
            if robot.get("current_task"):
                if self.task_at is None:
                    self.task_at = now
                if self.starting(robot):
                    self.task_while_starting.append(now)
        if self.robot_id is None:
            return
        mine = [a for a in frame.get("alarms", []) if a.get("source") in (self.robot_id, self.serial)]
        self.alarms = {a.get("code") for a in mine}
        for alarm in mine:
            self.grades.setdefault(alarm.get("code"), set()).add(alarm.get("grade"))
        if UNCONFIRMED in self.alarms and self.unconfirmed_seen_at is None:
            self.unconfirmed_seen_at = now
            self.unconfirmed_seen_frame = self.frames_seen
        if self.unconfirmed_seen_at is not None and self.unconfirmed_gone_at is None \
                and UNCONFIRMED not in self.alarms:
            self.unconfirmed_gone_at = now
            self.unconfirmed_gone_frame = self.frames_seen
        for event in frame.get("events", []):
            if event.get("robot_id") not in (self.robot_id, self.serial):
                continue
            if event.get("kind") == "AlarmRaised" and event.get("code"):
                self.raised.setdefault(event["code"], now)
            elif event.get("kind") == "AlarmCleared":
                self.cleared[event.get("code") or ""] = now

    def standing(self) -> set[str]:
        """The alarms standing for the robot in the last frame."""
        return self.alarms


def settled(robot: Robot, now: float) -> bool:
    if robot.kind == "normal":
        return robot.task_at is not None
    if robot.kind == "slow":
        return robot.started_at is not None and (robot.task_at is not None or now - robot.started_at > 30)
    if robot.kind == "brake_unconfirmed":
        # A few seconds past its stop, so a warning that comes back is seen.
        return robot.stopped_at is not None and robot.unconfirmed_gone_at is not None \
            and now - max(robot.stopped_at, robot.unconfirmed_gone_at) > 5
    if robot.kind == "brake_tested":
        return robot.started_at is not None and now - robot.started_at > 15
    return robot.first_seen is not None and now - robot.first_seen > NO_WORK_S


def judge(robot: Robot) -> list[str]:
    """What failed for `robot`, none when every expectation held."""
    failed = []
    if robot.first_seen is None:
        return [f"{robot.serial}: never in a frame"]
    if robot.task_while_starting:
        failed.append(f"work while starting up, at {robot.task_while_starting[0]:.1f} s")
    if robot.kind in ("normal", "slow"):
        if robot.finished_check is None:
            failed.append("no finished start-up check in a frame")
        elif any(state != "Passed" for state, _ in robot.finished_check.values()):
            failed.append(f"start-up check not all passed: {robot.finished_check}")
        if robot.started_at is None:
            failed.append("never left start-up")
        if NO_ANSWER in robot.raised:
            failed.append(f"{NO_ANSWER} raised")
    if robot.kind == "normal" and robot.task_at is None:
        failed.append("never took work")
    if robot.kind == "slow":
        if "battery_main" not in robot.waiting_for:
            failed.append(f"no frame named the battery waited for: {sorted(robot.waiting_for)}")
        if robot.started_at is not None and robot.starting_until is not None and robot.first_seen is not None \
                and robot.started_at - robot.first_seen < 20:
            failed.append(f"left start-up {robot.started_at - robot.first_seen:.1f} s after it was first seen")
    if robot.kind in ("dead", "self_test_fails"):
        if robot.task_at is not None:
            failed.append(f"took work at {robot.task_at:.1f} s")
        if robot.frame.get("status") != "Fault":
            failed.append(f"status {robot.frame.get('status')}, not Fault")
    if robot.kind == "dead":
        if NO_ANSWER not in robot.raised:
            failed.append(f"{NO_ANSWER} never raised")
        if NO_ANSWER not in robot.standing():
            failed.append(f"{NO_ANSWER} not standing at the end (the late answer cleared it?)")
    if robot.kind == "self_test_fails":
        end = (robot.finished_check or {}).get(SELF_TEST)
        if end != ("Failed", SELF_TEST_FAILED):
            failed.append(f"start-up check ended its {SELF_TEST} as {end}, not failed")
        if SELF_TEST_FAILED not in robot.raised:
            failed.append(f"{SELF_TEST_FAILED} never raised")
        elif robot.grades.get(SELF_TEST_FAILED) != {"Critical"}:
            failed.append(f"{SELF_TEST_FAILED} graded {sorted(map(str, robot.grades.get(SELF_TEST_FAILED, ())))}, "
                          "not Critical alone")
    if robot.kind in ("brake_unconfirmed", "brake_tested"):
        if robot.started_at is None:
            failed.append("never left start-up")
        if robot.frame.get("status") == "Fault" or "Fault" in robot.statuses:
            failed.append(f"faulted: statuses {robot.statuses}")
    if robot.kind == "brake_unconfirmed":
        end = (robot.finished_check or {}).get(RELEASE_TEST)
        if end != ("Unconfirmed", UNCONFIRMED):
            failed.append(f"start-up check ended its {RELEASE_TEST} as {end}, not unconfirmed")
        if robot.unconfirmed_seen_at is None:
            failed.append(f"{UNCONFIRMED} never standing")
        elif robot.moved_frame is not None and robot.unconfirmed_seen_frame > robot.moved_frame:
            failed.append(f"{UNCONFIRMED} first standing at {robot.unconfirmed_seen_at:.1f} s, after it drove away")
        elif robot.grades.get(UNCONFIRMED) != {"Warning"}:
            failed.append(f"{UNCONFIRMED} graded {sorted(map(str, robot.grades.get(UNCONFIRMED, ())))}, "
                          "not Warning alone")
        if robot.task_at is None:
            failed.append("never took the move with the warning standing")
        if robot.moved_at is None:
            failed.append("never drove away")
        if robot.stopped_at is None:
            failed.append("never stopped after driving away")
        if robot.unconfirmed_gone_at is None:
            failed.append(f"{UNCONFIRMED} still standing at the end")
        elif robot.first_stop is not None and robot.unconfirmed_gone_frame < robot.first_stop:
            failed.append(f"{UNCONFIRMED} gone at {robot.unconfirmed_gone_at:.1f} s, before its first stop")
        elif robot.driving_again is not None and robot.unconfirmed_gone_frame >= robot.driving_again:
            failed.append(f"{UNCONFIRMED} gone at {robot.unconfirmed_gone_at:.1f} s, only once it drove again")
        elif UNCONFIRMED in robot.standing():
            failed.append(f"{UNCONFIRMED} standing again at the end")
        if robot.release_states[-1:] != ["Passed"]:
            failed.append(f"{RELEASE_TEST} went {robot.release_states}, not on to Passed")
    if robot.kind == "brake_tested":
        end = (robot.finished_check or {}).get(RELEASE_TEST)
        if end is None or end[0] != "Passed":
            failed.append(f"start-up check ended its {RELEASE_TEST} as {end}, not passed")
        if UNCONFIRMED in robot.raised or robot.unconfirmed_seen_at is not None:
            failed.append(f"{UNCONFIRMED} raised")
    return failed


def orders(run: int) -> list[tuple[dict, str]]:
    """What the drill orders in `run`, each with how it is told."""
    if run == 3:
        return [({"kind": "ORDER_KIND_MOVE", "dest_zone_id": MOVE_TO, "robot": "CONDUIT-01"},
                 f"move CONDUIT-01 to {MOVE_TO}")]
    return [({"source_zone_id": cell["pick"], "dest_zone_id": cell["drop"],
              "payload_type": "drill-pallet",
              "steps": [{"kind": "STEP_PICK", "target": cell["pick"]},
                        {"kind": "STEP_DROP", "target": cell["drop"]}]},
             f"pick {cell['pick']}, drop {cell['drop']}") for cell in CELLS]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--run", type=int, choices=sorted(RUNS), required=True)
    parser.add_argument("--since", type=float, default=120, help="read frames from this many s back")
    parser.add_argument("--from-unix", type=float, help="read frames from this Unix time, s (the stack's start)")
    parser.add_argument("--timeout", type=float, default=300, help="for every robot to settle, s")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    stream = Stream()
    start_s = args.from_unix if args.from_unix is not None else time.time() - args.since
    stream.last = f"{int(start_s * 1000)}-0"
    started = time.monotonic()

    def say(what: str) -> None:
        print(f"{time.monotonic() - started:6.1f} s  {what}")

    robots = {serial: Robot(serial, kind) for serial, kind in RUNS[args.run].items()}
    # A mission an earlier run left held holds its robot, and a robot that should
    # take work would not. Where its payload is is a person's call, not the drill's.
    left = http("GET", f"{FLEET_HTTP}/missions/held", token()) or []
    if left:
        sys.exit(f"FAIL: {len(left)} mission(s) held from before: settle them, then run again")
    submitted: list[str] = []
    try:
        for body, told in orders(args.run):
            answer = grpc("SubmitOrder", {
                "order_source": "MES",
                "envelope": {"message_id": str(uuid.uuid4())},
                **body,
            })
            if not answer.get("success"):
                print(f"FAIL: order ({told}) refused: {answer}")
                return 1
            submitted.append(answer["orderId"])
            say(f"order {answer['orderId']}: {told}")
        watch(robots, stream, started, args.timeout, say)
    finally:
        # Its orders end with the drill however it ends, so the next run starts
        # with none of them open: a stack stopped under one leaves its mission held.
        left_open = close(submitted)
        if left_open:
            print(f"FAIL: its orders still open a minute after the cancel: {left_open}")
    if left_open:
        return 1

    failed = 0
    for robot in robots.values():
        print(f"{robot.serial} ({robot.kind}): steps {dict((k, sorted(v)) for k, v in robot.steps_seen.items())} "
              f"waiting for {sorted(robot.waiting_for)} · statuses {robot.statuses} · raised {sorted(robot.raised)}"
              f" · {RELEASE_TEST} {robot.release_states}")
        for what in judge(robot):
            failed += 1
            print(f"FAIL {robot.serial} ({robot.kind}): {what}")
    print("PASS" if failed == 0 else f"{failed} failed")
    return 0 if failed == 0 else 1


def close(taken: list[str]) -> dict[str, str | None]:
    """Cancels each of the orders `taken` and waits a minute for all to end; returns the
    ones still open by their state, none when every one ended. A cancel that
    fails leaves its order to be read as still open, as does a state that is not
    one of [`ENDED`]."""
    for order in taken:
        try:
            grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": order})
        except Exception as e:  # noqa: BLE001 - every order is still cancelled and read
            print(f"cancel of {order} failed: {e}")
    open_until = time.monotonic() + 60
    while True:
        left = {}
        for order in taken:
            try:
                state = grpc("GetOrderStatus", {"order_id": order}).get("state")
            except Exception:  # noqa: BLE001 - an unread state counts as open
                state = None
            if state not in ENDED:
                left[order] = state
        if not left or time.monotonic() >= open_until:
            return left
        time.sleep(1)


def watch(robots: dict[str, Robot], stream: Stream, started: float, timeout: float, say) -> None:
    """Reads the fleet's frames into `robots` until each has settled or `timeout`
    s have passed since `started` (monotonic, s), saying what changes."""
    deadline = started + timeout
    while time.monotonic() < deadline:
        now = time.monotonic() - started
        for frame in stream.frames():
            for robot in robots.values():
                before = (robot.started_at, robot.task_at, set(robot.raised), len(robot.statuses),
                          robot.moved_at, robot.stopped_at, robot.unconfirmed_gone_at, len(robot.release_states))
                robot.take(frame, now)
                if robot.moved_at != before[4]:
                    say(f"{robot.serial} drove away")
                if robot.stopped_at != before[5]:
                    say(f"{robot.serial} stopped at ({robot.frame.get('x'):.2f}, {robot.frame.get('y'):.2f})")
                if robot.unconfirmed_gone_at != before[6]:
                    say(f"{robot.serial} {UNCONFIRMED} gone")
                if len(robot.release_states) != before[7]:
                    say(f"{robot.serial} {RELEASE_TEST} {robot.release_states[-1]}")
                if robot.started_at != before[0]:
                    say(f"{robot.serial} left start-up")
                if robot.task_at != before[1]:
                    say(f"{robot.serial} took work")
                for code in set(robot.raised) - before[2]:
                    say(f"{robot.serial} raised {code}")
                if robot.statuses and len(robot.statuses) != before[3]:
                    say(f"{robot.serial} status {robot.statuses[-1]}")
        if all(settled(robot, now) for robot in robots.values()):
            break
        time.sleep(0.5)


if __name__ == "__main__":
    sys.exit(main())
