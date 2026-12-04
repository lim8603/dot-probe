"""The handover drill: what the fleet hands a robot as it comes back, through the real Solution, fleet and robot-sim (ADR-088).

A robot that comes back to the fleet, after a lost link or a reboot, is told what
holds now in the fleet's handover for its boot, not by the messages it missed.
The drill makes a robot miss something and reads, from the fleet's side (its
frames in Redis, its alarms, its order states), what the robot did once back:

  --run 1  (1) latched while away  CONDUIT-02's link is cut, as a cable pulled,
                                   and the fleet's emergency stop latch is
                                   engaged while it is off: once back, the
                                   robot stands in its emergency stop with its
                                   alarm raised, as CONDUIT-01, on the link
                                   throughout, does
  --run 2  (3) rebooted mid-task   CONDUIT-01, a robot server of its own
                                   (handover-reboot.toml), is killed driving a
                                   move and started again on the same data
                                   folder, a new boot: the fleet ends the work
                                   it came back without, completing it sent
                                   again, failing it reported upstream or
                                   holding it for a person, and the robot takes
                                   work again

The fleet engages its latch only for an immediate stop of the solution it serves,
and a live solution stops only gracefully, so run 1 engages it as a fleet
restart reads it back: the drill adds an engage row to the fleet's latch ledger
while CONDUIT-02 is cut and restarts the fleet, which restores the latch. What
reaches the robot is the same handover either way. However the run ends, the
drill releases the latch, resets each robot at its panel and takes the ledger
rows it added away again, leaving the ledger as it found it.

Run 1 on the dev stack, the host checked first, the fleet naming its install
when the host has more than one:

  python deploy/drills/drill_preflight.py
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -RobotModels panel-reset.toml,panel-reset.toml -SwInstanceId <id>
  python deploy/drills/handover_drill.py --run 1 --sw-instance-id <id>

Run 2 leaves the first robot out of robot-sim; the drill runs it. The move needs
the hub CH the seed's -CurveDrill adds:

  cargo build -p probe-robot-server --bin robot-serve
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -FirstRobotOutside -SwInstanceId <id>
  python deploy/drills/handover_drill.py --run 2

Exit 0 = every expectation held and the drill left nothing behind.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

from boot_check_drill import close
from drive_limits_drill import FLEET_HTTP, http, token
from link_loss_drill import World, move
from robot_sim_orders import ENDED, grpc

REPO = Path(__file__).resolve().parents[2]
STACK = REPO / "storages" / "local-stack"
SCRATCH = REPO / "storages" / "handover-drill"
ROBOT_SERVER = REPO / "target" / "debug" / ("robot-serve.exe" if os.name == "nt" else "robot-serve")
ROBOT_SIM = "http://127.0.0.1:21111"
C1, C2 = "CONDUIT-01", "CONDUIT-02"
# The first dev robot's id, as the stack lists it for the fleet.
C1_ID = "11111111-1111-1111-1111-111111111111"
LEDGER_CONTAINER, LEDGER_DB = "probe-timescale", "probe_fleet"
# The cause the drill's engage row names, read back as a solution's immediate stop.
DRILL_CAUSE = {"kind": "immediate_stop", "solution": "handover-drill"}
EMERGENCY = "Emergency"
COMMS_LOST = "robot_comms_lost"
MOVE_TO = "CH"
# How long a robot is given to stand in its emergency stop once back, s.
STOPPED_WITHIN_S = 30
# How fast a robot may seem to move and still stand, m/s.
STILL_MPS = 0.02
# How long the drill waits for a rebooted robot's order to end or be held, s.
REBOOT_SETTLE_S = 120
# How long a rebooted robot whose work ended is given to stand ready again, s.
FREE_WITHIN_S = 30


def sql(query: str) -> list[list[str]]:
    """Rows of `query` on the fleet's dev ledger, each a list of its columns."""
    out = subprocess.run(
        ["docker", "exec", LEDGER_CONTAINER, "psql", "-U", "probe", "-d", LEDGER_DB, "-tAF|", "-c", query],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=True)
    return [line.split("|") for line in out.stdout.splitlines() if line.strip()]


class Latch:
    """The fleet's emergency stop latch ledger, as the drill found it and what it
    added since."""

    def __init__(self):
        rows = sql("SELECT coalesce(max(id), 0) FROM ledger.estop_latch")
        self.base = int(rows[0][0])
        last = sql("SELECT engaged FROM ledger.estop_latch ORDER BY id DESC LIMIT 1")
        self.engaged_before = bool(last) and last[0][0] == "t"

    def engage(self) -> None:
        sql("INSERT INTO ledger.estop_latch (engaged, cause) "
            f"VALUES (true, '{json.dumps(DRILL_CAUSE)}'::jsonb)")

    def added(self) -> list[list[str]]:
        return sql(f"SELECT id, engaged FROM ledger.estop_latch WHERE id > {self.base} ORDER BY id")

    def take_back(self) -> list[str]:
        """Takes the rows added since away; what is left wrong."""
        sql(f"DELETE FROM ledger.estop_latch WHERE id > {self.base}")
        failed = []
        if self.added():
            failed.append(f"latch ledger rows past {self.base} still there: {self.added()}")
        if Latch().base != self.base:
            failed.append(f"latch ledger ends at {Latch().base}, not {self.base} as found")
        return failed


def restart_fleet(w: World, sw_instance_id: str | None) -> None:
    """Kills the fleet and starts it again on the same ledger, as fleet_restart_drill does."""
    pid = next((int(line.split()[0]) for line in (STACK / "stack.pids").read_text().splitlines()
                if len(line.split()) == 2 and line.split()[1] == "fleet"), None)
    if pid is None:
        sys.exit("FAIL: no fleet pid in the stack's stack.pids: start the stack first")
    subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True, check=False)
    w.say(f"killed the fleet (pid {pid})")
    cmd = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
           str(REPO / "deploy" / "run-local-stack.ps1"), "-RestartFleet", "-Plaintext", "-NoPatrol"]
    if sw_instance_id:
        cmd += ["-SwInstanceId", sw_instance_id]
    # The started fleet inherits the script's output handles: read through a pipe,
    # the output would not end until the new fleet does.
    with open(SCRATCH / "fleet-restart.out", "wb") as out:
        subprocess.run(cmd, stdout=out, stderr=subprocess.STDOUT, check=False)
    w.say("fleet started again")


def cut(w: World, serial: str, on: bool) -> None:
    """Cuts `serial`'s link to the fleet's broker as a cable pulled, or ends the cut."""
    url = f"{ROBOT_SIM}/robots/{w.robot_id(serial)}/causes/fleet_link_lost"
    if on:
        http("PUT", url, token(), {"mode": "cut"})
    else:
        http("DELETE", url, token())
    w.say(f"{serial}'s link {'cut' if on else 'back'}")


def emergency_on(w: World, serial: str) -> list[str]:
    """The alarms standing on `serial` at the Emergency grade."""
    robot = w.robot_id(serial)
    return sorted(code for (source, code), grade in w.standing.items()
                  if str(source) == robot and grade == EMERGENCY)


def stands(w: World, serial: str) -> bool:
    return abs(w.robot[serial].get("velocity") or 0.0) < STILL_MPS


def until(w: World, holds, within: float) -> bool:
    deadline = time.monotonic() + within
    while time.monotonic() < deadline:
        w.pump()
        if holds():
            return True
        time.sleep(0.3)
    return False


def judge_latched(back_in_stop: list[str], stood: bool, other_in_stop: list[str]) -> list[str]:
    """What failed in scene (1): the robot cut while the latch was engaged stands in
    its emergency stop once back (`back_in_stop`, its Emergency alarms; `stood`),
    and the robot on the link throughout shows the latch was read back at all."""
    failed = []
    if not other_in_stop:
        failed.append(f"(1) {C1} never in emergency stop: the latch was not read back")
    if not back_in_stop:
        failed.append(f"(1) {C2} back with no Emergency alarm standing within {STOPPED_WITHIN_S} s")
    elif not stood:
        failed.append(f"(1) {C2} in emergency stop {back_in_stop} but still moving")
    return failed


def run_latched(w: World, sw_instance_id: str | None) -> list[str]:
    latch = Latch()
    if latch.engaged_before:
        sys.exit("FAIL: the fleet's emergency stop latch is engaged already: release it, then run again")
    failed: list[str] = []
    cut_on = False
    try:
        if not until(w, lambda: all(s in w.robot and not w.robot[s].get("current_task") for s in (C1, C2)), 60):
            return [f"the robots never stood idle: {sorted(w.robot)}"]
        cut(w, C2, True)
        cut_on = True
        until(w, lambda: False, 3)
        latch.engage()
        w.say(f"engage row added to the latch ledger past {latch.base}")
        restart_fleet(w, sw_instance_id)
        other = []
        if until(w, lambda: bool(emergency_on(w, C1)), 60):
            other = emergency_on(w, C1)
            w.say(f"{C1} in emergency stop: {other}")
        cut(w, C2, False)
        cut_on = False
        back = []
        if until(w, lambda: bool(emergency_on(w, C2)), STOPPED_WITHIN_S):
            back = emergency_on(w, C2)
            w.say(f"{C2} back in emergency stop: {back}, {w.robot[C2].get('status')}")
        until(w, lambda: False, 3)
        failed += judge_latched(back, stands(w, C2), other)
    finally:
        if cut_on:
            cut(w, C2, False)
        failed += settle_latch(w, latch)
    return failed


def settle_latch(w: World, latch: Latch) -> list[str]:
    """Releases the latch, resets each robot at its panel and takes the ledger rows
    the drill added away; what is left wrong."""
    failed = []
    try:
        http("POST", f"{FLEET_HTTP}/estop/release", token(), {})
        w.say("latch released")
    except Exception as e:  # noqa: BLE001 - a latch the restart never read is not engaged
        w.say(f"latch release: {e}")
    for serial in (C1, C2):
        if serial in w.robot:
            try:
                http("POST", f"{ROBOT_SIM}/robots/{w.robot_id(serial)}/reset", token())
            except Exception as e:  # noqa: BLE001 - each robot is still tried
                failed.append(f"{serial}'s reset: {e}")
    if not until(w, lambda: not emergency_on(w, C1) and not emergency_on(w, C2), 30):
        failed.append(f"still in emergency stop after the release and reset: "
                      f"{C1} {emergency_on(w, C1)}, {C2} {emergency_on(w, C2)}")
    failed += latch.take_back()
    return failed


def run_robot_of_its_own(fresh: bool, boot: int) -> subprocess.Popen:
    """Starts CONDUIT-01 as a robot server on the stack's broker, its data folder
    emptied first when `fresh`."""
    if not ROBOT_SERVER.exists():
        sys.exit(f"FAIL: no {ROBOT_SERVER}: build it first (see the drill's notes)")
    data = SCRATCH / "data"
    if fresh:
        shutil.rmtree(data, ignore_errors=True)
    data.mkdir(parents=True, exist_ok=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("PROBE_TLS_")}
    env.update({
        "ROBOT_ID": C1_ID,
        "CONDUIT_BROKER_HOST": "127.0.0.1",
        "CONDUIT_BROKER_PORT": "1883",
        "ROBOT_DATA_DIR": str(data),
        "ROBOT_PEER_ADDR": "127.0.0.1:0",
        "RUST_LOG": "info",
    })
    log = open(SCRATCH / f"robot-1-boot-{boot}.log", "w", encoding="utf-8")
    model = REPO / "deploy" / "robot-sim" / "handover-reboot.toml"
    return subprocess.Popen([str(ROBOT_SERVER), str(model)], env=env, stdout=log, stderr=subprocess.STDOUT)


def judge_reboot(state: str | None, held: bool, free: bool) -> list[str]:
    """What failed in scene (3), the fleet's word on the work of a robot rebooted
    mid-task (ADR-088).

    The order completes (sent again), fails reported upstream as work the robot
    came back without, or is held for a person (`held`); then the robot takes
    work again (`free`: ready, holding no task), unless it is held with the work.
    An order still open is the fleet saying nothing, whatever alarm stands: a
    drive stall says the robot stands, not what became of its work.
    """
    failed = []
    if held:
        return failed
    if state not in ("ORDER_COMPLETED", "ORDER_FAILED"):
        failed.append(f"(3) the order {state} {REBOOT_SETTLE_S} s after the reboot: "
                      f"neither ended by the fleet nor held for a person")
    if not free:
        failed.append(f"(3) {C1} does not take work again: not ready, or a task still on it")
    return failed


def run_rebooted(w: World) -> list[str]:
    failed: list[str] = []
    orders: list[str] = []
    robot = run_robot_of_its_own(fresh=True, boot=1)
    w.say(f"{C1} started as a robot server of its own (pid {robot.pid})")
    try:
        idle = lambda: C1 in w.robot and w.robot[C1].get("status") == "Ready" \
            and not w.robot[C1].get("current_task")  # noqa: E731
        if not until(w, idle, 90):
            return [f"(3) {C1} never stood ready: {w.robot.get(C1)}"]
        order = move(w, C1, MOVE_TO)
        orders.append(order)
        if not until(w, lambda: not stands(w, C1), 60):
            return [f"(3) {C1} never drove: {w.robot.get(C1)}"]
        until(w, lambda: False, 2)
        robot.kill()
        robot.wait()
        w.say(f"{C1} killed driving, its order {grpc('GetOrderStatus', {'order_id': order}).get('state')}")
        until(w, lambda: any(c == COMMS_LOST for c in alarms_on(w, C1)), 20)
        robot = run_robot_of_its_own(fresh=False, boot=2)
        w.say(f"{C1} started again on the same data folder (pid {robot.pid})")
        deadline = time.monotonic() + REBOOT_SETTLE_S
        state = None
        held = False
        while time.monotonic() < deadline:
            w.pump()
            state = grpc("GetOrderStatus", {"order_id": order}).get("state")
            held = any(order in json.dumps(m) for m in held_missions())
            if state in ENDED or held:
                break
            time.sleep(1)
        free = until(w, idle, FREE_WITHIN_S)
        r = w.robot.get(C1, {})
        w.say(f"{C1}'s order {state} · held {held} · alarms on it {alarms_on(w, C1)} · "
              f"the fleet shows it {r.get('status')} on task {r.get('current_task')}")
        failed += judge_reboot(state, held, free)
    finally:
        left = close(orders)
        if left:
            failed.append(f"its order still open a minute after the cancel: {left}")
        if robot.poll() is None:
            robot.kill()
            robot.wait()
    return failed


def alarms_on(w: World, serial: str) -> list[str]:
    """Every alarm standing on `serial`, by code."""
    robot = w.robot_id(serial) if serial in w.robot else None
    return sorted(code for (source, code) in w.standing if str(source) == robot)


def held_missions() -> list[dict]:
    listing = http("GET", f"{FLEET_HTTP}/missions/held", token())
    return listing.get("items", []) if isinstance(listing, dict) else listing


def main() -> int:
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--run", type=int, choices=(1, 2), required=True)
    parser.add_argument("--sw-instance-id", help="the fleet install the stack names, for its restart")
    args = parser.parse_args()
    SCRATCH.mkdir(parents=True, exist_ok=True)
    if held_missions():
        sys.exit("FAIL: a mission held from before: settle it, then run again")
    w = World(still_s=3600)
    failed = run_latched(w, args.sw_instance_id) if args.run == 1 else run_rebooted(w)
    for what in failed:
        print(f"FAIL {what}")
    print("PASS" if not failed else f"{len(failed)} failed")
    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
