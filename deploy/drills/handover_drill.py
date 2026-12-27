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
  --run 3  (2) pause lost          CONDUIT-01 stands on one lane by its
                                   emergency stop, just short of where it
                                   crosses another; CONDUIT-02, sent along the
                                   other, does not hear the fleet for longer
                                   than its link takes to drop, so the pause
                                   the fleet's drive shadow sends it (ADR-103)
                                   is lost on the way; once it hears again the
                                   fleet sends the pause again and the robot
                                   stands short of the first, and stays paused
  --run 4  (4) put at a node       CONDUIT-02 is let on along the slow lane to
                                   its dead end SDB1, and CONDUIT-01, a robot
                                   server of its own off the network, comes
                                   back standing at SDB1, as a robot carried
                                   there while off: the fleet's drive shadow
                                   reads it at the node on the way let on and
                                   pauses CONDUIT-02, which stays paused while
                                   CONDUIT-01 stands there, heard or not, with
                                   no Resume sent it; carried off and heard
                                   again at W2, CONDUIT-01 leaves the way
                                   clear, and CONDUIT-02 is resumed once and
                                   drives on to SDB1, not paused again

Run 3 draws the live solution again with the seed's -ShadowDrill lanes, and
however it ends draws it again without them, which gives back the layout found:
the fleet's world hash must read as it did before the run. It listens on the
broker to what the fleet sends CONDUIT-02, so a pause let go is laid to the
fleet (a Resume sent) or to the robot (none sent). Do not run it while another
session measures or gates on the host, for it draws the layout twice.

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

Run 3 needs robots with an emergency stop button and a panel to reset it, on the
live layout as the seed draws it with -CurveDrill -WorkDone stay -DriveLimits:

  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -RobotModels handover-pause.toml,handover-pause.toml -SwInstanceId <id>
  python deploy/drills/handover_drill.py --run 3 --sw-instance-id <id>

Should the two robots stand too near to leave the lanes after the scene, run 3
starts the stack afresh, on an empty ledger and with these same robots, before it
draws the layout back.

Run 4 draws the lanes as run 3 does and leaves the first robot out of robot-sim,
as run 2; the drill starts CONDUIT-01 itself, on an emptied data folder each
time, where its model says it starts:

  cargo build -p probe-robot-server --bin robot-serve
  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -FirstRobotOutside -SwInstanceId <id>
  python deploy/drills/handover_drill.py --run 4 --sw-instance-id <id>

It holds CONDUIT-02 paused past the fleet's drive stall timeout, which must then
be alarmed. CONDUIT-01 is left off the network at W2, outside the work area, when it ends.

Exit 0 = every expectation held and the drill left nothing behind.
"""

import argparse
import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path

from boot_check_drill import close
from drill_common import stack_robot_id
from drive_limits_drill import FLEET_HTTP, http, token
from link_loss_drill import World, move
from robot_sim_orders import ENDED, grpc

REPO = Path(__file__).resolve().parents[2]
STACK = REPO / "storages" / "local-stack"
SCRATCH = REPO / "storages" / "handover-drill"
ROBOT_SERVER = REPO / "target" / "debug" / ("robot-serve.exe" if os.name == "nt" else "robot-serve")
ROBOT_SIM = "http://127.0.0.1:21111"
C1, C2 = "CONDUIT-01", "CONDUIT-02"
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
# How long a rebooted robot standing ready is given to carry out a new order, s.
WORK_AGAIN_S = 240
# The live layout as the seed draws it, the run 3 lanes added with -ShadowDrill.
SEED = REPO / "deploy" / "seed-protocol-port.ps1"
SEED_ARGS = ["-Plaintext", "-Redraw", "-CurveDrill", "-WorkDone", "stay", "-DriveLimits"]
# Where the -ShadowDrill lanes cross, with no node there, m.
CROSSING = (6.5, 3.0)
# How far short of the crossing CONDUIT-01's button is pressed, m: it stops a
# little further on, still clear of the other lane, so the fleet reads it on
# its own lane and starts CONDUIT-02 on the other.
PRESS_SHORT_M = 1.4
# How near the crossing CONDUIT-02 is, under way, when it stops hearing, m: just
# short of where the shadow first pauses it, about 2.05 m out on the slow lane,
# so the pause is sent while it is deaf. Deaf further out, it stops at the end of what
# it was released before the shadow reaches the other robot, and the pause
# comes only once it hears again.
DEAF_WITHIN_M = 2.25
# How long CONDUIT-02 hears nothing, s: past its 5 s keepalive twice over, so
# its link drops and the bytes held for it go with it; heard late, a pause would
# not be lost.
DEAF_S = 12
# How long CONDUIT-02 is given to stand paused once it hears again, s.
PAUSED_WITHIN_S = 5
# How long it has to stay paused after, s.
HOLD_PAUSED_S = 10
# How near CONDUIT-02 may come to CONDUIT-01 and still be kept apart, centre to
# centre, m: the dev model's size of 1 m.
APART_M = 1.0
LINK_LOST = "FLEET_LINK_LOST"
BROKER = ("127.0.0.1", 1883)
PAUSE, RESUME = 3, 4
# How long a lane robot is given to reach a node across the slow lane, s: its 7 m
# at 0.05 m/s and the way there.
LANE_MOVE_S = 480
# How long CONDUIT-02 is given to back off to the lane's end after the scene, s:
# its 2 m or so at 0.05 m/s and a turn.
BACK_OFF_S = 180
RUN3_MODELS = "handover-pause.toml,handover-pause.toml"
# How long the drill waits after the stack starts afresh before drawing the
# layout, s: past the fleet's window for claiming its moves back, which is
# FLEET_RECOVERY_CLAIM_S, 120 s unless set.
CLAIM_WINDOW_S = 135
# Run 4: the slow lane's dead end CONDUIT-01 is put at, and the wait node W2,
# where it starts and is carried off to, each with where it stands, m. W2 lies
# outside the work area and off every way the scene drives: a robot off the
# network keeps what it stood on, and one left in the work area holds the zone
# from CONDUIT-02 until it is heard again.
PUT_AT = ("SDB1", (3.0, 5.0))
CARRIED_TO = ("W2", (3.0, 23.0))
# How near SDB1 CONDUIT-02, under way on the slow lane past SDB0 (10, 1), is
# when CONDUIT-01 is put there, m: well into the link to it, so the way to SDB1
# was let on.
PUT_WITHIN_M = 6.5
# How near a reported pose must be to where a robot was started to read as heard
# there, m: the simulated pose is exact.
HEARD_AT_M = 0.1
# How long a robot server is given to be heard standing ready, s.
BOOT_S = 90
# How long CONDUIT-02 stays held past the fleet's drive stall timeout, s: long
# enough for the stall alarm to be read in a frame.
PAST_STALL_S = 10
# How long CONDUIT-01 stays off the network once its comms are lost, s.
UNHEARD_S = 5
# How long CONDUIT-02 is given to be resumed once the way is clear, s.
RESUMED_WITHIN_S = 10
# The most pauses the fleet may send a robot that holds still through one hold:
# the first and one resent across a frame not yet showing it paused.
PAUSES_HELD_MAX = 2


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
        # A stop of one robot is a row of the same table, and is not the fleet's.
        last = sql("SELECT engaged FROM ledger.estop_latch WHERE robot_id IS NULL ORDER BY id DESC LIMIT 1")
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
    """Releases the latch and resumes the robots it holds, resets each at its panel and
    takes the ledger rows the drill added away; what is left wrong."""
    failed = []
    try:
        http("POST", f"{FLEET_HTTP}/estop/release", token(), {})
        http("POST", f"{FLEET_HTTP}/estop/resume", token(), {})
        w.say("latch released and the robots resumed")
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


def run_robot_of_its_own(fresh: bool, boot: int, start: tuple[float, float] | None = None,
                         loaded: bool = False) -> subprocess.Popen:
    """Starts CONDUIT-01 as a robot server on the stack's broker, its data folder
    emptied first when `fresh`, at `start` (x, y, m) when given, else where its
    model starts it, with a payload on its conveyor when `loaded`: a process started
    again knows of none by itself. Only a fresh robot starts where its model says: one
    started on its data folder stands where it last stood."""
    if not ROBOT_SERVER.exists():
        sys.exit(f"FAIL: no {ROBOT_SERVER}: build it first (see the drill's notes)")
    data = SCRATCH / "data"
    if fresh:
        shutil.rmtree(data, ignore_errors=True)
    data.mkdir(parents=True, exist_ok=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("PROBE_TLS_")}
    env.update({
        "ROBOT_ID": stack_robot_id(0),
        "CONDUIT_BROKER_HOST": "127.0.0.1",
        "CONDUIT_BROKER_PORT": "1883",
        "ROBOT_DATA_DIR": str(data),
        "ROBOT_PEER_ADDR": "127.0.0.1:0",
        "RUST_LOG": "info",
    })
    log = open(SCRATCH / f"robot-1-boot-{boot}.log", "w", encoding="utf-8")
    model = REPO / "deploy" / "robot-sim" / "handover-reboot.toml"
    if start is not None:
        text = model.read_text(encoding="utf-8")
        line = "start = { x = 14.0, y = 30.0 }"
        if line not in text:
            sys.exit(f"FAIL: {model} no longer reads `{line}`: the drill cannot move its start")
        model = SCRATCH / f"robot-1-boot-{boot}.toml"
        model.write_text(text.replace(line, f"start = {{ x = {start[0]}, y = {start[1]} }}"), encoding="utf-8")
    if loaded:
        text = model.read_text(encoding="utf-8")
        if text.count("[attachment]\n") != 1:
            sys.exit(f"FAIL: {model} no longer has one [attachment]: the drill cannot load it")
        model = SCRATCH / f"robot-1-boot-{boot}.toml"
        model.write_text(text.replace("[attachment]\n", "[attachment]\nloaded = true\n"), encoding="utf-8")
    return subprocess.Popen([str(ROBOT_SERVER), str(model)], env=env, stdout=log, stderr=subprocess.STDOUT)


def judge_reboot(state: str | None, held: bool, free: bool, worked: bool | None) -> list[str]:
    """What failed in scene (3), the fleet's word on the work of a robot rebooted
    mid-task (ADR-088).

    The order completes (sent again), fails reported upstream as work the robot
    came back without, or is held for a person (`held`, read by the order's id);
    then the robot takes work again, unless it is held with the work: it stands
    ready holding no task (`free`), and a new order sent it then completes
    (`worked`; `None` when none was sent). Standing ready says nothing of work a
    robot would refuse. An order still open is the fleet saying nothing,
    whatever alarm stands: a drive stall says the robot stands, not what became
    of its work.
    """
    failed = []
    if held:
        return failed
    if state not in ("ORDER_COMPLETED", "ORDER_FAILED"):
        failed.append(f"(3) the order {state} {REBOOT_SETTLE_S} s after the reboot: "
                      f"neither ended by the fleet nor held for a person")
    if not free:
        failed.append(f"(3) {C1} does not take work again: not ready, or a task still on it")
    elif not worked:
        failed.append(f"(3) {C1} stands ready but did not carry out a new order within {WORK_AGAIN_S} s")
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
        worked = None
        if free and not held:
            # Somewhere it does not stand, so the order needs it to drive: N1 once
            # the first order took it to CH, else CH.
            again_to = "N1" if state == "ORDER_COMPLETED" else MOVE_TO
            worked = drive(w, C1, again_to, WORK_AGAIN_S)
            w.say(f"{C1} sent to {again_to} after the reboot: {'done' if worked else 'not done'}")
        r = w.robot.get(C1, {})
        w.say(f"{C1}'s order {state} · held {held} · alarms on it {alarms_on(w, C1)} · "
              f"the fleet shows it {r.get('status')} on task {r.get('current_task')}")
        failed += judge_reboot(state, held, free, worked)
    finally:
        left = close(orders)
        if left:
            failed.append(f"its order still open a minute after the cancel: {left}")
        if robot.poll() is None:
            robot.kill()
            robot.wait()
    return failed


def fields_of(message: bytes) -> dict[int, object]:
    """A protobuf message's fields by number: varints as ints, the rest as bytes."""
    fields: dict[int, object] = {}
    i = 0

    def varint() -> int:
        nonlocal i
        value, shift = 0, 0
        while True:
            byte = message[i]
            i += 1
            value |= (byte & 0x7F) << shift
            if not byte & 0x80:
                return value
            shift += 7

    while i < len(message):
        key = varint()
        number, wire = key >> 3, key & 7
        if wire == 0:
            fields[number] = varint()
        elif wire == 2:
            size = varint()
            fields[number] = message[i:i + size]
            i += size
        elif wire in (1, 5):
            size = 8 if wire == 1 else 4
            fields[number] = message[i:i + size]
            i += size
        else:
            break
    return fields


def mqtt_str(text: bytes) -> bytes:
    return struct.pack(">H", len(text)) + text


def mqtt_packet(first: int, body: bytes) -> bytes:
    """An MQTT packet: its first byte, its remaining length and `body`."""
    size, left = bytearray(), len(body)
    while True:
        byte, left = left % 128, left // 128
        size.append(byte | (0x80 if left else 0))
        if not left:
            return bytes([first]) + bytes(size) + body


class Interrupts:
    """What the fleet sends one robot and what the robot answers, heard on the
    broker as a client of its own (MQTT 3.1.1, QoS 0), each when it was heard.

    The robot's relay may hold the fleet's bytes back from the robot; the broker
    still carries them here, so what the fleet sent is heard whatever the robot
    heard.
    """

    # The robot's topics listened to, by leaf, and what each one's messages are called.
    LEAVES = {"interrupt": "sent", "interrupt_ack": "ack"}

    def __init__(self, robot_id: str):
        tenant = robot_id.replace("-", "")
        self.topics = {f"/tenants/{tenant}/conduit/{leaf}": what for leaf, what in self.LEAVES.items()}
        self.heard: list[tuple[float, str, dict]] = []
        self.sock = socket.create_connection(BROKER, timeout=5)
        connect = mqtt_str(b"MQTT") + bytes([4, 0x02]) + struct.pack(">H", 60) + mqtt_str(b"handover-drill-listen")
        self.sock.sendall(mqtt_packet(0x10, connect))
        if self.read()[0] >> 4 != 2:
            raise ConnectionError("the broker did not take the listener's connect")
        subscribe = b"".join(mqtt_str(topic.encode()) + b"\x00" for topic in self.topics)
        self.sock.sendall(mqtt_packet(0x82, struct.pack(">H", 1) + subscribe))
        if self.read()[0] >> 4 != 9:
            raise ConnectionError("the broker did not take the listener's subscription")
        self.running = True
        self.thread = threading.Thread(target=self.listen, daemon=True)
        self.thread.start()

    def exact(self, size: int) -> bytes:
        data = b""
        while len(data) < size:
            chunk = self.sock.recv(size - len(data))
            if not chunk:
                raise ConnectionError("the broker closed the listener")
            data += chunk
        return data

    def read(self, first: int | None = None) -> tuple[int, bytes]:
        if first is None:
            first = self.exact(1)[0]
        size, shift = 0, 0
        while True:
            byte = self.exact(1)[0]
            size |= (byte & 0x7F) << shift
            if not byte & 0x80:
                return first, self.exact(size)
            shift += 7

    def listen(self) -> None:
        pinged = time.monotonic()
        while self.running:
            try:
                if time.monotonic() - pinged > 30:
                    self.sock.sendall(b"\xc0\x00")
                    pinged = time.monotonic()
                self.sock.settimeout(1)
                try:
                    first = self.exact(1)[0]
                except socket.timeout:
                    continue
                self.sock.settimeout(5)
                first, body = self.read(first)
            except OSError:
                return
            if first >> 4 != 3:
                continue
            (size,) = struct.unpack(">H", body[:2])
            topic = body[2:2 + size].decode("utf-8", "replace")
            start = 2 + size + (2 if (first >> 1) & 3 else 0)
            self.heard.append((time.monotonic(), self.topics.get(topic, topic), fields_of(body[start:])))

    def sent(self, kind: int, since: float, until: float) -> int:
        """How many interrupts of `kind` the fleet sent in [since, until], monotonic s."""
        return sum(1 for t, what, f in list(self.heard)
                   if what == "sent" and f.get(2, 0) == kind and since <= t <= until)

    def lost(self) -> list[str]:
        """What failed if the broker is heard no longer: a listener that left says
        nothing of what was sent after, so no count of its passes a scene."""
        if self.thread.is_alive():
            return []
        return ["the listener left the broker mid-scene: its counts of the interrupts say nothing"]

    def stop(self, path: Path) -> None:
        """Leaves the broker and writes what was heard to `path`."""
        self.running = False
        try:
            self.sock.sendall(b"\xe0\x00")
            self.sock.close()
        except OSError:
            pass
        with open(path, "w", encoding="utf-8") as out:
            for t, what, f in self.heard:
                request = f.get(1, b"")
                request = request.decode("utf-8", "replace") if isinstance(request, bytes) else request
                field = "kind" if what == "sent" else "accepted"
                out.write(f"{t:.3f} {what} {field}={f.get(2, 0)} request={request}\n")


def judge_lost_pause(dropped: bool, paused_deaf: bool, pauses_deaf: int, stood_after: float | None,
                     let_go: int, resumes: int, apart: float | None, *, resent: int, moved: int) -> list[str]:
    """What failed in scene (2), a pause lost on its way to the robot (ADR-103).

    The pause must have been lost: the fleet sent one while the robot heard
    nothing (`pauses_deaf`), the robot did not stand meanwhile (`paused_deaf`)
    and its link dropped (`dropped`), for bytes held across a link that stays up
    reach it late but whole. Then the fleet sends the pause again once the robot
    hears (`resent`, the pauses sent within PAUSED_WITHIN_S s of it), and the
    robot stands paused within that time (`stood_after`: paused and still, not
    paused alone, for a flag says nothing of the wheels). It stays so for
    HOLD_PAUSED_S s: it does not let the pause go (`let_go`; `resumes`, the
    Resumes the fleet sent meanwhile, say whose doing a pause let go is), does
    not move (`moved`, the frames it moved in), and stands no nearer the stopped
    robot than APART_M (`apart`).
    """
    failed = []
    if paused_deaf:
        failed.append(f"(2) {C2} stood while it heard nothing: no pause was lost")
    if not pauses_deaf:
        failed.append(f"(2) the fleet sent {C2} no pause while it heard nothing: its shadow never reached {C1}")
    if not dropped:
        failed.append(f"(2) {C2}'s link never dropped: a pause held for it came late, not lost")
    if not resent:
        failed.append(f"(2) the fleet sent {C2} no pause within {PAUSED_WITHIN_S} s of hearing again: "
                      f"the lost pause was not sent again")
    if stood_after is None:
        failed.append(f"(2) {C2} not standing paused within {PAUSED_WITHIN_S} s of hearing again")
        return failed
    if let_go:
        by = f"the fleet sending Resume {resumes} times" if resumes else "with no Resume from the fleet"
        failed.append(f"(2) {C2} let its pause go {let_go} times within {HOLD_PAUSED_S} s, {by}")
    if moved:
        failed.append(f"(2) {C2} moved in {moved} frames of the {HOLD_PAUSED_S} s it was to stand paused")
    if apart is not None and apart < APART_M:
        failed.append(f"(2) {C2} stood {apart:.2f} m from {C1}, nearer than {APART_M} m")
    return failed


def world_hash() -> str:
    return http("GET", f"{FLEET_HTTP}/world", token()).get("current_hash", "")


def draw(lanes: bool) -> str | None:
    """Draws the live solution again with the run 3 lanes or without; what failed."""
    name = "with" if lanes else "without"
    out_path = SCRATCH / f"seed-{name}-lanes.out"
    cmd = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(SEED), *SEED_ARGS]
    with open(out_path, "wb") as out:
        done = subprocess.run(cmd + (["-ShadowDrill"] if lanes else []),
                              stdout=out, stderr=subprocess.STDOUT, check=False)
    if done.returncode:
        return f"the seed drawing the layout {name} the lanes exited {done.returncode}: see {out_path}"
    return None


def at(w: World, serial: str) -> tuple[float, float]:
    r = w.robot.get(serial, {})
    return (r.get("x") or 0.0, r.get("y") or 0.0)


def distance(a: tuple[float, float], b: tuple[float, float]) -> float:
    return ((a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2) ** 0.5


def idle(w: World, serial: str) -> bool:
    r = w.robot.get(serial, {})
    return r.get("status") == "Ready" and not r.get("current_task")


def drive(w: World, serial: str, node: str, within: float) -> bool:
    """Sends `serial` to `node`; whether the order completed with the robot idle
    within `within` s. The order is closed either way.

    Read by the order, not by a task seen on the robot: the fleet may have moved
    an idle robot aside to that very node already, and an order to where a robot
    stands completes with no task ever shown.
    """
    order = move(w, serial, node)
    try:
        deadline = time.monotonic() + within
        while time.monotonic() < deadline:
            w.pump()
            state = grpc("GetOrderStatus", {"order_id": order}).get("state")
            if state == "ORDER_COMPLETED" and idle(w, serial):
                return True
            if state in ENDED and state != "ORDER_COMPLETED":
                return False
            time.sleep(0.5)
        return False
    finally:
        close([order])


def clear_lanes(w: World, sw_instance_id: str | None) -> list[str]:
    """Takes both robots off the run 3 lanes, for the layout to be drawn again
    without them; what failed.

    CONDUIT-02 backs off first, for sent past CONDUIT-01 at once the two stand
    in each other's shadows with nowhere to give way; then CONDUIT-01 leaves,
    then CONDUIT-02 drives past where it stood. Stood within about 2 m, neither
    can turn to leave, and the fleet cannot part them; then the stack starts
    afresh instead, which puts the robots back where the roster starts them.
    """
    if not drive(w, C2, "SDB1", BACK_OFF_S):
        w.say(f"{C2} cannot back off from {at(w, C2)}: the stack starts afresh")
        failure = restart_stack(w, sw_instance_id)
        return [failure] if failure else []
    failed = []
    for serial, node in ((C1, "W1"), (C2, "W2")):
        if not drive(w, serial, node, LANE_MOVE_S):
            failed.append(f"{serial} did not reach {node} on its way off the lanes: {at(w, serial)}")
    return failed


def restart_stack(w: World, sw_instance_id: str | None, robots: tuple[str, ...] = ("-RobotModels", RUN3_MODELS)) -> str | None:
    """Starts the stack afresh on an empty ledger with the robots `robots` asks
    the stack script for, run 3's by default, and waits out the window in which
    the fleet claims back its moves, for a layout drawn inside it is not stopped
    for in time; what failed."""
    script = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
              str(REPO / "deploy" / "run-local-stack.ps1")]
    start = ["-Conduit", "-Plaintext", "-NoPatrol", "-NoBuild", "-ResetLedger", *robots]
    if sw_instance_id:
        start += ["-SwInstanceId", sw_instance_id]
    # The started stack inherits the script's output handles: read through a
    # pipe, the output would not end until the stack does.
    with open(SCRATCH / "stack-restart.out", "wb") as out:
        subprocess.run(script + ["-Stop"], stdout=out, stderr=subprocess.STDOUT, check=False)
        done = subprocess.run(script + start, stdout=out, stderr=subprocess.STDOUT, check=False)
    if done.returncode:
        return f"the stack did not start again ({done.returncode}): see {SCRATCH / 'stack-restart.out'}"
    until(w, lambda: False, CLAIM_WINDOW_S)
    return None


def keep_logs(tag: str) -> None:
    """Copies the stack's fleet and robot-sim logs as they stand, for each run its own."""
    for name in ("fleet.log", "robot-sim.log"):
        if (STACK / name).exists():
            shutil.copyfile(STACK / name, SCRATCH / f"{tag}-{name}")


def run_lost_pause(w: World, sw_instance_id: str | None) -> list[str]:
    found = world_hash()
    failed: list[str] = []
    orders: list[str] = []
    pressed = deaf = drawn = False
    robots = f"{ROBOT_SIM}/robots"
    if not until(w, lambda: idle(w, C1) and idle(w, C2), 60):
        return [f"(2) the robots never stood idle: {sorted(w.robot)}"]
    c1, c2 = w.robot_id(C1), w.robot_id(C2)
    try:
        heard = Interrupts(c2)
    except OSError as e:
        return [f"(2) could not listen on the broker {BROKER}: {e}"]
    try:
        drawn = True
        failure = draw(True)
        if failure:
            return [failure]
        w.say(f"layout drawn with the lanes: world {world_hash()[:8]}, {found[:8]} before")
        if not drive(w, C2, "SDB1", LANE_MOVE_S):
            return [f"(2) {C2} never stood at SDB1: {at(w, C2)}"]
        orders.append(move(w, C1, "SDA1"))
        short = lambda: at(w, C1)[0] > CROSSING[0] and distance(at(w, C1), CROSSING) < PRESS_SHORT_M  # noqa: E731
        if not until(w, short, 150):
            return [f"(2) {C1} never came within {PRESS_SHORT_M} m of the crossing: {at(w, C1)}"]
        http("PUT", f"{robots}/{c1}/causes/estop_pressed", token(), {})
        pressed = True
        left = close(orders)
        orders.clear()
        if left:
            failed.append(f"{C1}'s order still open a minute after the cancel: {left}")
        until(w, lambda: False, 3)
        stopped_at = at(w, C1)
        w.say(f"{C1} stands in its emergency stop at ({stopped_at[0]:.2f}, {stopped_at[1]:.2f})")
        orders.append(move(w, C2, "SDB0"))
        under_way = lambda: w.robot[C2].get("current_task") and not stands(w, C2) \
            and distance(at(w, C2), CROSSING) < DEAF_WITHIN_M  # noqa: E731
        if not until(w, under_way, 120):
            return failed + [f"(2) {C2} never came under way within {DEAF_WITHIN_M} m of the crossing: {at(w, C2)}"]
        http("PUT", f"{robots}/{c2}/causes/fleet_link_lost", token(), {"mode": "deaf"})
        deaf = True
        deaf_from = time.monotonic()
        w.say(f"{C2} hears nothing from ({at(w, C2)[0]:.2f}, {at(w, C2)[1]:.2f})")
        paused_deaf = dropped = False
        while time.monotonic() - deaf_from < DEAF_S:
            w.pump()
            paused_deaf |= bool(w.robot[C2].get("paused"))
            dropped |= LINK_LOST in alarms_on(w, C2)
            time.sleep(0.05)
        http("DELETE", f"{robots}/{c2}/causes/fleet_link_lost", token())
        deaf = False
        again = time.monotonic()
        w.say(f"{C2} hears again at ({at(w, C2)[0]:.2f}, {at(w, C2)[1]:.2f})")
        first = stood_after = apart = None
        let_go, moved, was = 0, 0, False
        while True:
            now = time.monotonic()
            if first is None and now > again + PAUSED_WITHIN_S:
                break
            if first is not None and now > first + HOLD_PAUSED_S:
                break
            w.pump()
            dropped |= LINK_LOST in alarms_on(w, C2)
            paused = bool(w.robot[C2].get("paused"))
            if paused and first is None and stands(w, C2):
                first, stood_after = now, now - again
                w.say(f"{C2} paused {stood_after:.1f} s after hearing again at "
                      f"({at(w, C2)[0]:.2f}, {at(w, C2)[1]:.2f})")
            elif first is not None and was and not paused:
                let_go += 1
                w.say(f"{C2} let its pause go at ({at(w, C2)[0]:.2f}, {at(w, C2)[1]:.2f})")
            if first is not None and not stands(w, C2):
                moved += 1
            was = paused
            time.sleep(0.05)
        if first is not None:
            apart = distance(at(w, C2), stopped_at)
        pauses = heard.sent(PAUSE, deaf_from, again)
        resent = heard.sent(PAUSE, again, again + PAUSED_WITHIN_S)
        resumes = heard.sent(RESUME, first, first + HOLD_PAUSED_S) if first is not None else 0
        w.say(f"while deaf: {pauses} pauses sent, paused {paused_deaf}, link dropped {dropped}; "
              f"after: {resent} pauses sent, let go {let_go}, moved in {moved} frames, "
              f"{resumes} resumes sent, {apart} m apart")
        failed += heard.lost()
        failed += judge_lost_pause(dropped, paused_deaf, pauses, stood_after, let_go, resumes, apart,
                                   resent=resent, moved=moved)
    finally:
        # Each step is tried whatever the one before did, the layout drawn back last.
        try:
            if deaf:
                http("DELETE", f"{robots}/{c2}/causes/fleet_link_lost", token())
            left = close(orders)
            if left:
                failed.append(f"an order still open a minute after the cancel: {left}")
        except Exception as e:  # noqa: BLE001
            failed.append(f"{C2} heard again or its order closed: {e}")
        try:
            if pressed:
                http("DELETE", f"{robots}/{c1}/causes/estop_pressed", token())
                http("POST", f"{robots}/{c1}/reset", token())
                if not until(w, lambda: not emergency_on(w, C1), 30):
                    failed.append(f"{C1} still in emergency stop after the reset: {emergency_on(w, C1)}")
        except Exception as e:  # noqa: BLE001
            failed.append(f"{C1}'s button let go and reset: {e}")
        # The scene's logs are kept before the stack may start afresh over them.
        heard.stop(SCRATCH / "run3-interrupts.txt")
        keep_logs("run3")
        if drawn:
            failed += clear_lanes(w, sw_instance_id)
            failure = draw(False)
            drawn_back = world_hash()
            if failure:
                failed.append(failure)
            elif drawn_back != found:
                failed.append(f"the layout drawn without the lanes reads world {drawn_back[:8]}, not {found[:8]} as found")
            else:
                w.say(f"layout drawn back without the lanes: world {drawn_back[:8]} as found")
    return failed


def judge_put_at_node(paused_before: bool, stood_after: float | None, *, let_go: int, moved: int,
                      pauses_held: int, resumes_held: int, apart: float | None, alarmed: list[str],
                      resumes_clear: int, resumed_after: float | None, pauses_after: int,
                      reached: bool) -> list[str]:
    """What failed in scene (4), a robot put at a node on a way already let on (ADR-103).

    CONDUIT-02 must not stand paused before CONDUIT-01 is heard at SDB1
    (`paused_before`), or the pause is not the node's doing. Then it stands
    paused within PAUSED_WITHIN_S s (`stood_after`), and through the hold, while
    CONDUIT-01 stands there heard and then unheard, it does not let the pause go
    (`let_go`), does not move (`moved`), is sent no Resume (`resumes_held`) and
    no more than PAUSES_HELD_MAX pauses (`pauses_held`), stands no nearer
    CONDUIT-01 than APART_M (`apart`) and has an alarm standing on it once held
    past the drive stall timeout (`alarmed`, the alarms on it then). Once
    CONDUIT-01 is heard elsewhere, CONDUIT-02 is under way within
    RESUMED_WITHIN_S s (`resumed_after`) and reaches SDB1 (`reached`), and from
    then to the end of its order, RESUMED_WITHIN_S s at the least, the fleet
    sends one Resume (`resumes_clear`) and no pause (`pauses_after`).
    """
    failed = []
    if paused_before:
        failed.append(f"(4) {C2} stood paused before {C1} was put at {PUT_AT[0]}: the scene shows nothing")
        return failed
    if stood_after is None:
        failed.append(f"(4) {C2} not standing paused within {PAUSED_WITHIN_S} s of {C1} heard at "
                      f"{PUT_AT[0]}: the shadow did not read the robot at the node on the way let on")
        return failed
    if let_go:
        by = f"the fleet sending Resume {resumes_held} times" if resumes_held else "with no Resume from the fleet"
        failed.append(f"(4) {C2} let its pause go {let_go} times while {C1} stood at {PUT_AT[0]}, {by}")
    elif resumes_held:
        failed.append(f"(4) the fleet sent {C2} {resumes_held} Resumes while {C1} stood at {PUT_AT[0]}")
    if moved:
        failed.append(f"(4) {C2} moved in {moved} frames while {C1} stood at {PUT_AT[0]}")
    if pauses_held > PAUSES_HELD_MAX:
        failed.append(f"(4) the fleet sent {C2} {pauses_held} pauses through the hold, more than "
                      f"{PAUSES_HELD_MAX}, holding still as it was")
    if apart is not None and apart < APART_M:
        failed.append(f"(4) {C2} stood {apart:.2f} m from {C1}, nearer than {APART_M} m")
    if not alarmed:
        failed.append(f"(4) {C2} held past the drive stall timeout with no alarm standing on it")
    if resumes_clear != 1:
        failed.append(f"(4) the fleet sent {C2} {resumes_clear} Resumes once the way was clear, not one")
    if resumed_after is None:
        failed.append(f"(4) {C2} not under way again within {RESUMED_WITHIN_S} s of the way clear")
    if pauses_after:
        failed.append(f"(4) the fleet paused {C2} {pauses_after} times again after it let it go")
    if not reached:
        failed.append(f"(4) {C2} did not reach {PUT_AT[0]} once let go")
    return failed


def heard_at(w: World, serial: str, where: tuple[float, float]) -> bool:
    return serial in w.robot and distance(at(w, serial), where) < HEARD_AT_M


def run_put_at_node(w: World, sw_instance_id: str | None) -> list[str]:
    found = world_hash()
    failed: list[str] = []
    orders: list[str] = []
    drawn = False
    heard = None
    stall_s = float(http("GET", f"{FLEET_HTTP}/config/drive-stall", token())["timeout_s"])
    robot = run_robot_of_its_own(fresh=True, boot=1, start=CARRIED_TO[1])
    w.say(f"{C1} started as a robot server of its own at {CARRIED_TO[0]} (pid {robot.pid})")
    try:
        if not until(w, lambda: C1 in w.robot and idle(w, C1) and C2 in w.robot and idle(w, C2), BOOT_S):
            return [f"(4) the robots never stood idle: {w.robot.get(C1)} {w.robot.get(C2)}"]
        try:
            heard = Interrupts(w.robot_id(C2))
        except OSError as e:
            return [f"(4) could not listen on the broker {BROKER}: {e}"]
        drawn = True
        failure = draw(True)
        if failure:
            return [failure]
        w.say(f"layout drawn with the lanes: world {world_hash()[:8]}, {found[:8]} before")
        robot.kill()
        robot.wait()
        if not until(w, lambda: COMMS_LOST in alarms_on(w, C1), 60):
            return [f"(4) {C1} killed raised no {COMMS_LOST}: {alarms_on(w, C1)}"]
        w.say(f"{C1} off the network at {CARRIED_TO[0]}")
        orders.append(move(w, C2, PUT_AT[0]))
        on_lane = lambda: at(w, C2)[0] < 9.9 and not stands(w, C2) \
            and distance(at(w, C2), PUT_AT[1]) < PUT_WITHIN_M  # noqa: E731
        if not until(w, on_lane, LANE_MOVE_S):
            return [f"(4) {C2} never came under way within {PUT_WITHIN_M} m of {PUT_AT[0]}: {at(w, C2)}"]
        put_from = time.monotonic()
        robot = run_robot_of_its_own(fresh=True, boot=2, start=PUT_AT[1])
        w.say(f"{C2} at ({at(w, C2)[0]:.2f}, {at(w, C2)[1]:.2f}): {C1} started again at {PUT_AT[0]} "
              f"(pid {robot.pid})")
        # The fleet pauses CONDUIT-02 in the very tick it first hears CONDUIT-01
        # at SDB1, so the frame that shows the one shows the other: whether
        # CONDUIT-02 stood paused before is read off the frames before it.
        before = {"paused": False}

        def put_heard() -> bool:
            if heard_at(w, C1, PUT_AT[1]):
                return True
            before["paused"] = bool(w.robot[C2].get("paused")) and stands(w, C2)
            return False

        if not until(w, put_heard, BOOT_S):
            return [f"(4) {C1} never heard at {PUT_AT[0]}: {at(w, C1)}"]
        put = time.monotonic()
        paused_before = before["paused"]
        w.say(f"{C1} heard at {PUT_AT[0]}, {C2} at ({at(w, C2)[0]:.2f}, {at(w, C2)[1]:.2f})")
        first = stood_after = apart = None
        let_go = moved = 0
        was = False
        alarmed: list[str] = []
        unheard_at = None

        def watch() -> None:
            nonlocal first, stood_after, apart, let_go, moved, was
            w.pump()
            now = time.monotonic()
            paused = bool(w.robot[C2].get("paused"))
            if paused and first is None and stands(w, C2):
                first, stood_after = now, now - put
                w.say(f"{C2} paused {stood_after:.1f} s after {C1} was heard at {PUT_AT[0]}, "
                      f"at ({at(w, C2)[0]:.2f}, {at(w, C2)[1]:.2f})")
            elif first is not None and was and not paused:
                let_go += 1
                w.say(f"{C2} let its pause go at ({at(w, C2)[0]:.2f}, {at(w, C2)[1]:.2f})")
            if first is not None and not stands(w, C2):
                moved += 1
            if first is not None:
                gap = distance(at(w, C2), PUT_AT[1])
                apart = gap if apart is None else min(apart, gap)
            was = paused

        while first is None and time.monotonic() < put + PAUSED_WITHIN_S:
            watch()
            time.sleep(0.05)
        if not paused_before and first is not None:
            while time.monotonic() < first + stall_s + PAST_STALL_S:
                watch()
                time.sleep(0.05)
            alarmed = alarms_on(w, C2)
            w.say(f"{C2} held {time.monotonic() - first:.0f} s, alarms on it {alarmed}")
            robot.kill()
            robot.wait()
            w.say(f"{C1} killed standing at {PUT_AT[0]}")
            deadline = time.monotonic() + 60
            while time.monotonic() < deadline and COMMS_LOST not in alarms_on(w, C1):
                watch()
                time.sleep(0.05)
            unheard_at = time.monotonic()
            while time.monotonic() < unheard_at + UNHEARD_S:
                watch()
                time.sleep(0.05)
            w.say(f"{C1} unheard at {PUT_AT[0]}: {alarms_on(w, C1)}")
        held_until = time.monotonic()
        # Counted from CONDUIT-01's start: the pause goes out before the frame
        # that shows it heard is read.
        pauses_held = heard.sent(PAUSE, put_from, held_until)
        resumes_held = heard.sent(RESUME, put_from, held_until)
        resumes_clear = pauses_after = 0
        resumed_after = None
        reached = False
        if first is not None and not paused_before:
            clear_from = time.monotonic()
            robot = run_robot_of_its_own(fresh=True, boot=3, start=CARRIED_TO[1])
            w.say(f"{C1} started again at {CARRIED_TO[0]} (pid {robot.pid})")
            if until(w, lambda: heard_at(w, C1, CARRIED_TO[1]), BOOT_S):
                clear = time.monotonic()
                w.say(f"{C1} heard at {CARRIED_TO[0]}: the way to {PUT_AT[0]} is clear")
                if until(w, lambda: not stands(w, C2), RESUMED_WITHIN_S):
                    resumed_after = time.monotonic() - clear
                    w.say(f"{C2} under way {resumed_after:.1f} s after the way cleared")
                deadline = time.monotonic() + LANE_MOVE_S
                while time.monotonic() < deadline:
                    w.pump()
                    state = grpc("GetOrderStatus", {"order_id": orders[0]}).get("state")
                    if state in ENDED:
                        reached = state == "ORDER_COMPLETED"
                        break
                    time.sleep(0.5)
                # The order may end before the time given to be resumed is out.
                until(w, lambda: False, clear + RESUMED_WITHIN_S - time.monotonic())
                # Counted once the watch is over, for a Resume sent again follows
                # the one that set the robot moving. As the pause, the first goes
                # out before the frame showing CONDUIT-01 elsewhere is read.
                watched = time.monotonic()
                resumes_clear = heard.sent(RESUME, clear_from, watched)
                pauses_after = heard.sent(PAUSE, clear_from, watched)
            else:
                failed.append(f"(4) {C1} never heard at {CARRIED_TO[0]}: {at(w, C1)}")
        w.say(f"held: {pauses_held} pauses and {resumes_held} resumes sent, let go {let_go}, "
              f"moved in {moved} frames, {apart} m apart at the nearest; clear: {resumes_clear} resumes, "
              f"{pauses_after} pauses after, reached {reached}")
        failed += heard.lost()
        failed += judge_put_at_node(paused_before, stood_after, let_go=let_go, moved=moved,
                                    pauses_held=pauses_held, resumes_held=resumes_held, apart=apart,
                                    alarmed=alarmed, resumes_clear=resumes_clear,
                                    resumed_after=resumed_after, pauses_after=pauses_after, reached=reached)
    finally:
        # Each step is tried whatever the one before did, the layout drawn back last.
        try:
            left = close(orders)
            if left:
                failed.append(f"an order still open a minute after the cancel: {left}")
        except Exception as e:  # noqa: BLE001
            failed.append(f"{C2}'s order closed: {e}")
        if robot.poll() is None:
            robot.kill()
            robot.wait()
        # Left off the network at SDB1, CONDUIT-01 holds the dead end for good
        # and CONDUIT-02, stood on the lane to it, cannot leave: it is carried
        # off to W2 first.
        if C1 in w.robot and not heard_at(w, C1, CARRIED_TO[1]):
            robot = run_robot_of_its_own(fresh=True, boot=4, start=CARRIED_TO[1])
            if not until(w, lambda: heard_at(w, C1, CARRIED_TO[1]), BOOT_S):
                failed.append(f"{C1} never heard at {CARRIED_TO[0]} on the way out: {at(w, C1)}")
            robot.kill()
            robot.wait()
        if heard is not None:
            heard.stop(SCRATCH / "run4-interrupts.txt")
        keep_logs("run4")
        if drawn:
            if not drive(w, C2, "W1", LANE_MOVE_S):
                w.say(f"{C2} cannot leave the lanes from {at(w, C2)}: the stack starts afresh")
                failure = restart_stack(w, sw_instance_id, ("-FirstRobotOutside",))
                if failure:
                    failed.append(failure)
            failure = draw(False)
            drawn_back = world_hash()
            if failure:
                failed.append(failure)
            elif drawn_back != found:
                failed.append(f"the layout drawn without the lanes reads world {drawn_back[:8]}, not {found[:8]} as found")
            else:
                w.say(f"layout drawn back without the lanes: world {drawn_back[:8]} as found")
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
    parser.add_argument("--run", type=int, choices=(1, 2, 3, 4), required=True)
    parser.add_argument("--sw-instance-id", help="the fleet install the stack names, for its restart")
    args = parser.parse_args()
    SCRATCH.mkdir(parents=True, exist_ok=True)
    if held_missions():
        sys.exit("FAIL: a mission held from before: settle it, then run again")
    w = World(still_s=3600)
    runs = {1: lambda: run_latched(w, args.sw_instance_id), 2: lambda: run_rebooted(w), 3: lambda: run_lost_pause(w, args.sw_instance_id),
            4: lambda: run_put_at_node(w, args.sw_instance_id)}
    failed = runs[args.run]()
    for what in failed:
        print(f"FAIL {what}")
    print("PASS" if not failed else f"{len(failed)} failed")
    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
