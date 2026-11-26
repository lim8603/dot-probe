"""The link loss drill: robots whose wireless link fades through the real Solution, fleet and robot-sim (ADR-110).

A robot's link is made to fade through robot-sim's entrance (`fleet_link_lost`,
mode silent): the connection stays, nothing passes either way, and the robot
drives on by what it last took while the fleet hears nothing. Each scene fades
CONDUIT-01's link at a chosen moment and reads the fleet's frames (Redis) and
the robots' task lines (robot-sim's log):

  1 moving      CONDUIT-01 W2 -> C1B through N1 and the hub CH; its link fades
                on the way from N1 to CH and its order is cancelled while it is
                unheard, then CONDUIT-02 is sent W1 -> C3B through N3 and CH:
                CONDUIT-02 keeps off CH until CONDUIT-01 is heard again
  2 dispatch    CONDUIT-01's link fades as an order for cell 1 comes in, which
                the fleet gives it: the dispatch goes unanswered, and the order
                is held for it, never sent to CONDUIT-02, until it is heard
  3 working     an order per cell; CONDUIT-01's link fades while it stands at
                its pick port: the transfer runs on, and both orders complete
  4 on and off  an order per cell; CONDUIT-01's link fades and comes back four
                times while it works, the last fade past the fleet's offline
                threshold: both orders complete
  5 back        CONDUIT-01's link fades past the offline threshold while it
                stands idle, and an order for cell 1 comes in as the link is
                back: for half the threshold after, while its reports settle,
                CONDUIT-01 takes no task and its robot_comms_lost stays up,
                cleared once and not raised again

Through every scene:

  - no robot ever touches another (robot-sim's collisions) and none stops on
    its protective field (SAFETY_FIELD_*_PROTECTIVE): what an unheard robot
    held was given to no other
  - no task is taken twice (robot-sim's `took task` lines): work an unheard
    robot was sent went to no other
  - no robot that holds a task stands still 5 s past the longer of the
    fleet's offline threshold and its drive stall timeout with no alarm
    standing in the frame: no stop goes unexplained

and a fade past the robot's keep-alive is heard as CONDUIT-01's FLEET_LINK_LOST
once the link is back, then lowered, while a fade past the fleet's offline
threshold raises robot_comms_lost on it, cleared once it is heard. At the end,
each fade of 4 s or more is one link drop in the fleet's ledger, starting and
lasting as the fade did and carrying the link last reported, and CONDUIT-02,
never faded, has none.

The robots read their link off the dev field (`deploy/robot-sim/signal-dev.toml`),
which fades no link on its own, and the fleet's frames carry what they read:
both robots report a link before the first scene, and in scene 1 CONDUIT-02's,
which drives on to the corners while CONDUIT-01's order is cut short, reaches
the fleet roamed from the west access point to the east one.

Needs the plaintext conduit stack started on the dev field, its order ledger
emptied, after the curve seed went live with robots that wait where their work
ended and payload types it declares, the fleet naming the seed's install (dev-protocol-port-fleet) when this
host has another in use:

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill -WorkDone stay -DriveLimits
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -Signal deploy/robot-sim/signal-dev.toml -SwInstanceId <install id>
  python deploy/drills/link_loss_drill.py

The robots wait where their work ended, so each stands where the drill last
sent it. An order left from an earlier run would hold a robot, so the ledger
starts empty.

The drill neither starts nor stops the stack. The robots must stand idle when it
starts; it sends them to the curve seed's wait nodes, CONDUIT-01 to W2 off N1 and
CONDUIT-02 to W1 off N3, and each scene starts from there and sends them back. A
robot standing idle in the work area, its start node too, is pushed out of the
zone whenever the other waits on it (ADR-097): only at a wait node does it stay
put through the other's work. Exit 0 = every expectation held.
"""

import argparse
import math
import subprocess
import sys
import time
import uuid
from collections import defaultdict

from door_drill import OPEN, RobotLog
from drive_limits_drill import FLEET_HTTP, SOLUTION, http, token
from pio_step_drill import Stream
from robot_sim_orders import grpc

ROBOT_SIM = "http://127.0.0.1:21111"
NODES = {"N1": (14, 30), "N3": (14, 10), "CH": (19, 20), "N2": (18, 30), "N6": (18, 10),
         "W1": (3, 20), "W2": (3, 23)}
# How long the robots are watched after a move home ends, s: the fleet sends a
# robot that has just arrived aside within a tick or two.
HOME_SETTLE_S = 3.0
# How many times the robots are sent home: a robot moved aside for the other
# goes back once the other has passed.
HOME_ROUNDS = 3
C1, C2 = "CONDUIT-01", "CONDUIT-02"
# Where each robot stands idle between scenes, the wait node off its cell's start
# node, in the order the robots are sent there (see `home`).
HOME_ORDER = ((C2, "W1"), (C1, "W2"))
# The nodes the stack starts the robots at, home on a seed with no wait node for each.
START_ORDER = ((C2, "N3"), (C1, "N1"))
SEED_SOLUTION = "dev-robot-cells"
CELLS = {C1: {"pick": "pl-1-A1", "drop": "pl-2-A1"}, C2: {"pick": "pl-3-A1", "drop": "pl-4-A1"}}
# A robot ends a move short of a node by its arrival radius (0.2 m), m.
AT_M = 0.35
# Closer to the hub than this, a robot is on it or on a link into it, m.
ON_HUB_M = 1.5
# CONDUIT-01's link fades in scene 1 once it is this close to the hub on its way
# in from N1, about 40 % of the way, m.
FADE_FROM_HUB_M = 6.7
# How far a robot standing still may seem to move, m: the simulated pose is exact.
STILL_M = 0.01
# How much a standing robot's battery must rise to read as charging, 0 – 1: a
# charge is work done standing, a stop on the way to the charger is not.
CHARGING_RISE = 0.005
LINK_LOST = "FLEET_LINK_LOST"
COMMS_LOST = "robot_comms_lost"
PROTECTIVE = ("SAFETY_FIELD_HW_PROTECTIVE", "SAFETY_FIELD_SW_PROTECTIVE")
# The dev field's access points (deploy/robot-sim/signal-dev.toml).
AP_WEST, AP_EAST = "02:00:00:00:00:11", "02:00:00:00:00:12"
# The dev order ledger the fleet records its link drops in (run-local-stack.ps1).
LEDGER_CONTAINER, LEDGER_DB = "probe-timescale", "probe_fleet"
# The fleet records a gap of 3 s or more in a robot's reports; a fade this long
# leaves one whichever way the reports either side of it fall.
DROP_HEARD_S = 4.0
# How far a drop's recorded start and length may sit from the fade's: the last
# report before it and the first after it come up to a report interval apart.
DROP_START_SLACK_S = 2.0
DROP_LENGTH_SLACK_S = 2.5


class World:
    """What the fleet's frames showed, from the drill's start on."""

    def __init__(self, still_s: float):
        self.stream = Stream()
        self.started = time.monotonic()
        self.still_s = still_s
        self.robot = {}
        self.serial_of = {}
        self.standing: dict[tuple[str, str], str] = {}
        # What each standing alarm is filled with, as the last frame gave it.
        self.params: dict[tuple[str, str], dict] = {}
        self.raised: list[tuple[float, str, str, str]] = []
        self.cleared: list[tuple[float, str, str]] = []
        self.tasks = defaultdict(set)
        self.task_seen: dict[tuple[str, str], float] = {}
        self.attached: dict[str, list[str]] = defaultdict(list)
        # When each robot holding a task stopped: (t, x, y, battery).
        self.still_since: dict[str, tuple[float, float, float, float]] = {}
        # When an alarm last stood on each robot, by serial.
        self.alarmed_at: dict[str, float] = {}
        self.unexplained: list[tuple[float, str, float]] = []

    def now(self) -> float:
        return time.monotonic() - self.started

    def standing_of(self, code: str) -> list[tuple[str, dict]]:
        """Each robot `code` stands on now, by serial, with what the alarm is filled with."""
        return [(self.name(source), self.params.get((source, c), {}))
                for source, c in self.standing if c == code]

    def say(self, what: str) -> None:
        print(f"{self.now():6.1f} s  {what}")

    def name(self, source: str) -> str:
        return self.serial_of.get(source, source)

    def pump(self) -> None:
        t = self.now()
        for frame in self.stream.frames():
            self.take(t, frame)

    def take(self, t: float, frame: dict) -> None:
        """Takes one frame in; a read returns many, each taken in its turn."""
        if "robots" in frame:
            for r in frame["robots"]:
                serial = r.get("serial_number")
                if not serial:
                    continue
                self.robot[serial] = r
                self.serial_of[str(r["robot_id"])] = serial
                if r.get("current_task"):
                    task = str(r["current_task"])
                    self.tasks[serial].add(task)
                    self.task_seen.setdefault((serial, task), t)
                attach = (r.get("link") or {}).get("attach_id")
                if attach and (not self.attached[serial] or self.attached[serial][-1] != attach):
                    self.attached[serial].append(attach)
            now = {(a["source"], a["code"]): a.get("grade", "") for a in frame.get("alarms", [])}
            for key in now.keys() - self.standing.keys():
                self.raised.append((t, self.name(key[0]), key[1], now[key]))
                self.say(f"raised {key[1]} {now[key]} on {self.name(key[0])}")
            for key in self.standing.keys() - now.keys():
                self.cleared.append((t, self.name(key[0]), key[1]))
                self.say(f"cleared {key[1]} on {self.name(key[0])}")
            self.standing = now
            self.params = {(a["source"], a["code"]): a.get("params") or {} for a in frame.get("alarms", [])}
            self._stops(t, frame)

    def _stops(self, t: float, frame: dict) -> None:
        """Notes a robot that holds a task and has stood `still_s` with no alarm standing
        on it.

        Standing is read off the pose, not the velocity: an unheard robot's frames
        repeat the velocity it last reported, often not zero. The quiet is counted
        from the later of when the robot stopped and when an alarm last stood on it,
        so an alarm lowered as the robot sets off again explains the stop it had. A
        robot whose battery rises as it stands is charging, at work, not stopped. An
        alarm on another robot explains nothing here: a robot held up behind one is
        alarmed itself once its comms or its drive stall time out.
        """
        for alarm in frame.get("alarms", []):
            self.alarmed_at[self.name(str(alarm.get("source")))] = t
        for r in frame["robots"]:
            serial = r.get("serial_number")
            if not serial:
                continue
            if not r.get("current_task"):
                self.still_since.pop(serial, None)
                continue
            since = self.still_since.get(serial)
            battery = float(r.get("battery") or 0.0)
            if (since is None or math.hypot(r["x"] - since[1], r["y"] - since[2]) > STILL_M
                    or battery >= since[3] + CHARGING_RISE):
                self.still_since[serial] = (t, r["x"], r["y"], battery)
                continue
            if t - max(since[0], self.alarmed_at.get(serial, 0.0)) >= self.still_s:
                self.unexplained.append((t, serial, t - since[0]))
                self.say(f"{serial} stands {t - since[0]:.0f} s on its task, "
                         f"{self.still_s:.0f} s of it with no alarm standing")
                self.still_since[serial] = (t, r["x"], r["y"], battery)

    def at(self, serial: str, node: str) -> bool:
        r = self.robot.get(serial)
        x, y = NODES[node]
        return r is not None and math.hypot(r["x"] - x, r["y"] - y) <= AT_M

    def where(self, serial: str) -> str:
        """The node `serial` stands at, or its position where it is at none."""
        r = self.robot.get(serial)
        if r is None:
            return "nowhere heard"
        node = next((n for n in NODES if self.at(serial, n)), None)
        return node or f"({r['x']:.1f}, {r['y']:.1f})"

    def near(self, serial: str, node: str) -> float:
        r = self.robot[serial]
        x, y = NODES[node]
        return math.hypot(r["x"] - x, r["y"] - y)

    def robot_id(self, serial: str) -> str:
        return str(self.robot[serial]["robot_id"])


class Link:
    """CONDUIT-01's link, faded and brought back through robot-sim's entrance.

    Each call logs in afresh: the drill outlasts a token, and a link left faded
    because a token expired would spoil every scene after.
    """

    def __init__(self, w: World):
        self.w = w
        self.faded_at: float | None = None
        # Each fade's wall-clock start, length, s, and the access point the robot
        # last reported before it, set against the fleet's link drops at the end.
        self.fades: list[tuple[float, float, str | None]] = []
        self.faded_wall = 0.0
        self.faded_on: str | None = None

    def url(self) -> str:
        return f"{ROBOT_SIM}/robots/{self.w.robot_id(C1)}/causes/fleet_link_lost"

    def fade(self, mode: str = "silent") -> None:
        """Fades the link both ways, or with `mode` "deaf" only on its way down to the robot."""
        http("PUT", self.url(), token(), {"mode": mode})
        self.faded_at = self.w.now()
        self.faded_wall = time.time()
        self.faded_on = self.w.attached[C1][-1] if self.w.attached[C1] else None
        self.w.say(f"{C1}'s link faded")

    def back(self) -> None:
        http("DELETE", self.url(), token())
        self.fades.append((self.faded_wall, time.time() - self.faded_wall, self.faded_on))
        self.w.say(f"{C1}'s link back after {self.w.now() - self.faded_at:.1f} s")
        self.faded_at = None

    def faded(self) -> bool:
        return self.faded_at is not None

    def faded_for(self) -> float:
        return self.w.now() - self.faded_at if self.faded_at is not None else 0.0


def move(w: World, serial: str, node: str) -> str:
    answer = grpc("SubmitOrder", {
        "order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
        "kind": "ORDER_KIND_MOVE", "dest_zone_id": node, "robot": serial,
    })
    if not answer.get("success"):
        sys.exit(f"FAIL: move {serial} -> {node} refused: {answer}")
    w.say(f"{serial} -> {node}: order {answer['orderId']}")
    return answer["orderId"]


def items(listing) -> list[dict]:
    return listing.get("items", []) if isinstance(listing, dict) else listing


def declared_payload() -> str:
    """The first payload type the live seed solution declares.

    A transport must name a type, and the fleet refuses one the solution does not
    declare, every type when it declares none; what is carried is not this
    drill's.
    """
    bearer = http("POST", f"{SOLUTION}/api/v1/auth/login",
                  body={"username": "developer", "password": "developer"})["access_token"]
    live = [s for s in items(http("GET", f"{SOLUTION}/api/v1/solutions?page_size=100", bearer))
            if s.get("name") == SEED_SOLUTION and s.get("lifecycle") == "live"]
    if not live:
        sys.exit(f"FAIL: no live {SEED_SOLUTION}: seed it first")
    declared = live[0].get("payload_ids") or []
    if not declared:
        sys.exit(f"FAIL: {SEED_SOLUTION} declares no payload type: seed it with -DriveLimits")
    names = {p["id"]: p["name"] for p in items(http("GET", f"{SOLUTION}/api/v1/payloads?page_size=100", bearer))}
    return names[declared[0]]


def carry(w: World, cell: dict, payload: str) -> str:
    """Orders a cell's pick and drop of `payload` with no robot named: the fleet picks one."""
    answer = grpc("SubmitOrder", {
        "order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
        "source_zone_id": cell["pick"], "dest_zone_id": cell["drop"], "payload_type": payload,
        "steps": [{"kind": "STEP_PICK", "target": cell["pick"]},
                  {"kind": "STEP_DROP", "target": cell["drop"]}],
    })
    if not answer.get("success"):
        sys.exit(f"FAIL: order {cell['pick']} -> {cell['drop']} refused: {answer}")
    w.say(f"order {answer['orderId']}: pick {cell['pick']}, drop {cell['drop']}")
    return answer["orderId"]


def cancel(w: World, order: str) -> None:
    grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": order})
    w.say(f"cancelled {order}")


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
        cancel(w, orders[name])
        w.say(f"{name} still open after {timeout_s:.0f} s: cancelled")
    return ends


def hold(w: World, seconds: float) -> None:
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        w.pump()
        time.sleep(0.5)


def home(w: World, timeout_s: float, homes=HOME_ORDER) -> list[str]:
    """Sends each robot not at its node in `homes` there, one at a time; what went wrong.

    The robots go in the order of `homes`, each once the one before it has
    arrived, so no robot is on its way when the other arrives.

    A move that completed is not enough: the fleet may still move a robot that
    has just arrived aside, and the next scene would then start from places it
    does not assume. Each robot is looked at once the frames have settled, and
    one moved aside is sent back again, in the same order, up to `HOME_ROUNDS`
    rounds; one still away from its home after them is a failure naming where
    it stands.
    """
    f = []
    for round_ in range(HOME_ROUNDS):
        away = [s for s, n in homes if not w.at(s, n)]
        if round_ > 0:
            w.say(f"home round {round_ + 1}: " + ", ".join(f"{s} at {w.where(s)}" for s in away))
        for serial, node in homes:
            if serial not in away:
                continue
            ends = settle(w, {serial: move(w, serial, node)}, timeout_s)
            f += [f"back home: {s} {e}" for s, e in ends.items() if e != "ORDER_COMPLETED"]
        hold(w, HOME_SETTLE_S)
        if all(w.at(s, n) for s, n in homes):
            return f
    return f + [f"back home: {s} at {w.where(s)}" for s, n in homes if not w.at(s, n)]


def collisions(bearer: str) -> list[dict]:
    return http("GET", f"{ROBOT_SIM}/world/collisions", bearer).get("collisions", [])


def took_twice(log: RobotLog) -> list[str]:
    """Tasks taken again while held, or after they were done, since the log's mark.

    A robot answers a task it already holds without taking it again, so a take
    while the task is held is a second robot doing the same work, and a take
    after it was done is the work done twice. A take after the task was
    cancelled or failed is the fleet sending it out again, as it does once a
    robot it had give way has moved aside.
    """
    held: dict[str, bool] = {}
    done: set[str] = set()
    wrong: dict[str, str] = {}
    for _, task, what in log.lines():
        if what == "took":
            if held.get(task):
                wrong.setdefault(task, "taken again while held")
            elif task in done:
                wrong.setdefault(task, "taken again after it was done")
            held[task] = True
        else:
            held[task] = False
            if what == "done":
                done.add(task)
    return [f"task {t[:8]} {why}" for t, why in sorted(wrong.items())]


def raised_and_cleared(w: World, code: str, raised_from: int, cleared_from: int) -> list[str]:
    """`code` raised on CONDUIT-01 and cleared since the marks; what was missing."""
    if not any(who == C1 and c == code for _, who, c, _ in w.raised[raised_from:]):
        return [f"{code} never raised on {C1}"]
    if not any(who == C1 and c == code for _, who, c in w.cleared[cleared_from:]):
        return [f"{code} never cleared on {C1}"]
    return []


def link_drops(robot_id: str, since: float) -> list[tuple[float, float, str, str]]:
    """The fleet's link drops for the robot from wall-clock `since` on, from its dev
    ledger: (start, length s, medium, access point), oldest first."""
    query = ("SELECT extract(epoch FROM started_at), duration_ms, coalesce(medium, ''), "
             "coalesce(attach_id, '') FROM ledger.link_drops "
             f"WHERE robot_id = '{uuid.UUID(robot_id)}' AND started_at >= to_timestamp({since}) "
             "ORDER BY started_at")
    out = subprocess.run(
        ["docker", "exec", LEDGER_CONTAINER, "psql", "-U", "probe", "-d", LEDGER_DB, "-tAF|", "-c", query],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=True)
    drops = []
    for line in out.stdout.splitlines():
        if line.strip():
            start, ms, medium, attach = line.split("|")
            drops.append((float(start), int(ms) / 1000, medium, attach))
    return drops


def drops_recorded(w: World, link: Link, since: float) -> list[str]:
    """Each fade the fleet must have heard as a drop is recorded once with the link
    the robot last reported before it, and no other drop is recorded.

    A fade shorter than `DROP_HEARD_S` may still leave a drop, when the reports
    either side of it fall far enough apart, so it may have one or none; a
    second by it, or a drop by no fade at all, is a failure. A drop a short
    fade left is held to the same link as any other.
    """
    drops = link_drops(w.robot_id(C1), since)
    failures = []
    used: set[int] = set()
    for start, length, faded_on in link.fades:
        when = time.strftime('%H:%M:%S', time.localtime(start))
        match = [i for i, d in enumerate(drops)
                 if i not in used and abs(d[0] - start) <= DROP_START_SLACK_S]
        used.update(match)
        heard = length >= DROP_HEARD_S
        if len(match) > 1 or (heard and not match):
            failures.append(f"a {length:.1f} s fade at {when} is {len(match)} link drop(s)")
            continue
        if not match:
            continue
        _, recorded, medium, attach = drops[match[0]]
        if heard and not length - DROP_LENGTH_SLACK_S <= recorded <= length + DROP_LENGTH_SLACK_S:
            failures.append(f"a {length:.1f} s fade recorded as {recorded:.1f} s")
        expected = (faded_on,) if faded_on else (AP_WEST, AP_EAST)
        if medium != "wifi" or attach not in expected:
            failures.append(f"a drop recorded with link {medium or 'none'} on {attach or 'none'}, "
                            f"the robot last on {faded_on or 'an unknown access point'}")
    for i, (start, recorded, _, _) in enumerate(drops):
        if i not in used:
            failures.append(f"a {recorded:.1f} s link drop at "
                            f"{time.strftime('%H:%M:%S', time.localtime(start))} matches no fade")
    w.say(f"{C1}: {len(drops)} link drop(s) recorded for {len(link.fades)} fade(s)")
    if other := link_drops(w.robot_id(C2), since):
        failures.append(f"{C2}, never faded, has {len(other)} link drop(s): {other}")
    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--timeout", type=float, default=300, help="for each scene's orders, s")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    since = time.time()
    bearer = token()
    left = http("GET", f"{FLEET_HTTP}/missions/held", bearer) or []
    if left:
        sys.exit(f"FAIL: {len(left)} mission(s) held from before: settle them first")
    offline_s = float(http("GET", f"{FLEET_HTTP}/config/comms", bearer)["offline_after_secs"])
    stall_s = float(http("GET", f"{FLEET_HTTP}/config/drive-stall", bearer)["timeout_s"])
    # Past both the robot's keep-alive and the fleet's offline threshold.
    long_fade_s = 2 * offline_s + 5
    # A robot held up is first alarmed when its comms or its drive stall time out.
    w = World(still_s=max(offline_s, stall_s) + 5)
    log = RobotLog()
    link = Link(w)
    touched_before = len(collisions(bearer))
    payload = declared_payload()

    def ready() -> bool:
        return (all(s in w.robot for s in (C1, C2))
                and not any(w.robot[s].get("current_task") for s in (C1, C2)))

    deadline = time.monotonic() + 30
    while time.monotonic() < deadline and not ready():
        w.pump()
        time.sleep(0.5)
    if not ready():
        busy = {s: w.robot.get(s, {}).get("current_task") for s in (C1, C2)}
        sys.exit(f"FAIL: the robots do not stand idle ({busy}): "
                 "seed -WorkDone stay and start the stack with -ResetLedger")
    for s in (C1, C2):
        link_now = w.robot[s].get("link") or {}
        if link_now.get("signal_dbm") is None or link_now.get("attach_id") != AP_WEST:
            sys.exit(f"FAIL: {s} reports no link off the dev field's west point ({link_now or 'none'}): "
                     "start the stack with -Signal deploy/robot-sim/signal-dev.toml")
        w.say(f"{s} link {link_now['medium']} {link_now['signal_dbm']} dBm on {link_now['attach_id']}")
    w.say(f"offline threshold {offline_s:.0f} s; a long fade {long_fade_s:.0f} s; carrying {payload}")
    away = home(w, args.timeout)
    if away:
        sys.exit(f"FAIL: {'; '.join(away)}: the scenes start from the wait nodes W1 and W2")
    results: list[tuple[str, list[str]]] = []

    def scene(name: str, failures: list[str]) -> None:
        if link.faded():
            link.back()
            failures.append("the link was still faded at the scene's end")
        failures += took_twice(log)
        results.append((name, failures))
        w.say(f"scene {name}: {'PASS' if not failures else 'FAIL ' + '; '.join(failures)}")

    def long_fade_over() -> None:
        if link.faded_for() >= long_fade_s:
            link.back()

    def back_home() -> list[str]:
        """Lets a fade still on run out, then sends the robots home."""
        while link.faded():
            hold(w, 0.5)
            long_fade_over()
        return home(w, args.timeout)

    # 1 moving: CONDUIT-01 fades on its way to the hub, its order is cancelled
    # unheard, and CONDUIT-02 is sent through the hub.
    log.mark()
    raised_from, cleared_from = len(w.raised), len(w.cleared)
    attached_from = len(w.attached[C2])
    first = move(w, C1, "C1B")
    state = {"second": None, "on_hub": []}

    def on_the_way() -> None:
        r = w.robot.get(C1) or {}
        if state["second"] is None and r and w.near(C1, "CH") <= FADE_FROM_HUB_M:
            link.fade()
            cancel(w, first)
            state["second"] = move(w, C2, "C3B")
        if link.faded() and w.near(C2, "CH") < ON_HUB_M:
            state["on_hub"].append(w.now())
        long_fade_over()

    ends = settle(w, {"first": first}, args.timeout, on_the_way)
    f = []
    if state["second"] is None:
        f.append(f"{C1} never neared the hub to fade on: first order {ends['first']}")
    else:
        if ends["first"] != "ORDER_CANCELLED":
            f.append(f"the cancelled order ended {ends['first']}")
        ends = settle(w, {"second": state["second"]}, args.timeout, on_the_way)
        if ends["second"] != "ORDER_COMPLETED":
            f.append(f"{C2}'s order ended {ends['second']}")
        if state["on_hub"]:
            f.append(f"{C2} on the hub at {state['on_hub'][0]:.1f} s while {C1} was unheard")
        hold(w, 5)
        f += raised_and_cleared(w, LINK_LOST, raised_from, cleared_from)
        f += raised_and_cleared(w, COMMS_LOST, raised_from, cleared_from)
        if AP_EAST not in w.attached[C2][attached_from:]:
            f.append(f"{C2}'s link never reached the fleet on the east point: {w.attached[C2]}")
    f += back_home()
    scene("1 moving", f)

    # 2 dispatch: CONDUIT-01 fades as cell 1's order comes in.
    log.mark()
    raised_from, cleared_from = len(w.raised), len(w.cleared)
    tasks_before = {s: set(t) for s, t in w.tasks.items()}
    link.fade()
    order = carry(w, CELLS[C1], payload)
    ends = settle(w, {"order": order}, args.timeout, long_fade_over)
    f = [] if ends["order"] == "ORDER_COMPLETED" else [f"cell 1's order ended {ends['order']}"]
    gave = {s: w.tasks[s] - tasks_before.get(s, set()) for s in (C1, C2)}
    if gave[C2] and not gave[C1]:
        f.append(f"the fleet gave cell 1's order to {C2} first: the scene tested no held dispatch")
    elif gave[C2]:
        f.append(f"{C2} took {sorted(t[:8] for t in gave[C2])} while cell 1's order was held for {C1}")
    hold(w, 5)
    f += raised_and_cleared(w, COMMS_LOST, raised_from, cleared_from)
    f += back_home()
    scene("2 dispatch", f)

    # 3 working: CONDUIT-01 fades while it stands at its pick port.
    log.mark()
    raised_from, cleared_from = len(w.raised), len(w.cleared)
    orders = {s: carry(w, CELLS[s], payload) for s in (C1, C2)}
    state = {"faded": False, "other": False}

    def at_the_port() -> None:
        r = w.robot.get(C1) or {}
        if not state["faded"] and w.at(C1, "N2") and abs(r.get("velocity", 1)) < 0.02:
            link.fade()
            state["faded"] = True
        state["other"] = state["other"] or w.at(C2, "N2")
        long_fade_over()

    ends = settle(w, orders, args.timeout, at_the_port)
    f = [f"{s}'s order ended {e}" for s, e in ends.items() if e != "ORDER_COMPLETED"]
    if not state["faded"]:
        f.append(f"{C1} never stood at its pick port to fade on"
                 + (f": {C2} carried cell 1's order" if state["other"] else ""))
    else:
        hold(w, 5)
        f += raised_and_cleared(w, LINK_LOST, raised_from, cleared_from)
    f += back_home()
    scene("3 working", f)

    # 4 on and off: fades of 2, 4 and 8 s and one past the offline threshold,
    # 3 s apart, from when CONDUIT-01 first moves.
    log.mark()
    raised_from, cleared_from = len(w.raised), len(w.cleared)
    orders = {s: carry(w, CELLS[s], payload) for s in (C1, C2)}
    plan = [2.0, 4.0, 8.0, long_fade_s]
    state = {"next_at": None, "left": list(plan)}

    def on_and_off() -> None:
        r = w.robot.get(C1) or {}
        if state["next_at"] is None:
            if not w.at(C1, "W2") or abs(r.get("velocity", 0)) > 0.05:
                state["next_at"] = w.now()
            return
        if link.faded():
            if link.faded_for() >= state["left"][0]:
                link.back()
                state["left"].pop(0)
                state["next_at"] = w.now() + 3
        elif state["left"] and w.now() >= state["next_at"]:
            link.fade()

    ends = settle(w, orders, args.timeout, on_and_off)
    f = [f"{s}'s order ended {e}" for s, e in ends.items() if e != "ORDER_COMPLETED"]
    if state["left"]:
        f.append(f"{len(plan) - len(state['left'])} of {len(plan)} fades ran before the orders ended")
    hold(w, 5)
    f += raised_and_cleared(w, COMMS_LOST, raised_from, cleared_from)
    f += back_home()
    scene("4 on and off", f)

    # 5 back: a long fade while CONDUIT-01 stands idle, and cell 1's order as
    # the link is back.
    log.mark()
    raised_from, cleared_from = len(w.raised), len(w.cleared)
    settling_s = offline_s / 2
    link.fade()
    while link.faded():
        hold(w, 0.5)
        long_fade_over()
    back_at = w.now()
    order = carry(w, CELLS[C1], payload)
    hold(w, settling_s + 2)
    ends = settle(w, {"order": order}, args.timeout)
    f = [] if ends["order"] == "ORDER_COMPLETED" else [f"cell 1's order ended {ends['order']}"]
    early = [(task, t) for (who, task), t in w.task_seen.items()
             if who == C1 and back_at <= t < back_at + settling_s]
    if early:
        f.append(f"{C1} took task {early[0][0][:8]} {early[0][1] - back_at:.1f} s after it was heard again")
    f += raised_and_cleared(w, COMMS_LOST, raised_from, cleared_from)
    cleared = [t for t, who, c in w.cleared[cleared_from:] if who == C1 and c == COMMS_LOST]
    raised = [t for t, who, c, _ in w.raised[raised_from:] if who == C1 and c == COMMS_LOST and t > back_at]
    # Frames come each tick: a clear due half the threshold on may show up to a second early.
    if cleared and cleared[0] < back_at + settling_s - 1.0:
        f.append(f"{COMMS_LOST} cleared {cleared[0] - back_at:.1f} s after {C1} was heard again")
    if raised:
        f.append(f"{COMMS_LOST} raised again {raised[0] - back_at:.1f} s after {C1} was heard again")
    f += back_home()
    scene("5 back", f)

    print()
    touched = collisions(token())[touched_before:]
    for c in touched:
        print(f"         collision {c}")
    protective = [(round(t), who, code) for t, who, code, _ in w.raised if code in PROTECTIVE]
    across = []
    if touched:
        across.append(f"{len(touched)} collision(s)")
    if protective:
        across.append(f"stopped on a protective field: {protective}")
    if w.unexplained:
        across.append(f"stood with no alarm: {[(round(t), s, round(d)) for t, s, d in w.unexplained]}")
    across += drops_recorded(w, link, since)
    results.append(("across the scenes", across))
    for name, failures in results:
        print(f"| {name} | {'PASS' if not failures else 'FAIL'} | {'; '.join(failures)} |")
    bad = sum(1 for _, failures in results if failures)
    print("PASS" if not bad else f"{bad} check(s) failed")
    return 0 if not bad else 1


if __name__ == "__main__":
    sys.exit(main())
