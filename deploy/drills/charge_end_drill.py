"""The end of a charge on the dev stack: the checks after it and where the robot goes.

A robot that checks itself after each charge (ADR-090 D9) asks its charge
contactor open against the contactor's auxiliary contact, then turns each
steering wheel either way and back standing on the charger. Passed, it goes
where the site says (ADR-095): to the nearest free wait node, or it stays on
the charger and, run down again, charges there without docking again. Failed,
it raises the check's alarm and stays on the charger.

The stack's two robots (`deploy/robot-sim/dev-amr-charge*.toml`) charge from a
battery started low and running down fast while standing. Two runs, each with
the stack and the seed set up for it beforehand:

  --run 1  the site sends a charged robot to a wait node
           CONDUIT-01 dev-amr-charge.toml           scene A: charge, both checks
                                                    pass, it drives to the wait node
           CONDUIT-02 dev-amr-charge-hang.toml      scene C: the contactor check
                                                    fails, the steering one is not
                                                    run, it stays on the charger
  --run 2  the site keeps a charged robot on the charger
           CONDUIT-01 dev-amr-charge.toml           scene B: charge, checks pass,
                                                    it stays; run down, it charges
                                                    again where it stands and the
                                                    checks pass again
           CONDUIT-02 dev-amr-charge-reversed.toml  scene D: starting on its
                                                    charger, it charges there; the
                                                    contactor check passes, the
                                                    steering one fails, it stays
                                                    on the charger

The drill neither starts nor stops the stack, nor seeds it: it watches the
fleet's frames (the Redis event stream) from the stack's start, so start it
as soon as the stack is up. Exit 0 = every expectation held.

  python deploy/drills/charge_end_drill.py --run 1
  python deploy/drills/charge_end_drill.py --run 2 --wait-node 3,20
"""

import argparse
import math
import sys
import time

from robot_sim_orders import last_frame_robots

# Steps of the check after a charge, as the frame names them.
CONTACTOR = "ChargeContactorOpen"
STEER = "SteerDirection"
# How far a robot standing still may seem to move, m: the simulated pose is exact.
STILL_M = 0.01


class Failed(Exception):
    pass


def until(what: str, done, timeout_s: float, hold=None, held: str = ""):
    """Frames until `done(frame)` holds, failing past `timeout_s` or once `hold`
    no longer does; the frame it held on."""
    deadline = time.monotonic() + timeout_s
    while True:
        frame = yield
        if hold is not None and not hold(frame):
            raise Failed(f"{held} while waiting for {what}")
        if done(frame):
            return frame
        if time.monotonic() > deadline:
            raise Failed(f"no {what} within {timeout_s:.0f} s")


def at(frame: dict) -> tuple[float, float]:
    return frame["x"], frame["y"]


def distance(frame: dict, point: tuple[float, float]) -> float:
    return math.dist(at(frame), point)


def steps(frame: dict) -> dict:
    """The check after a charge the frame carries, by step: (state, code)."""
    check = frame.get("self_check") or {}
    if check.get("occasion") != "AfterCharge":
        return {}
    return {s["item"]: (s["state"], s.get("code")) for s in check.get("steps", [])}


def passed(frame: dict) -> bool:
    check = frame.get("self_check") or {}
    found = steps(frame)
    return (check.get("finished") is True
            and found.get(CONTACTOR) == ("Passed", None)
            and found.get(STEER) == ("Passed", None))


def charging(frame: dict) -> bool:
    return frame.get("status") == "Charging"


def scene_a(log, wait_node):
    """Charge, both checks pass, then the nearest free wait node."""
    frame = yield from until("charge", charging, 180)
    log(frame, "charging")
    frame = yield from until("check passed", passed, 240)
    charger = at(frame)
    log(frame, "both checks passed")
    frame = yield from until("way off the charger", lambda f: distance(f, charger) > 0.5, 120)
    log(frame, "left the charger")
    frame = yield from until(
        f"stop at the wait node {wait_node}",
        lambda f: f["velocity"] < 1e-3 and distance(f, wait_node) < 0.3, 180)
    log(frame, "at the wait node")


def scene_b(log, _wait_node):
    """Charge, checks pass, stay; run down, charge in place, checks pass again."""
    frame = yield from until("charge", charging, 180)
    log(frame, "charging")
    frame = yield from until("check passed", passed, 240)
    charger = at(frame)
    log(frame, "both checks passed")
    still = lambda f: distance(f, charger) <= STILL_M  # noqa: E731
    moved = "moved off the charger"
    frame = yield from until("charge over", lambda f: not charging(f), 60, still, moved)
    log(frame, "charge over, staying")
    frame = yield from until("second charge", charging, 420, still, moved)
    log(frame, "charging again in place")
    # The second charge's own round replaces the first one's pass: waiting for the
    # run to leave and turning the wheels take seconds, so the frames show it.
    frame = yield from until(
        "the second check under way", lambda f: not passed(f), 240, still, moved)
    frame = yield from until("second check passed", passed, 240, still, moved)
    log(frame, "both checks passed again")
    frame = yield from until("10 s on the charger", lambda f, t=time.monotonic() + 10:
                             time.monotonic() > t, 20, still, moved)
    log(frame, "still on the charger")


def failing(item: str, code: str, other: str, other_state: str | None):
    """Charge, `item` fails with `code`, `other` ends `other_state` (`None` = not
    run), and the robot stays on the charger."""

    def scene(log, _wait_node):
        frame = yield from until("charge", charging, 180)
        log(frame, "charging")
        frame = yield from until(
            f"{item} failed", lambda f: steps(f).get(item, (None,))[0] == "Failed", 240)
        charger = at(frame)
        state, raised = steps(frame)[item]
        if raised != code:
            raise Failed(f"{item} failed with {raised}, not {code}")
        log(frame, f"{item} failed: {raised}")
        got = steps(frame).get(other, (None, None))[0]
        if other_state is None and got in ("Running", "Passed", "Failed"):
            raise Failed(f"{other} ran after {item} failed: {got}")
        if other_state is not None and got != other_state:
            raise Failed(f"{other} {got}, not {other_state}")
        frame = yield from until(
            "30 s on the charger", lambda f, t=time.monotonic() + 30: time.monotonic() > t, 40,
            lambda f: distance(f, charger) <= 0.05, "left the charger")
        if not frame.get("alarm_grade"):
            raise Failed("no alarm standing after the failed check")
        log(frame, f"still on the charger, alarm {frame['alarm_grade']}")

    return scene


RUNS = {
    1: {"CONDUIT-01": ("A", scene_a),
        "CONDUIT-02": ("C", failing(CONTACTOR, "CONTACTOR_AUX_FEEDBACK_MISMATCH", STEER, None))},
    2: {"CONDUIT-01": ("B", scene_b),
        "CONDUIT-02": ("D", failing(STEER, "STEER_CHECK_FAILED", CONTACTOR, "Passed"))},
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--run", type=int, choices=sorted(RUNS), required=True)
    parser.add_argument("--wait-node", default="3,20",
                        help="x,y of the wait node a charged robot goes to (default 3,20: W1)")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    wait_node = tuple(float(v) for v in args.wait_node.split(","))
    started = time.monotonic()

    scenes = {}
    for serial, (name, scene) in RUNS[args.run].items():
        def log(frame, what, serial=serial, name=name):
            print(f"{time.monotonic() - started:6.1f} s  {name} {serial}  {what}  "
                  f"battery {frame['battery']:.2f}  at ({frame['x']:.3f}, {frame['y']:.3f})")
        running = scene(log, wait_node)
        next(running)
        scenes[serial] = (name, running)

    results = {}
    while len(results) < len(scenes):
        robots = last_frame_robots()
        for serial, (name, running) in scenes.items():
            if serial in results or serial not in robots:
                continue
            try:
                running.send(robots[serial])
            except StopIteration:
                results[serial] = (name, None)
            except Failed as failure:
                results[serial] = (name, str(failure))
                print(f"{time.monotonic() - started:6.1f} s  {name} {serial}  FAIL: {failure}")
        time.sleep(0.5)

    print()
    print("| scene | robot | result |")
    print("|---|---|---|")
    for serial, (name, failure) in sorted(results.items(), key=lambda r: r[1][0]):
        print(f"| {name} | {serial} | {'PASS' if failure is None else 'FAIL: ' + failure} |")
    failures = [f for _, f in results.values() if f is not None]
    print("PASS" if not failures else f"{len(failures)} scene(s) failed")
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main())
