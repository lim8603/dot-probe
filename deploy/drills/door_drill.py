"""The door drill: robots pass a door on their route through the real Solution, fleet and robot-sim (ADR-102).

The seed lays a door pl-8 on a lane between the two cells, with a longer way
round it (`seed-protocol-port.ps1 -DoorDrill`): DA (19, 27) - DW1 | door | DW2 -
DB (19, 19), and DA - R1 - R2 - DB. Move orders send the robots across it; each
scene sets the door's fault through robot-sim's entrance before the robot meets
it and reads the fleet's frames (Redis) for what happened:

  1 pass        CONDUIT-01 N1 -> DB: its route runs through the door and it ends
                past it, no door alarm
  2 in turn     CONDUIT-01 DB -> N1 and CONDUIT-02 N3 -> DA at once: both pass,
                never both in the door's zone
  3 left open   stuck_open, CONDUIT-02 DA -> DB: the order completes and the
                fleet stands door_left_open against the door; the fault fixed,
                DB -> DA through the door clears it
  4 shut        stuck_closed, CONDUIT-02 DA -> DB: the robot fails its task in
                front of the door and the fleet sends the same task again, round
                by R1 and R2
  5 cancel      a door slow to close, CONDUIT-02 DB -> DA cancelled while it
                waits past the door for it to close, then a new order: the robot
                reports the cancel only once the door is shut, and takes the new
                task only after that

A route is costed by time, the turn to set off included, so a robot facing
away from the door would be routed round it: the drill turns the link R1 - R2
off for its run (the live layer's override), and on only once scene 4's route
runs through the door, for the fleet to send it round. Scene 2 turns the lane
N1 - N3 off as well: the robot that would wait for the door goes that way.

The fleet's frames carry no task events, so scenes 4 and 5 read the robots'
task lines from robot-sim's log; CONDUIT-01 stands idle through both, so every
task line in them is CONDUIT-02's.

A robot that cannot pass the door (no radio module) is routed round it in the
fleet's own tests; this drill's robots all can.

Needs the plaintext conduit stack started after the seed went live, with the
fleet naming the seed's install (dev-protocol-port-fleet) when this host has
another in use:

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -DoorDrill
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -SwInstanceId <install id>
  python deploy/drills/door_drill.py

The drill neither starts nor stops the stack. The robots must stand where the
stack starts them (N1 and N3). Exit 0 = every expectation held.
"""

import argparse
import math
import re
import sys
import time
import uuid
from collections import defaultdict
from datetime import datetime, timezone

from drive_limits_drill import FLEET_HTTP, SOLUTION, http, token
from pio_step_drill import Stream
from robot_sim_orders import STACK, grpc

ROBOT_SIM = "http://127.0.0.1:21111"
DOOR = "pl-8"
ZONE = f"door:{DOOR}"
LEFT_OPEN = "door_left_open"
NODES = {"N1": (14, 30), "N3": (14, 10), "DA": (19, 27), "DW1": (19, 25), "DW2": (19, 23),
         "DB": (19, 19), "R1": (21.5, 25), "R2": (21.5, 21)}
C1, C2 = "CONDUIT-01", "CONDUIT-02"
# A robot ends a move short of a node by its arrival radius (0.2 m), m.
AT_M = 0.35
OPEN = ("ORDER_RECEIVED", "ORDER_PROCESSING", None)


class World:
    """What the fleet's frames showed, from the drill's start on."""

    def __init__(self):
        self.stream = Stream()
        self.started = time.monotonic()
        self.robot = {}
        self.serial_of = {}
        self.standing: dict[tuple[str, str], str] = {}
        self.raised: list[tuple[float, str, str, str]] = []
        self.cleared: list[tuple[float, str, str]] = []
        self.routes = defaultdict(set)
        self.in_zone: list[tuple[float, set[str]]] = []

    def now(self) -> float:
        return time.monotonic() - self.started

    def say(self, what: str) -> None:
        print(f"{self.now():6.1f} s  {what}")

    def name(self, source: str) -> str:
        return self.serial_of.get(source, source)

    def pump(self) -> None:
        t = self.now()
        for frame in self.stream.frames():
            if "robots" not in frame:
                continue
            for r in frame["robots"]:
                serial = r.get("serial_number")
                if not serial:
                    continue
                self.robot[serial] = r
                self.serial_of[str(r["robot_id"])] = serial
                self.routes[serial].update(r.get("route") or [])
            zone = next((z for z in frame.get("zones", []) if z["zone_id"] == ZONE), None)
            inside = {self.name(str(o)) for o in (zone or {}).get("occupants", [])}
            if not self.in_zone or self.in_zone[-1][1] != inside:
                self.in_zone.append((t, inside))
            now = {(a["source"], a["code"]): a.get("grade", "") for a in frame.get("alarms", [])}
            for key in now.keys() - self.standing.keys():
                self.raised.append((t, self.name(key[0]), key[1], now[key]))
                self.say(f"raised {key[1]} {now[key]} on {self.name(key[0])}")
            for key in self.standing.keys() - now.keys():
                self.cleared.append((t, self.name(key[0]), key[1]))
                self.say(f"cleared {key[1]} on {self.name(key[0])}")
            self.standing = now

    def at(self, serial: str, node: str) -> bool:
        r = self.robot.get(serial)
        x, y = NODES[node]
        return r is not None and math.hypot(r["x"] - x, r["y"] - y) <= AT_M

    def mark(self) -> None:
        """Forgets the routes seen so far."""
        self.routes.clear()


class RobotLog:
    """robot-sim's task lines written after the mark, as (UTC time, task, what)."""

    LINE = re.compile(r"^(\S+?)Z .*fleet link: "
                      r"(?:took task (\S+) \(\w+\)(?: of mission (\S+))?|task (\S+) (done|cancelled|failed: \w+))")

    def __init__(self):
        self.path = STACK / "robot-sim.log"
        self.mark()

    def mark(self) -> None:
        self.at = self.path.stat().st_size

    def _matches(self) -> list[re.Match]:
        with self.path.open("rb") as f:
            f.seek(self.at)
            text = f.read().decode("utf-8", errors="replace")
        return [m for m in map(self.LINE.match, text.splitlines()) if m]

    @staticmethod
    def _when(m: re.Match) -> datetime:
        return datetime.fromisoformat(m.group(1)[:26])

    def lines(self) -> list[tuple[datetime, str, str]]:
        return [(self._when(m), m.group(2) or m.group(4), "took" if m.group(2) else m.group(5))
                for m in self._matches()]

    def took(self) -> list[tuple[datetime, str, str | None]]:
        """Each take as (UTC time, task, mission); the mission is None on a line
        written before robot-sim named it."""
        return [(self._when(m), m.group(2), m.group(3)) for m in self._matches() if m.group(2)]


def door(method: str, cause: str, bearer: str, body: dict | None = None) -> None:
    http(method, f"{ROBOT_SIM}/world/doors/{DOOR}/causes/{cause}", bearer, body)


def clear_door(bearer: str) -> None:
    world = http("GET", f"{ROBOT_SIM}/world/doors", bearer)
    for d in world.get("doors", []):
        if d["equipment_id"] == DOOR:
            for c in d.get("causes", []):
                door("DELETE", c["cause"], bearer)


def door_open(bearer: str):
    world = http("GET", f"{ROBOT_SIM}/world/doors", bearer)
    return next((d.get("open") for d in world.get("doors", []) if d["equipment_id"] == DOOR), None)


class WayRound:
    """The way round the door, turned off through the live layer so the door is
    the one way between DA and DB.

    A route is costed by time, the turn to set off included (ADR-109): a robot
    standing at DA facing away from the door is routed round by R1 and R2,
    sooner than turning back to it, and a scene that needs the door would miss
    it. The link between R1 and R2 off cuts the way round; a scene that needs a
    robot sent round turns it on again. The switch is the operator's override
    (ADR-068), cleared at the end so the seed is left as it was drawn.

    Used as a context manager, so every way out of a run clears what it set,
    a switch that failed half way among them. An override already standing on
    one of its links that a drill did not set is the operator's: the drill
    refuses to start rather than overwrite or clear it. One a drill set and
    never cleared, as a run killed outright leaves, is taken as its own.

    The link, not a node: the seed has no wait node, and R1 and R2 are the
    free nodes off DA and DB a robot is moved aside to. With R1 off, CONDUIT-02
    bound for DA waited on CONDUIT-01 idle at N1 with nowhere to move it; with
    R2 off, the fleet moved CONDUIT-02 off N3 before letting CONDUIT-01 end at
    DB, its one other way out.
    """

    ROUND = ("L-R1-R2", "L-R2-R1")
    # The lane N1 - N3 west of the door: two robots crossing the door at once
    # from N3 and DB, the one that waits for the door is routed this way.
    WEST = ("L-N1-N3", "L-N3-N1")
    # How long the fleet may take to act on a changed override, s.
    DELIVERY_S = 15.0
    # How every override a drill sets begins its reason.
    REASON = "door drill:"

    def __init__(self, links: tuple[str, ...] = ROUND, name: str = "the way round the door",
                 seed_solution: str = "dev-robot-cells"):
        self.links, self.name = links, name
        self.bearer = http("POST", f"{SOLUTION}/api/v1/auth/login",
                           body={"username": "developer", "password": "developer"})["access_token"]
        listing = http("GET", f"{SOLUTION}/api/v1/solutions?page_size=100", self.bearer)
        live = [s["id"] for s in listing.get("items", [])
                if s.get("name") == seed_solution and s.get("lifecycle") == "live"]
        if not live:
            sys.exit(f"FAIL: no live {seed_solution}: seed it first")
        self.url = f"{SOLUTION}/api/v1/solutions/{live[0]}/overrides"
        # Links this drill may have set an override on and not cleared yet.
        self.set_on: list[str] = []

    def __enter__(self) -> "WayRound":
        self.off()
        return self

    def __exit__(self, kind, _value, _trace) -> bool:
        left = self.clear()
        if left and kind is None:
            sys.exit(f"FAIL: {self.name} left off: {'; '.join(left)}")
        return False

    def off(self) -> None:
        standing = http("GET", self.url, self.bearer) or []
        theirs = [o for o in standing
                  if o.get("kind") == "link" and o.get("object_id") in self.links
                  and not (o.get("reason") or "").startswith(self.REASON)]
        if theirs:
            sys.exit(f"FAIL: {self.name} carries an operator's override "
                     + ", ".join(f"{o['object_id']} enabled={o['enabled']} ({o.get('reason') or 'no reason'})"
                                 for o in theirs)
                     + ": the drill would overwrite it; clear it in the console first")
        try:
            for link in self.links:
                # Noted before the request: one that timed out may still have been saved.
                if link not in self.set_on:
                    self.set_on.append(link)
                http("PUT", f"{self.url}/link/{link}", self.bearer,
                     {"enabled": False, "reason": f"{self.REASON} {self.name} off, for the door to be the way"})
            if not self._delivered("off"):
                sys.exit(f"FAIL: the fleet did not take {self.name} off within {self.DELIVERY_S:.0f} s")
        except BaseException:
            self.clear()
            raise

    def on(self) -> None:
        left = self.clear()
        if left:
            sys.exit(f"FAIL: {self.name} not on again: {'; '.join(left)}")

    def clear(self) -> list[str]:
        """Clears every override this drill set, each on its own so one that
        fails leaves the rest cleared; what it could not clear, said and returned."""
        if not self.set_on:
            return []
        left = []
        for link in list(self.set_on):
            try:
                http("DELETE", f"{self.url}/link/{link}", self.bearer)
                self.set_on.remove(link)
            except Exception as e:  # noqa: BLE001 - every link is tried, each failure reported
                left.append(f"{link} not cleared ({e})")
        if not self._delivered("on"):
            left.append(f"the fleet did not take it within {self.DELIVERY_S:.0f} s")
        for problem in left:
            print(f"         FAIL: {self.name}: {problem} - clear it in the console's overrides")
        return left

    def _delivered(self, what: str) -> bool:
        deadline = time.monotonic() + self.DELIVERY_S
        while time.monotonic() < deadline:
            try:
                pending = http("GET", f"{self.url}/delivery", self.bearer).get("pending")
            except Exception:  # noqa: BLE001 - read again until the deadline
                pending = True
            if not pending:
                print(f"         {self.name} is {what}")
                return True
            time.sleep(0.5)
        return False


def move(w: World, serial: str, node: str) -> str:
    answer = grpc("SubmitOrder", {
        "order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
        "kind": "ORDER_KIND_MOVE", "dest_zone_id": node, "robot": serial,
    })
    if not answer.get("success"):
        sys.exit(f"FAIL: move {serial} -> {node} refused: {answer}")
    w.say(f"{serial} -> {node}: order {answer['orderId']}")
    return answer["orderId"]


def settle(w: World, orders: dict[str, str], timeout_s: float, during=None) -> dict[str, str]:
    """Pumps the frames until every order in `orders` (name -> id) ended; their states."""
    ends: dict[str, str] = {}
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline and len(ends) < len(orders):
        w.pump()
        if during:
            during()
        for name, oid in orders.items():
            if name not in ends:
                state = grpc("GetOrderStatus", {"order_id": oid}).get("state")
                if state not in OPEN:
                    ends[name] = state
                    w.say(f"{name} {state}")
        time.sleep(0.5)
    for name in orders.keys() - ends.keys():
        ends[name] = "OPEN"
        grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": orders[name]})
        w.say(f"{name} still open after {timeout_s:.0f} s: cancelled")
    return ends


def through_door(w: World, serial: str) -> bool:
    return {"DW1", "DW2"} <= w.routes[serial]


def round_door(w: World, serial: str) -> bool:
    return {"R1", "R2"} <= w.routes[serial]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--timeout", type=float, default=240, help="for each scene's orders, s")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    with WayRound() as way:
        return run(args, way)


def run(args, way: WayRound) -> int:
    bearer = token()
    left = http("GET", f"{FLEET_HTTP}/missions/held", bearer) or []
    if left:
        sys.exit(f"FAIL: {len(left)} mission(s) held from before: settle them first")
    w = World()
    log = RobotLog()
    clear_door(bearer)
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline and not (w.at(C1, "N1") and w.at(C2, "N3")):
        w.pump()
        time.sleep(0.5)
    if not (w.at(C1, "N1") and w.at(C2, "N3")):
        sys.exit("FAIL: the robots do not stand at N1 and N3: restart the stack")
    results: list[tuple[str, list[str]]] = []

    def scene(name: str, failures: list[str]) -> None:
        results.append((name, failures))
        w.say(f"scene {name}: {'PASS' if not failures else 'FAIL ' + '; '.join(failures)}")

    # 1 pass
    w.mark()
    ends = settle(w, {C1: move(w, C1, "DB")}, args.timeout)
    f = []
    if ends[C1] != "ORDER_COMPLETED":
        f.append(f"{C1} {ends[C1]}")
    if not through_door(w, C1):
        f.append(f"route did not run through the door: {sorted(w.routes[C1])}")
    if not any(C1 in inside for _, inside in w.in_zone):
        f.append(f"{C1} never seen in {ZONE}")
    if not w.at(C1, "DB"):
        f.append(f"{C1} not at DB")
    if any(code == LEFT_OPEN for _, _, code, _ in w.raised):
        f.append(f"{LEFT_OPEN} raised")
    scene("1 pass", f)

    # 2 in turn
    w.mark()
    zone_from = len(w.in_zone)
    with WayRound(WayRound.WEST, "the lane west of the door"):
        ends = settle(w, {C1: move(w, C1, "N1"), C2: move(w, C2, "DA")}, args.timeout)
    f = [f"{s} {e}" for s, e in ends.items() if e != "ORDER_COMPLETED"]
    f += [f"{s} did not pass the door: {sorted(w.routes[s])}" for s in (C1, C2) if not through_door(w, s)]
    both = [t for t, inside in w.in_zone[zone_from:] if {C1, C2} <= inside]
    if both:
        f.append(f"both robots in {ZONE} at {both[0]:.1f} s")
    seen = [inside for _, inside in w.in_zone[zone_from:] if inside]
    w.say(f"{ZONE} occupants in turn: {[sorted(s) for s in seen]}")
    scene("2 in turn", f)

    # 3 left open
    w.mark()
    door("PUT", "stuck_open", bearer)
    ends = settle(w, {C2: move(w, C2, "DB")}, args.timeout)
    hold = time.monotonic() + 5
    while time.monotonic() < hold:
        w.pump()
        time.sleep(0.5)
    f = [] if ends[C2] == "ORDER_COMPLETED" else [f"{C2} {ends[C2]}"]
    stood = [r for r in w.raised if r[1] == DOOR and r[2] == LEFT_OPEN]
    if not stood:
        f.append(f"{LEFT_OPEN} never raised against {DOOR}")
    elif stood[-1][3] != "Warning":
        f.append(f"{LEFT_OPEN} graded {stood[-1][3]}, not Warning")
    if (DOOR, LEFT_OPEN) not in w.standing:
        f.append(f"{LEFT_OPEN} not standing 5 s after the order")
    door("DELETE", "stuck_open", bearer)
    w.mark()
    ends = settle(w, {C2: move(w, C2, "DA")}, args.timeout)
    if ends[C2] != "ORDER_COMPLETED":
        f.append(f"the pass after the fix: {C2} {ends[C2]}")
    if not through_door(w, C2):
        f.append(f"the pass after the fix went round: {sorted(w.routes[C2])}")
    hold = time.monotonic() + 5
    while time.monotonic() < hold and (DOOR, LEFT_OPEN) in w.standing:
        w.pump()
        time.sleep(0.5)
    if (DOOR, LEFT_OPEN) in w.standing:
        f.append(f"{LEFT_OPEN} still standing after a pass that closed the door")
    scene("3 left open", f)

    # 4 shut
    w.mark()
    log.mark()
    raised_from = len(w.raised)
    door("PUT", "stuck_closed", bearer)
    sent_round = []

    def round_once_at_the_door() -> None:
        # The way round opens only once the route runs through the door, so the
        # fleet has it when the robot fails at the door.
        if not sent_round and through_door(w, C2):
            way.on()
            sent_round.append(True)

    ends = settle(w, {C2: move(w, C2, "DB")}, args.timeout, round_once_at_the_door)
    door("DELETE", "stuck_closed", bearer)
    way.off()
    f = [] if ends[C2] == "ORDER_COMPLETED" else [f"{C2} {ends[C2]}"]
    tasks = log.lines()
    for when, task, what in tasks:
        print(f"         {when:%H:%M:%S.%f}  task {task[:8]} {what}")
    failed = [(i, task) for i, (_, task, what) in enumerate(tasks) if what == "failed: handshake"]
    if not failed:
        f.append(f"{C2} reported no task failed on the door's handshake")
    elif not any(task == failed[0][1] and what == "took" for _, task, what in tasks[failed[0][0] + 1:]):
        f.append("the fleet did not send the failed task again")
    if not sent_round:
        f.append(f"{C2}'s route never ran through the door: {sorted(w.routes[C2])}")
    elif not round_door(w, C2):
        f.append(f"{C2} was not sent round the door: {sorted(w.routes[C2])}")
    if not w.at(C2, "DB"):
        f.append(f"{C2} not at DB")
    timeouts = sorted({code for _, who, code, _ in w.raised[raised_from:]
                       if who == C2 and code.startswith("PIO_TIMEOUT_DOOR")})
    w.say(f"{C2} door alarms: {timeouts}")
    if not timeouts:
        f.append(f"{C2} raised no door stage alarm")
    scene("4 shut", f)

    # 5 cancel: CONDUIT-02 drives north, so past the door's middle (y 24) it waits
    # at DW1 for the door to close behind it.
    w.mark()
    log.mark()
    close_ms = 8000
    door("PUT", "slow", bearer, {"open_ms": 1000, "close_ms": close_ms})
    first = move(w, C2, "DA")
    state = {"cancelled_at": None, "still_since": None, "second": None}

    def watch() -> None:
        if state["cancelled_at"] is not None:
            return
        r = w.robot.get(C2) or {}
        past = r.get("y", 0) > NODES["DW1"][1] - 0.5 and C2 in w.in_zone[-1][1]
        if not (past and abs(r.get("velocity", 1)) < 0.02):
            state["still_since"] = None
        elif state["still_since"] is None:
            state["still_since"] = time.monotonic()
        elif time.monotonic() - state["still_since"] >= 1.0:
            grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": first})
            state["cancelled_at"] = datetime.now(timezone.utc).replace(tzinfo=None)
            w.say(f"cancelled {first} while {C2} waits past the door ({r['x']:.2f}, {r['y']:.2f})")
            state["second"] = move(w, C2, "DB")

    ends = settle(w, {"first": first}, args.timeout, watch)
    f = []
    if state["second"] is None:
        door("DELETE", "slow", bearer)
        scene("5 cancel", [f"{C2} never waited past the door to cancel on", f"first order {ends['first']}"])
    else:
        if ends["first"] != "ORDER_CANCELLED":
            f.append(f"the cancelled order ended {ends['first']}")
        ends = settle(w, {"second": state["second"]}, args.timeout)
        door("DELETE", "slow", bearer)
        if ends["second"] != "ORDER_COMPLETED":
            f.append(f"the new order ended {ends['second']}")
        tasks = log.lines()
        for when, task, what in tasks:
            print(f"         {when:%H:%M:%S.%f}  task {task[:8]} {what}")
        ended = next((i for i, (_, _, what) in enumerate(tasks) if what == "cancelled"), None)
        if ended is None:
            f.append(f"{C2} never reported the cancel")
        else:
            took = [when for when, _, what in tasks[:ended] if what == "took"]
            if len(took) > 1:
                f.append(f"{C2} took a new task before it reported the cancel")
            if not any(what == "took" for _, _, what in tasks[ended + 1:]):
                f.append(f"{C2} took no new task after the cancel")
            # The robot closes the door before it ends: most of the close is left to wait.
            waited = (tasks[ended][0] - state["cancelled_at"]).total_seconds()
            w.say(f"{C2} reported the cancel {waited:.1f} s after it was sent")
            if waited < close_ms / 1000 / 2:
                f.append(f"{C2} reported the cancel {waited:.1f} s after it, not waiting for the door to close")
        if any(code == "robot_task_mismatch" for _, who, code, _ in w.raised if who == C2):
            f.append("robot_task_mismatch raised")
        hold = time.monotonic() + 10
        while time.monotonic() < hold and door_open(bearer) is not False:
            time.sleep(0.5)
        if door_open(bearer) is not False:
            f.append(f"the door ends open ({door_open(bearer)})")
        scene("5 cancel", f)

    print()
    for name, failures in results:
        print(f"| {name} | {'PASS' if not failures else 'FAIL'} | {'; '.join(failures)} |")
    bad = sum(1 for _, failures in results if failures)
    print("PASS" if not bad else f"{bad} scene(s) failed")
    return 0 if not bad else 1


if __name__ == "__main__":
    sys.exit(main())
