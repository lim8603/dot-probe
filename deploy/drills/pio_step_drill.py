"""A PIO step that times out on the dev stack: its alarm, how it clears, and the report.

Equipment that never gets to a step of the handshake leaves the robot's step
waiting past its time (ADR-085 §#310): the robot raises that step's alarm
(`PIO_TIMEOUT_RECEIVE_NN`, Warning), and how it ends depends on where the robot
stands. Off the dock with its lines down, the alarm clears; on a transfer it
stops in the dock beside the transfer fault and `PIO_HALTED_IN_DOCK`, for a
person to reset at the robot. The robot reports the failed handshake, and the
fleet places the payload by it: a payload that may be aboard holds the mission
for a person rather than end the order (ADR-035).

Each robot picks at its own cell's pick port and drops at its drop port; the
equipment at every port it works stalls as the stack was started with
(`run-local-stack.ps1 -RobotEquipment`, one scenario per robot in roster order).
Two runs, the stack restarted between them:

  --run 1  CONDUIT-01 stall:1  T2  step 2 before docking: raised, cleared off
                                   the dock, the order failed with the payload
                                   still at the pick port
           CONDUIT-02 stall:4  T3  step 5 in the dock before the transfer: it
                                   backs out, raised and cleared, the order
                                   failed with the payload still at the pick port
  --run 2  CONDUIT-01 stall:6  T4  step 6 on the transfer: the step's alarm, the
                                   transfer fault and the halt in the dock stand
                                   and none clears, the robot stays put and
                                   faulted, its mission held
           CONDUIT-02 stall:8  T6  step 9 at the entry node after the transfer:
                                   raised and cleared, the mission held with the
                                   payload on the robot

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
from robot_sim_orders import CELLS, ENDED, grpc

STREAM = "probe:fleet:events"
# How long an alarm that should stand is watched for not clearing, s.
STANDS_S = 60
# How long an alarm that should clear is waited for once the order ended, s.
CLEARS_S = 30
ORIGIN = "PAYLOAD_PLACE_ORIGIN"
BEFORE = "TRANSFER_PHASE_BEFORE"
IN_DOCK = ["PIO_TRANSFER_FAULT", "PIO_HALTED_IN_DOCK"]


def code(stage: int) -> str:
    return f"PIO_TIMEOUT_RECEIVE_{stage:02d}"


# Per robot: the scene, the step that times out, whether its alarm clears, and
# how the order ends: failed, with the phase it reports and the payload's place,
# or held, with the fleet's judgement of the payload where it is sure.
RUNS = {
    1: {"CONDUIT-01": {"scene": "T2", "stage": 2, "clears": True, "phase": BEFORE, "place": ORIGIN},
        "CONDUIT-02": {"scene": "T3", "stage": 5, "clears": True, "phase": BEFORE, "place": ORIGIN}},
    2: {"CONDUIT-01": {"scene": "T4", "stage": 6, "clears": False, "held": None},
        "CONDUIT-02": {"scene": "T6", "stage": 9, "clears": True, "held": "present"}},
}


def held_for(held: list[dict], order: str) -> dict | None:
    """The held mission of `order`, by the id the order was submitted under."""
    return next((h for h in held if order in (h.get("external_id"), h.get("order_id"))), None)


class Stream:
    """The fleet's frames from where the stream stood when made, in order."""

    def __init__(self):
        self.last = self.newest()

    @staticmethod
    def _range(*args: str) -> list[str]:
        out = subprocess.run(
            ["docker", "exec", "probe-redis", "redis-cli", "--raw", *args],
            capture_output=True, text=True, encoding="utf-8", errors="replace", check=True)
        return out.stdout.splitlines()

    def newest(self) -> str:
        """The entry the stream holds last, as Redis numbered it: what the fleet
        adds from now on comes after it, read or not."""
        lines = self._range("XREVRANGE", STREAM, "+", "-", "COUNT", "1")
        return lines[0].strip() if lines else "0-0"

    def records(self) -> list[tuple[str, dict]]:
        """Every record since the last call, each with its entry."""
        found = []
        lines = self._range("XRANGE", STREAM, f"({self.last}", "+", "COUNT", "2000")
        for i, line in enumerate(lines):
            line = line.strip()
            if re.fullmatch(r"\d+-\d+", line):
                self.last = line
            elif line == "payload" and i + 1 < len(lines) and lines[i + 1].startswith("{"):
                found.append((self.last, json.loads(lines[i + 1])))
        return found

    def frames(self) -> list[dict]:
        """Every record since the last call."""
        return [record for _, record in self.records()]


def entry(id_: str) -> tuple[int, int]:
    """A stream entry's place, ordered as the stream ordered its entries."""
    ms, seq = id_.split("-")
    return int(ms), int(seq)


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
    bearer = token()
    # A mission an earlier run left held holds its robot too, and the scenes would
    # fail for it. Where its payload is is a person's call, not the drill's.
    left = http("GET", f"{FLEET_HTTP}/missions/held", bearer) or []
    if left:
        for h in left:
            print(f"held: mission {h.get('mission_id')} order {h.get('external_id')} "
                  f"robot {h.get('robot_id')} · {h.get('judgement')} · {h.get('place')}")
        sys.exit(f"FAIL: {len(left)} mission(s) held from before: settle them, or start "
                 "the stack with -ResetLedger, then run the drill again")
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

    watches = {serial: Watch(serial) for serial in run}
    # How each order ended: its status, or its held mission.
    ends: dict[str, dict] = {}
    last_frame: dict = {}
    # When and where each robot's order ended, for the alarms after it.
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
        held = None
        for serial, (cell, oid) in orders.items():
            if serial in ends:
                continue
            if "held" in run[serial]:
                if held is None:
                    held = http("GET", f"{FLEET_HTTP}/missions/held", bearer) or []
                end = held_for(held, oid)
                if end:
                    say(f"{serial} mission held: {end.get('cause')} · {end.get('judgement')} · "
                        f"{end.get('place')} · resumable {end.get('resumable')}")
            else:
                status = grpc("GetOrderStatus", {"order_id": oid})
                open_ = status.get("state") not in ENDED
                end = None if open_ else status
                if end:
                    say(f"{serial} order {status.get('state')} · {status.get('equipmentFailure')} · "
                        f"payload {status.get('payloadLocation')}")
            if end:
                ends[serial] = end
                frame = watches[serial].frame or {}
                ended_at[serial] = (now, (frame.get("x", 0.0), frame.get("y", 0.0)))

        def over(serial: str, expect: dict) -> bool:
            if serial not in ended_at:
                return False
            waited = now - ended_at[serial][0]
            if expect["clears"]:
                return code(expect["stage"]) in watches[serial].cleared or waited >= CLEARS_S
            return waited >= STANDS_S

        if all(over(s, e) for s, e in run.items()):
            break
        time.sleep(1)

    failures = []
    for serial, expect in run.items():
        watch = watches[serial]
        end = ends.get(serial)
        mine = []
        if end is None:
            mine.append("its mission was not held" if "held" in expect else "its order did not end")
        elif "held" in expect:
            if expect["held"] and end.get("judgement") != expect["held"]:
                mine.append(f"held as {end.get('judgement')}, not {expect['held']}")
        else:
            failure = end.get("equipmentFailure") or {}
            if end.get("state") != "ORDER_FAILED":
                mine.append(f"order {end.get('state')}, not failed")
            if failure.get("phase") != expect["phase"]:
                mine.append(f"reported phase {failure.get('phase')}, not {expect['phase']}")
            if not failure.get("port"):
                mine.append("reported no port")
            if failure.get("cause") != "HANDSHAKE_CAUSE_EQUIPMENT_DELAY":
                print(f"note: {serial} cause {failure.get('cause')}")
            got = (end.get("payloadLocation") or {}).get("kind")
            if got != expect["place"]:
                mine.append(f"payload {got}, not {expect['place']}")
        expected = [code(expect["stage"])] + ([] if expect["clears"] else IN_DOCK)
        for c in expected:
            if c not in watch.raised:
                mine.append(f"{c} never raised")
        if expect["clears"]:
            if code(expect["stage"]) not in watch.cleared:
                mine.append(f"{code(expect['stage'])} never cleared")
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
        failures += [f"{expect['scene']} {serial}: {m}" for m in mine]
        timeline = ", ".join(
            f"{c} {watch.raised[c]:.0f}" + (f"-{watch.cleared[c]:.0f}" if c in watch.cleared else "")
            for c in sorted(watch.raised))
        print(f"| {expect['scene']} | {serial} | {'PASS' if not mine else 'FAIL'} | {timeline} |")

    for f in failures:
        print(f"FAIL: {f}")
    print("PASS" if not failures else f"{len(failures)} expectation(s) failed")
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main())
