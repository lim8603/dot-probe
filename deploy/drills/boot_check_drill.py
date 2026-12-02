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

A reset that runs the same check again is a new process: robot-sim refuses a
system reset, so a run is repeated by starting the stack again. Each run starts
the stack fresh, then the drill at once, so it sees the robots start; the host
is checked first:

  python deploy/drills/drill_preflight.py --models boot-normal.toml,boot-slow-device.toml
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -RobotModels boot-normal.toml,boot-slow-device.toml
  python deploy/drills/boot_check_drill.py --run 1

The drill reads the fleet's frames (Redis) from --since back (the stack's start;
120 s ago by default), orders a pick and a drop per cell, and watches each robot
until its expectations are settled. Exit 0 = every expectation held.
"""

import argparse
import sys
import time
import uuid

from drive_limits_drill import FLEET_HTTP, http, token
from pio_step_drill import Stream
from robot_sim_orders import CELLS, grpc

# How long a robot that must get no work is watched, s.
NO_WORK_S = 60
WAITING = "DevicesAnswer"
NO_ANSWER = "DEVICE_NO_ANSWER_AT_BOOT"

RUNS = {
    1: {"CONDUIT-01": "normal", "CONDUIT-02": "slow"},
    2: {"CONDUIT-01": "dead", "CONDUIT-02": "self_test_fails"},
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

    def starting(self, robot: dict) -> bool:
        check = robot.get("self_check") or {}
        boot_open = check.get("occasion") == "Boot" and not check.get("finished", True)
        return robot.get("run_state") == "Initializing" or boot_open

    def take(self, frame: dict, now: float) -> None:
        for robot in frame.get("robots", []):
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
            if self.starting(robot):
                self.starting_until = now
            elif self.started_at is None and robot.get("run_state") not in (None, "Initializing"):
                self.started_at = now
            if robot.get("current_task"):
                if self.task_at is None:
                    self.task_at = now
                if self.starting(robot):
                    self.task_while_starting.append(now)
        if self.robot_id is None:
            return
        self.alarms = {a.get("code") for a in frame.get("alarms", [])
                       if a.get("source") in (self.robot_id, self.serial)}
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
    if robot.kind == "self_test_fails" and not robot.raised:
        failed.append("no alarm raised")
    return failed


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
    submitted = []
    for cell in CELLS:
        answer = grpc("SubmitOrder", {
            "order_source": "MES",
            "envelope": {"message_id": str(uuid.uuid4())},
            "source_zone_id": cell["pick"], "dest_zone_id": cell["drop"],
            "payload_type": "drill-pallet",
            "steps": [{"kind": "STEP_PICK", "target": cell["pick"]},
                      {"kind": "STEP_DROP", "target": cell["drop"]}],
        })
        if not answer.get("success"):
            sys.exit(f"FAIL: order {cell['pick']} -> {cell['drop']} refused: {answer}")
        submitted.append(answer["orderId"])
        say(f"order {answer['orderId']}: pick {cell['pick']}, drop {cell['drop']}")

    deadline = started + args.timeout
    while time.monotonic() < deadline:
        now = time.monotonic() - started
        for frame in stream.frames():
            for robot in robots.values():
                before = (robot.started_at, robot.task_at, set(robot.raised), len(robot.statuses))
                robot.take(frame, now)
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

    # Its orders end with the drill, so the next run starts with none of them open:
    # a stack stopped under one leaves its mission held.
    for order in submitted:
        grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": order})
    open_until = time.monotonic() + 60
    while time.monotonic() < open_until:
        states = [grpc("GetOrderStatus", {"order_id": order}).get("state") for order in submitted]
        if all(state not in ("ORDER_RECEIVED", "ORDER_PROCESSING", None) for state in states):
            break
        time.sleep(1)
    else:
        print(f"its orders still open a minute after the cancel: {states}")

    failed = 0
    for robot in robots.values():
        print(f"{robot.serial} ({robot.kind}): steps {dict((k, sorted(v)) for k, v in robot.steps_seen.items())} "
              f"waiting for {sorted(robot.waiting_for)} · statuses {robot.statuses} · raised {sorted(robot.raised)}")
        for what in judge(robot):
            failed += 1
            print(f"FAIL {robot.serial} ({robot.kind}): {what}")
    print("PASS" if failed == 0 else f"{failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
