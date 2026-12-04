"""A person's long press of the reset button at a robot's panel, as the fleet sees it.

Held past the panel's long press and let go, the button asks the robot for a system
reset (ADR-090). The robot refuses one while it moves, and one in automatic with
nothing to recover; the fleet notes each refusal once on its timeline with its
reason. A reset the robot takes ends its process for its agent to start it again:
its frames say so until its broker has one, the fleet notes the reset once, and the
lost link it raises then says the robot is restarting. Three scenes:

  (1) moving     CONDUIT-02 (robot-sim, panel-reset.toml), the button held while it
                 drives a move from N3 to CH: refused, variant `moving`
  (2) automatic  CONDUIT-02 standing idle in automatic: refused, variant
                 `automatic_with_nothing_to_recover`
  (3) taken      CONDUIT-01, a robot server of its own (panel-reset-boot.toml) with
                 PROBE_RESPAWN_EXIT_CODES=75, its button held by its model while it
                 starts up: `robot_system_reset` once, the process ends with 75, and
                 its `robot_comms_lost` carries variant `system_reset`

robot-sim refuses every system reset of its robots, for want of an agent: its
process carries the others. So the stack leaves the first robot out of robot-sim
(-FirstRobotOutside) and the drill runs it, as its agent would, without starting it
again. The move needs the hub CH the seed's -CurveDrill adds. Before a run:

  cargo build -p probe-robot-server --bin robot-serve
  python deploy/drills/drill_preflight.py --models panel-reset.toml
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -FirstRobotOutside -RobotModels panel-reset.toml,panel-reset.toml
  python deploy/drills/panel_reset_drill.py

-RobotModels names the first robot's model too, which robot-sim does not run. The
drill cancels its order however it ends. Exit 0 = every scene held and the order
ended.
"""

import os
import shutil
import subprocess
import sys
import time
import uuid
from pathlib import Path

from boot_check_drill import close
from drive_limits_drill import FLEET_HTTP, http, token
from pio_step_drill import Stream, entry
from robot_sim_orders import grpc

REPO = Path(__file__).resolve().parents[2]
SCRATCH = REPO / "storages" / "panel-reset-drill"
ROBOT_SERVER = REPO / "target" / "debug" / ("robot-serve.exe" if os.name == "nt" else "robot-serve")
ROBOT_SIM = "http://127.0.0.1:21111"
C1, C2 = "CONDUIT-01", "CONDUIT-02"
# The first dev robot's id, as the stack lists it for the fleet.
C1_ID = "11111111-1111-1111-1111-111111111111"
REFUSED = "robot_system_reset_refused"
TAKEN = "robot_system_reset"
COMMS_LOST = "robot_comms_lost"
# The exit a robot server ends with for a system reset, and its agent starts it on.
SYSTEM_RESET_EXIT = 75
# How long the drill holds CONDUIT-02's button, s: past its 2 s long press.
HELD_S = 3
MOVE_TO = "CH"
AUTOMATIC = "automatic_with_nothing_to_recover"
# The timeline notes the scenes ask for, each once, by code, robot and reason.
EXPECTED = ((REFUSED, C2, AUTOMATIC), (REFUSED, C2, "moving"), (TAKEN, C1, None))


class Fleet:
    """What the fleet's stream says from the drill's start: each robot's last frame,
    the alarms standing for it, and the system resets noted on the timeline."""

    def __init__(self):
        self.stream = Stream()
        self.started = time.monotonic()
        self.frames: dict[str, dict] = {}
        self.ids: dict[str, str] = {}
        self.standing: dict[str, dict[str, dict]] = {}
        # (s since the start when read, code, robot id, variant, stream entry), in
        # the order noted. The read time only tells the log; what came before a
        # press is told by the entry, as a note read late was still added early.
        self.notes: list[tuple[float, str, str, str | None, str]] = []

    def now(self) -> float:
        return time.monotonic() - self.started

    def read(self) -> None:
        for at, record in self.stream.records():
            if "robots" in record:
                for robot in record["robots"]:
                    self.frames[robot.get("serial_number")] = robot
                    self.ids[robot.get("serial_number")] = robot.get("robot_id")
                self.standing = {}
                for alarm in record.get("alarms", []):
                    self.standing.setdefault(alarm.get("source"), {})[alarm.get("code")] = alarm
            elif record.get("type") == "AlarmRaised" and record.get("alarm_code") in (REFUSED, TAKEN):
                variant = (record.get("params") or {}).get("variant")
                self.notes.append((self.now(), record["alarm_code"], record.get("source"), variant, at))
                print(f"{self.now():6.1f} s  noted {record['alarm_code']} {variant or ''} for {record.get('source')}")

    def until(self, holds, within: float) -> bool:
        """Reads until `holds()` or `within` s pass; whether it held."""
        deadline = time.monotonic() + within
        while time.monotonic() < deadline:
            self.read()
            if holds():
                return True
            time.sleep(0.2)
        return False

    def noted(self, code: str, serial: str, variant: str | None = None, since: str = "0-0") -> list[float]:
        """When `code` was noted for `serial` (with `variant`, when given), in the
        stream after entry `since`."""
        robot = self.ids.get(serial)
        return [at for at, c, source, v, added in self.notes
                if c == code and source == robot and (variant is None or v == variant)
                and entry(added) > entry(since)]


def judge_notes(notes: list[tuple[float, str, str, str | None, str]], ids: dict[str, str],
                pressed: dict[str, str]) -> list[str]:
    """What failed in the fleet's timeline `notes` (s read, code, robot id, variant,
    stream entry), none when it holds exactly [`EXPECTED`], each once and each
    refusal added to the stream after the press that asked for it (`pressed`, the
    stream's newest entry as the press began, by reason). `ids` names each serial's
    robot."""
    serial_of = {robot: serial for serial, robot in ids.items()}
    failed = []
    counted: dict[tuple, int] = {}
    for at, code, source, variant, added in notes:
        key = (code, serial_of.get(source, source), variant)
        if key not in EXPECTED:
            failed.append(f"{code} {variant or ''} for {key[1]} at {at:.1f} s: no scene asked for it")
        elif code == REFUSED and (variant not in pressed or entry(added) <= entry(pressed[variant])):
            failed.append(f"{code} {variant} for {key[1]} read at {at:.1f} s, added to the stream before its press")
        else:
            counted[key] = counted.get(key, 0) + 1
    for key in EXPECTED:
        if counted.get(key, 0) != 1:
            failed.append(f"{key[0]} {key[2] or ''} for {key[1]} noted {counted.get(key, 0)} times, not once")
    return failed


def run_robot_of_its_own() -> subprocess.Popen:
    """Starts CONDUIT-01 as a robot server on the stack's broker, with an agent that
    would start it again on a system reset's exit, and a fresh data folder."""
    if not ROBOT_SERVER.exists():
        sys.exit(f"FAIL: no {ROBOT_SERVER}: build it first (see the drill's notes)")
    data = SCRATCH / "data"
    shutil.rmtree(data, ignore_errors=True)
    data.mkdir(parents=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("PROBE_TLS_")}
    env.update({
        "ROBOT_ID": C1_ID,
        "CONDUIT_BROKER_HOST": "127.0.0.1",
        "CONDUIT_BROKER_PORT": "1883",
        "ROBOT_DATA_DIR": str(data),
        "ROBOT_PEER_ADDR": "127.0.0.1:0",
        "PROBE_RESPAWN_EXIT_CODES": str(SYSTEM_RESET_EXIT),
        "RUST_LOG": "info",
    })
    log = open(SCRATCH / "robot-1.log", "w", encoding="utf-8")
    model = REPO / "deploy" / "robot-sim" / "panel-reset-boot.toml"
    return subprocess.Popen([str(ROBOT_SERVER), str(model)], env=env, stdout=log, stderr=subprocess.STDOUT)


def hold_reset(fleet: Fleet, serial: str, reason: str, pressed: dict) -> None:
    """Holds `serial`'s panel button for [`HELD_S`] through robot-sim and lets it go,
    noting in `pressed` the stream's newest entry as the press began, by the `reason`
    it is to be refused for."""
    pressed[reason] = fleet.stream.newest()
    http("POST", f"{ROBOT_SIM}/robots/{fleet.ids[serial]}/reset?held_s={HELD_S}", token())
    print(f"{fleet.now():6.1f} s  {serial}'s reset button held {HELD_S} s and let go")


def main() -> int:
    sys.stdout.reconfigure(line_buffering=True)
    SCRATCH.mkdir(parents=True, exist_ok=True)
    if http("GET", f"{FLEET_HTTP}/missions/held", token()):
        sys.exit("FAIL: a mission held from before: settle it, then run again")
    fleet = Fleet()
    failed: list[str] = []
    robot = run_robot_of_its_own()
    print(f"{fleet.now():6.1f} s  {C1} started as a robot server of its own (pid {robot.pid})")
    orders: list[str] = []
    # The stream's newest entry as each press of CONDUIT-02's began, by the reason
    # it is to be refused for.
    pressed: dict[str, str] = {}
    try:
        idle = lambda: (fleet.frames.get(C2, {}).get("run_state") == "Idle"  # noqa: E731
                        and not fleet.frames[C2].get("current_task"))
        if not fleet.until(idle, 60):
            failed.append(f"{C2} never stood idle: {fleet.frames.get(C2)}")
            return 1

        # (2) Idle in automatic, nothing to recover.
        hold_reset(fleet, C2, AUTOMATIC, pressed)
        if not fleet.until(lambda: fleet.noted(REFUSED, C2, AUTOMATIC, pressed[AUTOMATIC]), 15):
            failed.append("(2) no refusal for automatic with nothing to recover")

        # (1) Moving.
        answer = grpc("SubmitOrder", {
            "order_source": "MES",
            "envelope": {"message_id": str(uuid.uuid4())},
            "kind": "ORDER_KIND_MOVE", "dest_zone_id": MOVE_TO, "robot": C2,
        })
        if not answer.get("success"):
            failed.append(f"(1) the move was refused: {answer}")
        else:
            orders.append(answer["orderId"])
            print(f"{fleet.now():6.1f} s  order {answer['orderId']}: move {C2} to {MOVE_TO}")
            moving = lambda: abs(fleet.frames.get(C2, {}).get("velocity") or 0.0) > 0.1  # noqa: E731
            if not fleet.until(moving, 60):
                failed.append(f"(1) {C2} never drove: {fleet.frames.get(C2)}")
            else:
                hold_reset(fleet, C2, "moving", pressed)
                if not fleet.until(lambda: fleet.noted(REFUSED, C2, "moving", pressed["moving"]), 15):
                    failed.append("(1) no refusal for moving")

        # (3) Taken while starting up.
        try:
            code = robot.wait(timeout=max(0.0, 90 - fleet.now()))
        except subprocess.TimeoutExpired:
            code = None
        fleet.read()
        print(f"{fleet.now():6.1f} s  {C1}'s process ended with {code}")
        if code != SYSTEM_RESET_EXIT:
            failed.append(f"(3) {C1}'s process ended with {code}, not {SYSTEM_RESET_EXIT}")
        if not fleet.until(lambda: fleet.noted(TAKEN, C1), 10):
            failed.append(f"(3) no {TAKEN} for {C1}")
        lost = lambda: (fleet.standing.get(fleet.ids.get(C1), {}).get(COMMS_LOST, {})  # noqa: E731
                        .get("params", {}).get("variant"))
        if not fleet.until(lambda: lost() is not None, 30):
            failed.append(f"(3) no {COMMS_LOST} for {C1}")
        elif lost() != "system_reset":
            failed.append(f"(3) {COMMS_LOST} for {C1} says {lost()!r}, not 'system_reset'")

        # Each noted once and nothing else: a refusal is a frame's once, a reset a
        # boot's; a note that comes late is read for a few seconds more.
        fleet.until(lambda: False, 5)
        failed.extend(judge_notes(fleet.notes, fleet.ids, pressed))
    finally:
        if robot.poll() is None:
            robot.kill()
            failed.append(f"{C1}'s process still ran at the end: stopped")
        left_open = close(orders)
        if left_open:
            failed.append(f"its order still open a minute after the cancel: {left_open}")
        for what in failed:
            print(f"FAIL {what}")
        print("PASS" if not failed else f"{len(failed)} failed")
    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
