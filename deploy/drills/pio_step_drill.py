"""A PIO step that times out on the dev stack: its alarm, how it clears, and the report.

Equipment that never gets to a step of the handshake leaves the robot's step
waiting past its time (ADR-085 §#310): the robot raises that step's alarm
(`PIO_TIMEOUT_RECEIVE_NN`, Warning), and how it ends depends on where the robot
stands. Off the dock with its lines down, the alarm clears; on a transfer it
stops in the dock beside the transfer fault and `PIO_HALTED_IN_DOCK`, for a
person to reset at the robot. The robot reports the failed handshake, and the
fleet places the payload by it.

Each robot picks at its own cell's pick port and drops at its drop port; the
equipment at every port it works stalls as the stack was started with
(`run-local-stack.ps1 -RobotEquipment`, one scenario per robot in roster order).
Two runs, the stack restarted between them:

  --run 1  CONDUIT-01 stall:1  T2  step 2 before docking: raised, cleared off
                                   the dock, the payload still at the pick port
           CONDUIT-02 stall:4  T3  step 5 in the dock before the transfer: it
                                   backs out, raised and cleared, the payload
                                   still at the pick port
  --run 2  CONDUIT-01 stall:6  T4  step 6 on the transfer: the step's alarm, the
                                   transfer fault and the halt in the dock stand
                                   and none clears, the robot stays put and
                                   faulted, its mission held for a person
           CONDUIT-02 stall:8  T6  step 9 at the entry node after the transfer:
                                   raised and cleared, the payload on the robot

The standard protocols have no equipment step in the dock after the transfer,
so a stall cannot time a step out there (T5); nor can the drill press a
robot's reset button.

The drill neither starts nor stops the stack: it submits the two orders and
reads the fleet's event stream (Redis) from where it stood at the start, every
frame, so an alarm that stands for a moment is not missed. Exit 0 = every
expectation held.

  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -RobotEquipment stall:1,stall:4
  python deploy/drills/pio_step_drill.py --run 1
"""

import argparse
import json
import re
import subprocess
import sys
import time
import uuid

from drive_limits_drill import FLEET_HTTP, http, token
from robot_sim_orders import CELLS, grpc

STREAM = "probe:fleet:events"
# How long an alarm that should stand is watched for not clearing, s.
STANDS_S = 60
# Where the payload is, as the order's status names it.
ORIGIN, ON_ROBOT, UNKNOWN = "PAYLOAD_PLACE_ORIGIN", "PAYLOAD_PLACE_ON_ROBOT", "PAYLOAD_PLACE_UNKNOWN"


def code(stage: int) -> str:
    return f"PIO_TIMEOUT_RECEIVE_{stage:02d}"


# Per robot: the scene, the step that times out, the phase its order reports
# and the payload's place, and whether the alarm clears. A stop in the dock
# adds the two that stand with it, and faults the robot: the fleet holds its
# mission rather than end the order.
RUNS = {
    1: {"CONDUIT-01": ("T2", 2, "TRANSFER_PHASE_BEFORE", ORIGIN, True),
        "CONDUIT-02": ("T3", 5, "TRANSFER_PHASE_BEFORE", ORIGIN, True)},
    2: {"CONDUIT-01": ("T4", 6, None, None, False),
        "CONDUIT-02": ("T6", 9, "TRANSFER_PHASE_AFTER", ON_ROBOT, True)},
}
IN_DOCK = ["PIO_TRANSFER_FAULT", "PIO_HALTED_IN_DOCK"]


class Stream:
    """The fleet's frames from where the stream stood when made, in order."""

    def __init__(self):
        self.last = self._newest() or "0-0"

    @staticmethod
    def _range(*args: str) -> list[str]:
        out = subprocess.run(
            ["docker", "exec", "probe-redis", "redis-cli", "--raw", *args],
            capture_output=True, text=True, encoding="utf-8", errors="replace", check=True)
        return out.stdout.splitlines()

    def _newest(self) -> str | None:
        lines = self._range("XREVRANGE", STREAM, "+", "-", "COUNT", "1")
        return lines[0].strip() if lines else None

    def frames(self) -> list[dict]:
        """Every frame since the last call."""
        found = []
        lines = self._range("XRANGE", STREAM, f"({self.last}", "+", "COUNT", "2000")
        for i, line in enumerate(lines):
            line = line.strip()
            if re.fullmatch(r"\d+-\d+", line):
                self.last = line
            elif line == "payload" and i + 1 < len(lines) and lines[i + 1].startswith("{"):
                found.append(json.loads(lines[i + 1]))
        return found


class Watch:
    """What one robot's frames and events showed."""

    def __init__(self, serial: str):
        self.serial = serial
        self.robot_id = None
        self.raised: dict[str, float] = {}
        self.cleared: dict[str, float] = {}
        self.grades: dict[str, str] = {}
        self.frame = None

    def take(self, frame: dict, now: float) -> None:
        for robot in frame.get("robots", []):
            if robot.get("serial_number") == self.serial:
                self.robot_id = robot["robot_id"]
                self.frame = robot
        if self.robot_id is None:
            return
        for event in frame.get("events", []):
            if event.get("robot_id") not in (self.robot_id, self.serial):
                continue
            if event.get("kind") == "AlarmRaised" and event.get("code"):
                self.raised.setdefault(event["code"], now)
                if event.get("severity"):
                    self.grades[event["code"]] = event["severity"]
            elif event.get("kind") == "AlarmCleared":
                self.cleared[event.get("code") or event.get("detail") or ""] = now

    def standing(self, frame: dict) -> set[str]:
        return {a["code"] for a in frame.get("alarms", []) if a.get("source") in (self.robot_id, self.serial)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--run", type=int, choices=sorted(RUNS), required=True)
    parser.add_argument("--timeout", type=float, default=600, help="for the orders to end, s")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    run = RUNS[args.run]
    stream = Stream()
    started = time.monotonic()

    def say(what: str) -> None:
        print(f"{time.monotonic() - started:6.1f} s  {what}")

    orders = {}
    for cell in CELLS:
        answer = grpc("SubmitOrder", {
            "order_source": "MES",
            "envelope": {"message_id": str(uuid.uuid4())},
            "source_zone_id": cell["pick"], "dest_zone_id": cell["drop"],
            "payload_type": "pallet",
            "steps": [{"kind": "STEP_PICK", "target": cell["pick"]},
                      {"kind": "STEP_DROP", "target": cell["drop"]}],
        })
        if not answer.get("success"):
            sys.exit(f"FAIL: order {cell['pick']} -> {cell['drop']} refused: {answer}")
        orders[cell["robot"]] = (cell, answer["orderId"])
        say(f"{cell['robot']} order {answer['orderId']}: pick {cell['pick']}, drop {cell['drop']}")

    bearer = token()
    watches = {serial: Watch(serial) for serial in run}
    statuses: dict[str, dict] = {}
    last_frame: dict = {}
    # Each robot's position and the standing set as its order ended, for the
    # alarms that should stand on after it.
    ended_at: dict[str, tuple[float, tuple[float, float]]] = {}
    deadline = started + args.timeout
    while time.monotonic() < deadline:
        now = time.monotonic() - started
        for frame in stream.frames():
            last_frame = frame
            for watch in watches.values():
                before = set(watch.raised), set(watch.cleared)
                watch.take(frame, now)
                for c in set(watch.raised) - before[0]:
                    say(f"{watch.serial} raised {c} {watch.grades.get(c, '')}")
                for c in set(watch.cleared) - before[1]:
                    say(f"{watch.serial} cleared {c}")
                # A stop in the dock: watched from where it stopped.
                if "PIO_HALTED_IN_DOCK" in watch.raised and watch.serial not in ended_at:
                    frame = watch.frame or {}
                    ended_at[watch.serial] = (now, (frame.get("x", 0.0), frame.get("y", 0.0)))
                    say(f"{watch.serial} stopped in the dock at ({frame.get('x', 0):.3f}, {frame.get('y', 0):.3f})")
        for serial, (cell, oid) in orders.items():
            if serial in statuses or not run[serial][4]:
                continue
            status = grpc("GetOrderStatus", {"order_id": oid})
            if status.get("state") not in ("ORDER_RECEIVED", "ORDER_PROCESSING", None):
                statuses[serial] = status
                frame = watches[serial].frame or {}
                ended_at[serial] = (now, (frame.get("x", 0.0), frame.get("y", 0.0)))
                say(f"{serial} order {status.get('state')} · {status.get('equipmentFailure')} · "
                    f"payload {status.get('payloadLocation')}")
        # Done once every order has ended and an alarm that should stand has had
        # its time to clear, or the ones that should clear have.
        settled = all(
            s in ended_at and (now - ended_at[s][0] >= STANDS_S if not run[s][4]
                               else code(run[s][1]) in watches[s].cleared
                               or now - ended_at[s][0] >= 30)
            for s in run)
        if settled:
            break
        time.sleep(1)

    failures = []
    for serial, (scene, stage, phase, place, clears) in run.items():
        watch = watches[serial]
        status = statuses.get(serial)
        mine = []
        if not clears:
            held = http("GET", f"{FLEET_HTTP}/missions/held", bearer) or []
            if not any(h.get("order_id") == orders[serial][1] for h in held):
                mine.append(f"its mission is not held: {held}")
            status = None
        elif status is None:
            mine.append("its order did not end")
        else:
            failure = status.get("equipmentFailure") or {}
            if status.get("state") != "ORDER_FAILED":
                mine.append(f"order {status.get('state')}, not failed")
            if failure.get("phase") != phase:
                mine.append(f"reported phase {failure.get('phase')}, not {phase}")
            if not failure.get("port"):
                mine.append("reported no port")
            if failure.get("cause") != "HANDSHAKE_CAUSE_EQUIPMENT_DELAY":
                # Expected from the stall; recorded for the first run to settle.
                print(f"note: {serial} cause {failure.get('cause')}")
            got = (status.get("payloadLocation") or {}).get("kind")
            if got != place:
                mine.append(f"payload {got}, not {place}")
        expected = [code(stage)] + ([] if clears else IN_DOCK)
        for c in expected:
            if c not in watch.raised:
                mine.append(f"{c} never raised")
        if clears:
            if code(stage) not in watch.cleared:
                mine.append(f"{code(stage)} never cleared")
            if watch.frame and watch.frame.get("status") == "Fault":
                mine.append("the robot is faulted")
        else:
            for c in expected:
                if c in watch.cleared:
                    mine.append(f"{c} cleared without a reset")
            standing = watch.standing(last_frame)
            for c in expected:
                if c not in standing:
                    mine.append(f"{c} not standing at the end")
            if not watch.frame or watch.frame.get("status") != "Fault":
                mine.append(f"the robot is {(watch.frame or {}).get('status')}, not faulted")
            if serial in ended_at and watch.frame:
                x0, y0 = ended_at[serial][1]
                moved = ((watch.frame["x"] - x0) ** 2 + (watch.frame["y"] - y0) ** 2) ** 0.5
                if moved > 0.01:
                    mine.append(f"moved {moved:.3f} m after stopping in the dock")
        failures += [f"{scene} {serial}: {m}" for m in mine]
        timeline = ", ".join(
            f"{c} {watch.raised[c]:.0f}" + (f"-{watch.cleared[c]:.0f}" if c in watch.cleared else "")
            for c in sorted(watch.raised))
        print(f"| {scene} | {serial} | {'PASS' if not mine else 'FAIL'} | {timeline} |")

    for f in failures:
        print(f"FAIL: {f}")
    print("PASS" if not failures else f"{len(failures)} expectation(s) failed")
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main())
