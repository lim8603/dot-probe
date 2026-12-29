"""Work that breaks off before its payload is aboard goes to another robot, and the upstream hears
nothing of it, through the real Solution, fleet and robot-sim (ADR-116).

Seed and start the stack as payload_identity_drill.py says, both robots idle, then:

  python deploy/drills/given_again_drill.py stopped end-taken in-the-way

  stopped     CONDUIT-01 takes an order that names no robot, and its emergency stop is pressed on
              the way to the pick, clear of everybody's way: CONDUIT-02 picks the payload up and
              puts it down, the order says that it was given again once, and why, and the upstream
              is told of no failure
  end-taken   the same, and CONDUIT-02, done with it, stands at the node at the end of the link
              CONDUIT-01 was stopped on: let go and given work past that node, it stays where it is
              until the other has left the node, then sets off and does the work
  in-the-way  the same, stopped where the only way to the pick leads through it: no other robot can
              come by, so the order waits, open, with an alarm on the robot that stands. Let go, the
              order goes to its end

Whichever robot does the work, one alone picks the payload up. Exit 0 = every expectation held; a
scene whose robot could not be stopped where it asks for reads NOT REACHED, never PASS.
"""

import argparse
import math
import subprocess
import sys
import time
import uuid

import payload_identity_drill as base
from payload_identity_drill import CONVEYOR, FORK, Stopped, World, http, token
from robot_sim_orders import ENDED, grpc, move

PICK, DROP = base.WORKS[FORK]
# The start node of the cell the order is in, which every way to its ports leads through.
GATE = (14.0, 30.0)
W2 = base.WAIT_NODES["W2"]
# How far from W2 the robot is stopped clear of the others' way, m, and how near the gate it is
# stopped to stand in it: short of the node, where its drive to the pick would have ended.
CLEAR_M = (2.0, 5.0)
IN_THE_WAY_M = (0.8, 3.0)
# How long nobody else may set out for a pick that a stopped robot bars, s.
BARRED_S = 45
# What a robot stopped by its button says, whatever else stands on it.
STOPPED = {"EMERGENCY_STOP_INPUT", "INTERLOCK_ESTOP_INPUT", "STOP_LATCHED"}
# How near the gate another robot may come while one stands in it, m.
KEPT_OFF_M = 1.5
# How far a robot has gone once it has set off, m.
SET_OFF_M = 0.2


class Orders(World):
    """The frames, with what they say of each order and who had a payload aboard for it."""

    def __init__(self):
        self.orders: dict[str, dict] = {}
        self.carried: dict[str, set[str]] = {}
        self.watched: str | None = None
        self.missed: list[str] = []
        super().__init__()

    def pump(self) -> None:
        for frame in self.stream.frames():
            if "robots" not in frame:
                continue
            for robot in frame["robots"]:
                self.robots[robot["serial_number"]] = robot
                if self.watched and robot.get("carrying") == "present":
                    self.carried.setdefault(self.watched, set()).add(robot["serial_number"])
            self.orders |= {o["external_id"]: o for o in frame.get("orders") or []}
            self.alarms = frame.get("alarms") or []

    def off(self, serial: str, place: tuple[float, float]) -> float:
        robot = self.robots[serial]
        return math.dist(place, (robot["x"], robot["y"]))


def judge_given_again(said: dict | None, robot: str, times: int = 1) -> list[str]:
    """What failed of an order given out again: how often, why, and at which robot it broke off."""
    said = said or {}
    failed = []
    if said.get("times") != times:
        failed.append(f"the order says it was given again {said.get('times')} times, not {times}")
    if said.get("reason") != "emergency_stop":
        failed.append(f"it says it broke off for {said.get('reason')}")
    if str(said.get("robot_id")) != robot:
        failed.append(f"it says it broke off at {said.get('robot_id')}")
    return failed


def judge_told(statuses: list[dict]) -> list[str]:
    """What failed of what the upstream was told of an order that went to its end."""
    states = [s.get("state", "ORDER_RECEIVED") for s in statuses]
    failed = [f"the upstream was told {s}" for s in states if s in ENDED and s != "ORDER_COMPLETED"]
    if states.count("ORDER_COMPLETED") != 1:
        failed.append(f"the upstream was told {states.count('ORDER_COMPLETED')} times that it completed")
    return failed


def judge_set_off(seen: list[tuple[float, float]]) -> list[str]:
    """What failed of a robot that is to wait for the one at the end of its link, of `seen` as
    (how far it has gone, how far the other is off that node) at each look, in m."""
    waited = [off for gone, off in seen if gone <= SET_OFF_M]
    if len(waited) == len(seen):
        return ["it never set off"]
    failed = []
    if not waited or min(waited) > KEPT_OFF_M:
        failed.append("it was not seen to wait while the other stood at the node")
    if (off := seen[len(waited)][1]) <= KEPT_OFF_M:
        failed.append(f"it set off with the other {off:.1f} m off the node")
    return failed


def order_for_anybody(w: Orders) -> str:
    answer = grpc("SubmitOrder", {
        "order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
        "source_zone_id": PICK, "dest_zone_id": DROP, "payload_type": "drill-tote",
        "steps": [{"kind": "STEP_PICK", "target": PICK}, {"kind": "STEP_DROP", "target": DROP}]})
    if not answer.get("success"):
        sys.exit(f"FAIL: the order was refused: {answer}")
    w.say(f"{PICK} -> {DROP}, whoever comes: order {answer['orderId']}")
    return answer["orderId"]


def stand_at(w: Orders, serial: str, node: str) -> None:
    place = base.WAIT_NODES[node]
    if w.off(serial, place) > 0.5:
        w.ended(move(w, serial, node), 120)
    w.pump()
    w.need(f"{serial} stands at {node}", w.off(serial, place) < 0.5, f"{w.off(serial, place):.1f} m off")


def stopped_on_its_way(w: Orders, place: tuple[float, float], within: tuple[float, float]) -> str:
    """An order for whoever comes, which CONDUIT-01 sets out for and is stopped on, by the button
    at the robot, as it is `within` m of `place`."""
    stand_at(w, CONVEYOR, "W1")
    stand_at(w, FORK, "W2")
    order = w.watched = order_for_anybody(w)
    robot, bearer = w.robots[FORK]["robot_id"], token()
    near, far = within

    def there() -> bool:
        return bool(w.robots[FORK].get("current_task")) and w.off(FORK, W2) > 1 and near < w.off(FORK, place) < far
    if not w.wait(f"{FORK} sets out for it", there, 60):
        w.missed.append(f"{FORK} was not seen {near} to {far} m off {place}")
        raise Stopped(w.missed[-1])
    http("PUT", f"{base.ROBOT_SIM}/robots/{robot}/causes/estop_pressed", bearer, {})
    w.wait("it stands", lambda: w.robots[FORK]["fault"] != "None" and not w.robots[FORK]["velocity"], 10)
    w.say(f"{FORK} is stopped {w.off(FORK, place):.1f} m off {place}, {w.robots[FORK].get('carrying')} aboard")
    return order


def let_go(w: Orders) -> None:
    w.cause(FORK, "estop_pressed", None)
    time.sleep(1)
    w.reset(FORK)
    w.wait(f"{FORK} is ready again", lambda: w.robots[FORK]["fault"] == "None", 20)


def ends_well(w: Orders, order: str) -> None:
    base.completes(w, order)
    failed = judge_told(w.told(order))
    w.check("the upstream is told that it completed, and of no failure", not failed, "; ".join(failed))
    carried = w.carried.get(order, set())
    w.check("one robot alone had the payload aboard", len(carried) == 1, sorted(carried))


def stopped(w: Orders) -> None:
    order = stopped_on_its_way(w, W2, CLEAR_M)
    try:
        w.wait("the order says it was given again", lambda: (w.orders.get(order) or {}).get("given_again"), 30)
        said = (w.orders.get(order) or {}).get("given_again")
        failed = judge_given_again(said, w.robots[FORK]["robot_id"])
        w.check("it says so once, why and at which robot", not failed, "; ".join(failed))
        w.need(f"{CONVEYOR} takes it", bool(w.wait("it", lambda: w.robots[CONVEYOR].get("current_task"), 60)))
        w.check("nobody is asked for anything of the order", w.held(order) is None)
        ends_well(w, order)
        w.check(f"{CONVEYOR} carried it", w.carried.get(order) == {CONVEYOR}, w.carried.get(order))
        w.check(f"{FORK} stands where it was stopped", w.robots[FORK]["fault"] != "None")
    finally:
        let_go(w)


def end_taken(w: Orders) -> None:
    order = stopped_on_its_way(w, W2, CLEAR_M)
    try:
        ends_well(w, order)
        there = w.wait(f"{CONVEYOR} stands at the end of the link",
                       lambda: w.off(CONVEYOR, GATE) < 0.3 and not w.robots[CONVEYOR]["velocity"], 60)
        if not there:
            w.missed.append(f"{CONVEYOR} did not stay at {GATE} once it was done")
            raise Stopped(w.missed[-1])
        stood = (w.robots[FORK]["x"], w.robots[FORK]["y"])
    finally:
        let_go(w)
    past = w.order(FORK, base.RACK, base.UPPER, None)
    seen: list[tuple[float, float]] = []

    def sets_off() -> bool:
        seen.append((w.off(FORK, stood), w.off(CONVEYOR, GATE)))
        return seen[-1][0] > SET_OFF_M
    w.wait(f"{FORK} sets off", sets_off, 150)
    failed = judge_set_off(seen)
    w.check("it waits for the node and sets off once the other has left it", not failed, "; ".join(failed))
    base.completes(w, past)


def in_the_way(w: Orders) -> None:
    order = stopped_on_its_way(w, GATE, IN_THE_WAY_M)
    try:
        until, nearest = time.monotonic() + BARRED_S, math.inf
        while time.monotonic() < until:
            w.pump()
            nearest = min(nearest, w.off(CONVEYOR, GATE))
            time.sleep(0.3)
        state = w.status(order).get("state")
        w.check("the order stays open", state not in ENDED, state)
        w.check("an alarm says that the robot is stopped", bool(STOPPED & w.codes(FORK)), sorted(w.codes(FORK)))
        w.check(f"{CONVEYOR} keeps off it", nearest > KEPT_OFF_M, f"{nearest:.1f} m off the gate at the nearest")
    finally:
        let_go(w)
    ends_well(w, order)
    w.say(f"given again: {(w.orders.get(order) or {}).get('given_again')}, carried by {w.carried.get(order)}")


SCENES = {"stopped": stopped, "end-taken": end_taken, "in-the-way": in_the_way}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scenes", nargs="+", choices=list(SCENES))
    args = parser.parse_args()
    w = Orders()
    if not w.wait("both robots are there", lambda: {FORK, CONVEYOR} <= w.robots.keys(), 30):
        return 1
    try:
        for name in args.scenes:
            print(f"== {name}", flush=True)
            SCENES[name](w)
    except Stopped as e:
        w.say(f"the run stops here: {e}")
    finally:
        w.cause(FORK, "estop_pressed", None)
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
