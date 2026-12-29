"""What a robot looks at before it leaves a dock, after people had it there, through the real
Solution, fleet and robot-sim (ADR-085, ADR-094).

Seed and start the stack as payload_identity_drill.py says, its robots with the operating switch
and the emergency stop button of `scan-fork.toml` and `scan-conveyor.toml`, then:

  python deploy/drills/leave_dock_drill.py taken-over taken-over-moved out-stopped lift-moved
      [--robot CONDUIT-02]

  taken-over        the key is turned to manual with the payload just aboard and the robot docked,
                    and back with nothing touched: it leaves by itself and the order completes
  taken-over-moved  the same, and people put the payload back on the port: the robot stays in the
                    dock under TRANSFER_LOAD_MISMATCH and the mission is held. Told where the
                    payload is, it picks it up again and the order completes
  out-stopped       its emergency stop is pressed on the way out, with the payload: held. Reset and
                    told that the payload is aboard, it goes on from there, refuses nothing, and
                    puts the payload down once
  lift-moved        (the fork) its key is turned to manual on the way out and people lower the lift:
                    back on automatic it does not move, under LIFT_HEIGHT_NOT_REACHED. With the lift
                    put back where it was and the mission resumed, the order completes

The key is turned by hand between two frames, so a robot may be out before it is: such a try shows
nothing and is made again, at most three times, and then reads NOT REACHED, never PASS. Exit 0 =
every expectation held.
"""

import argparse
import math
import subprocess
import sys
import time

import payload_identity_drill as base
from payload_identity_drill import CONVEYOR, FORK, Stopped, World, http, label, reads, token

TRIES = 3
# How far from where it docked a robot still stands docked, m, and how far off it is out.
DOCKED_M = 0.05
STOOD_M = 0.05
# How long a robot given back is watched for a move it may not make, s: past its start warning.
WATCH_S = 10
# Where a pick at the conveyor leaves the lift, mm, and how far people lower it: well past the 4 mm
# it may stand off, and short of the port's surface, 50 mm below, where the simulated lift would give
# the payload back to the port.
LIFT_WORK_MM, LOWERED_MM = 670, 25
LIFT = "LIFT_HEIGHT_NOT_REACHED"
MISMATCH = "TRANSFER_LOAD_MISMATCH"


def off(w: World) -> float:
    robot = w.robots[base.TRANSFERS]
    return math.dist(base.DOCKS[base.TRANSFERS], (robot["x"], robot["y"]))


def on_robot(w: World, act: str, body: dict, bearer: str | None = None) -> dict:
    method = "PUT" if act.startswith("causes/") else "POST"
    return http(method, f"{base.ROBOT_SIM}/robots/{w.robots[base.TRANSFERS]['robot_id']}/{act}", bearer or token(), body)


def key(w: World, manual: bool, bearer: str | None = None) -> None:
    on_robot(w, "causes/switch_position", {"position": "manual" if manual else "auto"}, bearer)
    w.say(f"{base.TRANSFERS}: key on {'manual' if manual else 'automatic'}")


def ready(w: World) -> None:
    serial = base.TRANSFERS
    if w.robots[serial]["fault"] != "None":
        w.reset(serial)
        w.wait("the robot is ready again", lambda: w.robots[serial]["fault"] == "None", 20)


def carry(w: World) -> str:
    pick, drop = base.WORKS[base.TRANSFERS]
    robot = w.robots[base.TRANSFERS]
    w.need("it stands idle, with nothing aboard and no fault",
           robot["run_state"] == "Idle" and not robot["load"] and robot["fault"] == "None",
           (robot["run_state"], robot["load"], robot["fault"]))
    return w.order(base.TRANSFERS, pick, drop, label(pick) if reads(w, base.TRANSFERS) else None)


def loaded(w: World, when) -> bool:
    """Waits, looking as often as it can, for the payload aboard and `when` of how far off the
    dock the robot is."""
    until = time.monotonic() + 150
    while time.monotonic() < until:
        w.pump()
        if w.robots[base.TRANSFERS]["load"] and when(off(w)):
            return True
        time.sleep(0.05)
    return False


def let_go(w: World, log) -> bool:
    """Waits until the robot's own log says that it is to drive out. Its load sensor reads a payload
    that is still changing hands, and one taken over then stops the transfer: another scene."""
    ours, until = w.robots[base.TRANSFERS]["robot_id"], time.monotonic() + 150
    while time.monotonic() < until:
        if any(ours in line and "(Undock)" in line for line in log.read().splitlines()):
            w.pump()
            return True
        time.sleep(0.03)
    return False


def taken_over_docked(w: World) -> str:
    """An order whose robot is taken over in the dock, its payload just aboard."""
    for _ in range(TRIES):
        log = base.ROBOT_LOG.open(encoding="utf-8", errors="replace")
        log.seek(0, 2)
        order, bearer = carry(w), token()
        w.need("the payload is aboard and the robot let go, docked", let_go(w, log) and off(w) < DOCKED_M)
        key(w, True, bearer)
        time.sleep(1.5)
        w.pump()
        if off(w) < DOCKED_M:
            return order
        w.say(f"it was {off(w):.2f} m out already: this shows nothing")
        key(w, False)
        base.completes(w, order)
    w.missed.append("the robot was out of the dock before its key was turned")
    raise Stopped(w.missed[-1])


def judge_stays(moved_m: float, codes: set[str], says: str, held: bool) -> list[str]:
    """What failed of a robot that may not leave the dock: it stands, says why, and its mission is
    held for a person."""
    failed = [f"it moved {moved_m:.2f} m"] if moved_m > STOOD_M else []
    if says not in codes:
        failed.append(f"no {says} stands on it, but {sorted(codes)}")
    if not held:
        failed.append("its mission is not held")
    return failed


def stays(w: World, order: str, says: str) -> dict:
    """The robot, given back, does not drive off, and says why; the held row."""
    serial = base.TRANSFERS
    since, far, seen = (w.robots[serial]["x"], w.robots[serial]["y"]), 0.0, set()
    until = time.monotonic() + WATCH_S
    while time.monotonic() < until:
        w.pump()
        seen |= w.codes(serial)
        far = max(far, math.dist(since, (w.robots[serial]["x"], w.robots[serial]["y"])))
        time.sleep(0.2)
    row = w.is_held(order, 30)
    for failed in judge_stays(far, seen, says, bool(row)) or [None]:
        w.check(failed or "it stays, says why and waits for a person", not failed, sorted(seen))
    return row


def goes_on(w: World, order: str, row: dict, found: str) -> None:
    if again := base.again(w, order, row, found):
        w.check("the mission goes on", False, (again.get("cause"), again.get("refused_reason")))
        raise Stopped("it is held once more")
    base.completes(w, order)
    base.told_place(w, order, "PAYLOAD_PLACE_DESTINATION", base.WORKS[base.TRANSFERS][1])
    count = base.put_down(w, order) if reads(w, base.TRANSFERS) else base.drops_done(w, order)
    w.check("the payload is put down once", count == 1, count)


def taken_over(w: World) -> None:
    order = taken_over_docked(w)
    key(w, False)
    base.completes(w, order)
    w.check("nobody had to be called", MISMATCH not in {k.split()[-1] for k in w.raised})


def taken_over_moved(w: World) -> None:
    order = taken_over_docked(w)
    w.moves_payload("port")
    time.sleep(1)
    key(w, False)
    goes_on(w, order, stays(w, order, MISMATCH), "at_equipment")


def out_stopped(w: World) -> None:
    order, bearer = carry(w), token()
    w.need("it is on its way out with the payload", loaded(w, lambda m: 0.5 < m < base.ENTRY_M - 1))
    on_robot(w, "causes/estop_pressed", {}, bearer)
    row = w.is_held(order, 30)
    w.pump()
    w.need("it stands on the link out of the dock", 0.2 < off(w) < base.ENTRY_M - 0.2, f"{off(w):.2f} m off the dock")
    w.cause(base.TRANSFERS, "estop_pressed", None)
    time.sleep(1)
    ready(w)
    goes_on(w, order, w.held(order) or row, "on_robot")
    refused = {k for k in w.raised if k.endswith("fleet_dispatch_refused")}
    w.check("it refused no work", not refused, refused)


def lift_moved(w: World) -> None:
    w.need("the robot is a fork", base.TRANSFERS == FORK)
    order, bearer = carry(w), token()
    w.need("it is on its way out with the payload", loaded(w, lambda m: 0.3 < m < base.ENTRY_M - 1.5))
    key(w, True, bearer)
    w.wait("it is on manual and stands", lambda: w.robots[FORK]["mode"] == "Manual" and not w.robots[FORK]["velocity"], 10)
    w.need("it stands on the link out of the dock", 0.2 < off(w) < base.ENTRY_M - 0.2, f"{off(w):.2f} m off the dock")
    low = LIFT_WORK_MM - LOWERED_MM
    stood = on_robot(w, "move_lift", {"height_mm": low})["stood_mm"]
    w.say(f"people lower the lift from {stood} mm to {low} mm")
    w.need("it stood where the transfer left it", stood == LIFT_WORK_MM, stood)
    key(w, False)
    row = stays(w, order, LIFT)
    key(w, True)
    time.sleep(1)
    # Its stop latched, the robot moves nothing, for people either.
    ready(w)
    on_robot(w, "move_lift", {"height_mm": stood})
    w.say(f"people put the lift back at {stood} mm")
    key(w, False)
    ready(w)
    goes_on(w, order, w.held(order) or row, "on_robot")


SCENES = {"taken-over": taken_over, "taken-over-moved": taken_over_moved, "out-stopped": out_stopped,
          "lift-moved": lift_moved}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scenes", nargs="+", choices=list(SCENES))
    parser.add_argument("--robot", default=FORK, choices=[FORK, CONVEYOR])
    args = parser.parse_args()
    base.TRANSFERS = args.robot
    w = World()
    w.missed = []
    if not w.wait("the robot is there", lambda: args.robot in w.robots, 30):
        return 1
    try:
        for name in args.scenes:
            print(f"== {name}", flush=True)
            w.raised.clear()
            SCENES[name](w)
    except Stopped as e:
        w.say(f"the run stops here: {e}")
    finally:
        w.cause(args.robot, "estop_pressed", None)
        key(w, False)
        w.upstream.stop()
    if w.missed:
        print("NOT REACHED: " + "; ".join(w.missed))
        return 1
    print("PASS" if not w.failed else f"FAILED {len(w.failed)}: " + "; ".join(w.failed))
    return 1 if w.failed else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as e:
        sys.exit(f"FAIL: {e} {e.stderr}")
