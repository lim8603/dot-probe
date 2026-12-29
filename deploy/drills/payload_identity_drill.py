"""Which payload a robot took on, and a transfer that failed under way, through the real
Solution, fleet and robot-sim (ADR-115, ADR-035).

CONDUIT-01 is the fork with a label reader and works the rack's two levels; CONDUIT-02 the
conveyor robot of cell 2. An order names its payload by `payload_id`; the simulated reader
reads a payload as the port it came from, unless a cause has it read another or nothing.

Seed once, then start the stack (again) and run the scenes:

  powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol \
      -RobotModels scan-fork.toml,scan-conveyor.toml
  powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw \
      -ChargeDrill -SecondWaitNode -ScanDrill -WorkDone stay
  python deploy/drills/payload_identity_drill.py match other redirect unread unread-other restart

  match         the payload the order names: carried and completed
  other         another payload: the robot waits with it at a wait node; the upstream says once
                where it goes and it goes there, and the order fails as PAYLOAD_MISMATCH
  redirect      the same, sent on by a person
  unread        nothing read: a person enters the id the order names and it goes on
  unread-other  a person enters another id: it is another payload from then on
  restart       another payload, with the fleet alone started again while it is held
  spaced        the payload the order names, its id sent with blanks on either side: it is that
                payload, carried and completed
  nul           an order with a NUL in its own id or in a place is refused as such by the order
                service, and one with it in a place by the console's door, not as by a ledger that
                is not ready; the ledger holds nothing of them, and the next order is carried and
                completed

Transfers that fail, on the fork at the conveyors of its cell (--robot CONDUIT-02 for the
conveyor robot). The ports are told how to behave as the scene goes, and a person's hands on
the payload are robot-sim's (`/world/ports/{port}/scenario`, `/robots/{id}/move_payload`):

  midway            stuck halfway: told it is between, the robot finishes the pick from
                    there, and the drop the same way
  midway-unsaid     the same, resumed with no word of where the payload is: the robot refuses
                    to leave the dock, the mission is held again, and told it is between the
                    robot finishes the pick from there
  said-again        told a payload stuck in the pick is on the robot, it does not come out of
                    the dock; told it is at the port after all, the pick goes out once more
  said-wrong        told it is at the port while the robot still reads it aboard: the robot
                    refuses the pick, the mission is held again, and told it is on the robot
                    it goes on
  said-wrong-end    the same, and a person settles the order instead
  drop-robot        the drop is stuck, and people put the payload back on the robot
  drop-equipment    the same, and they put it on the port
  failed-robot      the equipment fails once it handed the payload over: it is on the robot
  failed-equipment  the same, and people put the payload back on the port

Where each unit of drill-tote is and how often it was used, kept by itself (ADR-115), and work
a person ends, on the robot of --robot (one with a label reader):

  instances         carried once, a registered unit is at the port it was put down at with one use
                    more; for another payload read, that one is, and the one the order named is
                    nowhere known only where it was last known at the port of the pick
  instances-restart the fleet started again right after the payload was put down: it counts once
  hold              a person holds work whose loaded robot stands between two tasks, and settles
                    it; one whose robot is at the work is not held
  near-dock         after `hold`, whose robot is stopped on its way out of the dock: work at the same
                    dock has it back out to the entry node and come in again
  near-dock-drop    an emergency stop as the robot drives in to put its payload down: let on, it
                    backs out to the entry node with the payload, comes in again and puts it down
  drop-wrong        a drop stopped, told it is at the port while the robot has it aboard: the order
                    does not end so, and told the truth the drop goes once more
  drop-wrong-away   the same for an order that drives on after the drop: its payload is at the port of
                    the drop, not where the robot drove
  withdrawn-away    an order that sends the robot to a wait node first, withdrawn on the drive from
                    there to the pick: it is taken, and the payload is at the port of the pick. A wait
                    node has to be free, with the robot not at it
  silent-hold       the robot falls silent with the payload aboard and stops where it is: a person is
                    offered to have the work held, holds it and settles it with nothing heard of the
                    robot. Heard again, the robot takes the next order
  id-in-dock        the id entered for a payload that hangs in the dock: the robot refuses to come
                    out, the mission is held again, and finished from between

Every scene prints what the held row, the alarms, the upstream's stream and the ledger said.
The drill neither starts nor stops the stack, but `restart` starts the fleet again. Exit 0 = every expectation held.
"""

import argparse
import json
import math
import subprocess
import sys
import time
import urllib.error
import uuid

from drill_common import psql, solution_sql
from drive_limits_drill import FLEET_HTTP, SOLUTION, http, token
from order_upstream import Upstream
from pio_step_drill import Stream, held_for
from robot_sim_orders import ENDED, REPO, grpc, stack

ROBOT_SIM = "http://127.0.0.1:21111"
ROBOT_LOG = REPO / "storages" / "local-stack" / "robot-sim.log"
FORK, CONVEYOR = "CONDUIT-01", "CONDUIT-02"
RACK, UPPER = "pl-5-A1", "pl-5-A1-L2"
IN, OUT = "pl-3-A1", "pl-4-A1"
WORKS = {FORK: ("pl-1-A1", "pl-2-A1"), CONVEYOR: (IN, OUT)}  # the conveyors of each robot's cell
DOCKS = {FORK: (18.0, 30.0), CONVEYOR: (18.0, 10.0)}  # the dock each picks in
DROP_DOCKS = {FORK: (10.0, 30.0), CONVEYOR: (10.0, 10.0)}  # the dock each puts down in
ENTRY_M = 4.0  # from a dock to its entry node
OTHER = "OTHER-7"
TRANSFERS = FORK  # the robot whose transfers fail (--robot)
INSTALL = ""  # the fleet install the stack was started with (--sw-instance)
WAIT_NODES = {"W1": (3.0, 20.0), "W2": (3.0, 23.0)}


class Stopped(Exception):
    """A scene cannot go on: what it rests on did not happen."""


class World:
    """The fleet's frames, the upstream's stream and the causes on the robots."""

    def __init__(self):
        self.began = time.monotonic()
        self.stream, self.upstream = Stream(), Upstream()
        self.upstream.start()
        self.robots: dict[str, dict] = {}
        self.alarms: list[dict] = []
        self.missions: list[dict] = []
        self.raised: dict[str, float] = {}
        self.failed: list[str] = []
        self.pump()

    def say(self, what: str) -> None:
        print(f"  [{time.monotonic() - self.began:6.1f}] {what}", flush=True)

    def check(self, what: str, ok: bool, saw="") -> None:
        self.say(f"{'ok  ' if ok else 'FAIL'} {what}" + (f": {saw}" if saw != "" else ""))
        if not ok:
            self.failed.append(what)

    def pump(self) -> None:
        for frame in self.stream.frames():
            if "robots" not in frame:
                continue
            for robot in frame["robots"]:
                self.robots[robot["serial_number"]] = robot
            self.missions = frame.get("missions") or []
            self.alarms = frame.get("alarms") or []
            for alarm in self.alarms:
                key = f"{alarm.get('source') or 'fleet'} {alarm.get('code')}"
                self.raised.setdefault(key, time.monotonic())

    def need(self, what: str, ok: bool, saw="") -> None:
        """As `check`, for what the rest of the scene rests on."""
        self.check(what, ok, saw)
        if not ok:
            raise Stopped(what)

    def wait(self, what: str, done, within: float):
        deadline = time.monotonic() + within
        while time.monotonic() < deadline:
            self.pump()
            if found := done():
                return found
            time.sleep(0.3)
        self.check(f"{what} within {within:.0f} s", False)
        return None

    def codes(self, serial: str | None = None) -> set[str]:
        ours = self.robots.get(serial or "", {}).get("robot_id")
        return {a["code"] for a in self.alarms if serial is None or a.get("source") == ours}

    def cause(self, serial: str, name: str, body: dict | None) -> None:
        robot = self.robots[serial]["robot_id"]
        http("DELETE" if body is None else "PUT", f"{ROBOT_SIM}/robots/{robot}/causes/{name}", token(), body)
        self.say(f"{serial}: {name} {'taken away' if body is None else body}")

    def port(self, port: str, scenario: str | None) -> None:
        """Has the equipment of `port` behave as `scenario` says, or as it should again."""
        body = None if scenario is None else {"scenario": scenario}
        http("DELETE" if body is None else "PUT", f"{ROBOT_SIM}/world/ports/{port}/scenario", token(), body)
        self.say(f"{port}: {scenario or 'mended'}")

    def moves_payload(self, to: str) -> None:
        """A person moves the payload by hand to the `robot`, the `port` or `away`."""
        robot = self.robots[TRANSFERS]["robot_id"]
        http("POST", f"{ROBOT_SIM}/robots/{robot}/move_payload", token(), {"to": to})
        self.say(f"people move the payload: {to}")

    def reset(self, serial: str) -> None:
        http("POST", f"{ROBOT_SIM}/robots/{self.robots[serial]['robot_id']}/reset", token())
        self.say(f"{serial}: reset pressed")

    # --- orders ---------------------------------------------------------------------

    def order(self, serial: str, pick: str, drop: str, payload_id: str | None, then: str | None = None,
              first: str | None = None) -> str:
        body = {
            "order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
            "robot": serial,
            "source_zone_id": pick, "dest_zone_id": drop, "payload_type": "drill-tote",
            "steps": [{"kind": "STEP_PICK", "target": pick}, {"kind": "STEP_DROP", "target": drop}],
        }
        if then:
            body["steps"].append({"kind": "STEP_MOVE", "target": then})
        if first:
            body["steps"].insert(0, {"kind": "STEP_MOVE", "target": first})
        if payload_id:
            body["payload_id"] = payload_id
        answer = grpc("SubmitOrder", body)
        if not answer.get("success"):
            sys.exit(f"FAIL: the order was refused: {answer}")
        self.say(f"{serial} {pick} -> {drop} payload_id={payload_id}: order {answer['orderId']}")
        return answer["orderId"]

    def status(self, order: str) -> dict:
        return grpc("GetOrderStatus", {"order_id": order})

    def ended(self, order: str, within: float) -> dict:
        def over():
            state = self.status(order).get("state")
            return state if state in ENDED else self.held(order) and "HELD"
        time.sleep(2)
        found = self.wait("the order ended", over, within)
        if found == "HELD":
            self.is_held(order, 5)
            self.pump()
            self.check("the order ended, not held", False, sorted(self.codes()))
        status = self.status(order)
        place = status.get("payloadLocation")
        self.say(f"order {status.get('state')} reason={status.get('endReason')} place={place} identity={status.get('payloadIdentity')}")
        return status if found else {**status, "state": "OPEN"}

    def held(self, order: str) -> dict | None:
        rows = http("GET", f"{FLEET_HTTP}/missions/held", token())
        return held_for(rows if isinstance(rows, list) else rows.get("items", []), order)

    def is_held(self, order: str, within: float = 90) -> dict:
        row = self.wait("the mission is held", lambda: self.held(order), within) or {}
        keys = ("cause", "judgement", "evidence", "outcome", "place", "stopped_in", "refused_reason", "waits_for",
                "can_resume", "can_redirect", "can_finish_midway", "payload_identity")
        self.say("held: " + json.dumps({k: row.get(k) for k in keys}))
        return row

    def act(self, row: dict, what: str, body: dict | None) -> tuple[int, dict]:
        url = f"{FLEET_HTTP}/missions/{row['mission_id']}/{what}"
        try:
            code, answer = 200, http("POST", url, token(), body)
        except urllib.error.HTTPError as e:
            code, answer = e.code, json.loads(e.read() or b"{}")
        self.say(f"POST {what} {body}: {code} {json.dumps(answer)[:200]}")
        return code, answer

    def told(self, order: str) -> list[dict]:
        ours = self.status(order)
        ids = {order, ours.get("externalId"), ours.get("orderId")}
        return [s for s in self.upstream.statuses if ids & {s.get("externalId"), s.get("orderId")}]

    def ledger(self, order: str) -> list[str]:
        order = self.status(order)["orderId"]
        query = f"SELECT kind || coalesce(' ' || nullif(actor_role, ''), '') FROM ledger.order_events WHERE order_id = '{order}' ORDER BY seq"
        kinds = [line for line in psql("probe-timescale", "probe_fleet", query).splitlines() if line]
        self.say("ledger: " + " · ".join(kinds))
        return kinds

    def in_dock(self, serial: str) -> bool:
        """Whether the robot stands in the dock it picks in."""
        (x, y), robot = DOCKS[serial], self.robots[serial]
        return abs(robot["x"] - x) < 0.2 and abs(robot["y"] - y) < 0.2

    def closes(self, order: str) -> None:
        """What the upstream and the ledger have of `order`."""
        time.sleep(1)
        told = [(s.get("state", "ORDER_RECEIVED"), (s.get("payloadIdentity") or {}).get("state")) for s in self.told(order)]
        self.say(f"upstream: {told}")
        self.ledger(order)

    def waits_at(self, serial: str) -> None:
        def there():
            r = self.robots[serial]
            return next((n for n, (x, y) in WAIT_NODES.items()
                         if abs(r["x"] - x) < 0.2 and abs(r["y"] - y) < 0.2 and not r["velocity"]), None)
        node = self.wait(f"{serial} stands at a wait node", there, 90)
        self.check(f"{serial} waits at a wait node with the payload", bool(node) and self.robots[serial]["carrying"] == "present", node)


def identity(status: dict) -> str | None:
    return (status.get("payloadIdentity") or {}).get("state")


def match(w: World) -> None:
    order = w.order(FORK, RACK, UPPER, NAMED)
    end = w.ended(order, 180)
    w.check("completed", end.get("state") == "ORDER_COMPLETED", end.get("state"))
    w.check("the payload read is the one named", identity(end) == "PAYLOAD_IDENTITY_MATCH", end.get("payloadIdentity"))
    w.closes(order)


def spaced(w: World) -> None:
    order = w.order(FORK, RACK, UPPER, f"  {NAMED} ")
    end = w.ended(order, 240)
    w.check("completed", end.get("state") == "ORDER_COMPLETED", end.get("state"))
    w.check("read as the payload it names", identity(end) == "PAYLOAD_IDENTITY_MATCH", identity(end))
    w.closes(order)


def refused_by_service(body: dict) -> str:
    """How the order service refuses the order `body`: its code and words, empty where it takes it."""
    try:
        answer = grpc("SubmitOrder", body)
    except subprocess.CalledProcessError as e:
        return " ".join((e.stderr or "").split())
    return "" if answer.get("success") else f"answered {answer}"


def refused_by_console(body: dict) -> str:
    """The same of the door the console sends an order by."""
    try:
        http("POST", f"{FLEET_HTTP}/orders", token(), body)
    except urllib.error.HTTPError as e:
        return f"{e.code} {e.read().decode('utf-8', 'replace')}"
    return ""


def judge_refused(said: str, code: str) -> list[str]:
    """What failed of the refusal `said` of an order with a NUL, which is to carry `code`."""
    if not said:
        return ["the order was taken"]
    return [f"it says no {word}: {said[:200]}" for word in (code, "NUL") if word not in said]


def orders_kept() -> int:
    return int(psql("probe-timescale", "probe_fleet", "SELECT count(*) FROM ledger.orders") or -1)


def nul(w: World) -> None:
    kept = orders_kept()
    order = {"order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())}, "robot": FORK,
             "source_zone_id": RACK, "dest_zone_id": UPPER, "payload_type": "drill-tote"}
    named = order | {"envelope": {"message_id": str(uuid.uuid4()), "correlation_id": "NUL\0-1"}}
    asked = {"kind": "transport", "origin": RACK, "destination": f"{UPPER}\0", "payload_type": "drill-tote",
             "robot": FORK}
    for what, said, code in (
            ("the order service refuses one in its id", refused_by_service(named), "InvalidArgument"),
            ("the order service refuses one in a place", refused_by_service(order | {"dest_zone_id": f"{UPPER}\0"}),
             "InvalidArgument"),
            ("the console's door refuses one in a place", refused_by_console(asked), "400")):
        failed = judge_refused(said, code)
        w.check(what, not failed, "; ".join(failed) or said[:160])
    w.check("the ledger holds nothing of them", orders_kept() == kept >= 0, (kept, orders_kept()))
    match(w)


def mismatched(w: World) -> tuple[str, dict]:
    w.cause(FORK, "scan_other_id", {"id": OTHER})
    order = w.order(FORK, RACK, UPPER, NAMED)
    row = w.is_held(order)
    w.cause(FORK, "scan_other_id", None)
    w.check("held for another payload", row.get("cause") == "payload_mismatch", row.get("cause"))
    w.waits_at(FORK)
    w.check("alarm order_payload_id_mismatch", "order_payload_id_mismatch" in w.codes(), sorted(w.codes()))
    return order, w.is_held(order, 5)


def fails_as_mismatch(w: World, order: str) -> None:
    end = w.ended(order, 180)
    w.check("failed as another payload",
            (end.get("state"), end.get("endReason")) == ("ORDER_FAILED", "END_REASON_PAYLOAD_MISMATCH"),
            (end.get("state"), end.get("endReason")))
    w.wait("the alarm is gone", lambda: "order_payload_id_mismatch" not in w.codes(), 20)
    w.closes(order)


def other(w: World) -> None:
    order, row = mismatched(w)
    code, _ = w.act(row, "resume", None)
    w.check("a plain resume is refused", code == 409, code)
    answer = grpc("ChangeOrderDestination", {"envelope": {"message_id": str(uuid.uuid4())},
                                             "external_id": w.status(order).get("externalId") or order,
                                             "destination": RACK})
    w.check("the upstream's new destination is taken", answer.get("accepted") is True, answer)
    fails_as_mismatch(w, order)


def redirect(w: World) -> None:
    order, row = mismatched(w)
    code, _ = w.act(row, "redirect", {"place": UPPER})
    w.check("a person sends it on", code == 200, code)
    fails_as_mismatch(w, order)


def not_read(w: World) -> tuple[str, dict]:
    w.cause(FORK, "scan_unreadable", {})
    order = w.order(FORK, RACK, UPPER, NAMED)
    row = w.is_held(order)
    w.cause(FORK, "scan_unreadable", None)
    w.check("held as not read", row.get("cause") == "payload_unread", row.get("cause"))
    w.waits_at(FORK)
    w.check("alarm order_payload_id_unread", "order_payload_id_unread" in w.codes(), sorted(w.codes()))
    return order, row


def unread(w: World) -> None:
    order, row = not_read(w)
    code, _ = w.act(row, "payload-id", {"payload_id": NAMED})
    w.check("the id is taken", code == 200, code)
    end = w.ended(order, 180)
    w.check("completed", end.get("state") == "ORDER_COMPLETED", end.get("state"))
    w.check("as a person said", identity(end) == "PAYLOAD_IDENTITY_PERSON_CONFIRMED", identity(end))
    w.closes(order)


def unread_other(w: World) -> None:
    order, row = not_read(w)
    code, _ = w.act(row, "payload-id", {"payload_id": OTHER})
    w.check("the id is taken", code == 200, code)
    row = w.wait("held for another payload", lambda: (r := w.held(order)) and r["cause"] == "payload_mismatch" and r, 20) or row
    w.check("alarm order_payload_id_mismatch",
            bool(w.wait("the alarm", lambda: "order_payload_id_mismatch" in w.codes(), 10)))
    w.act(row, "redirect", {"place": UPPER})
    fails_as_mismatch(w, order)


def restart(w: World) -> None:
    order, before = mismatched(w)
    restart_fleet(w)

    def again():
        try:
            return w.held(order)
        except (OSError, ValueError):
            return None
    row = w.wait("held again after the restart", again, 60) or {}
    same = ("mission_id", "cause", "judgement", "outcome", "place", "payload_identity", "can_redirect")
    changed = {k: (before.get(k), row.get(k)) for k in same if before.get(k) != row.get(k)}
    w.check("the held row is as before", not changed, changed)
    w.check("the alarm is back", bool(w.wait("the alarm", lambda: "order_payload_id_mismatch" in w.codes(), 20)))
    time.sleep(15)
    w.pump()
    w.check("still held", w.held(order) is not None)
    w.check("still at a wait node", w.robots[FORK]["carrying"] == "present", (w.robots[FORK]["x"], w.robots[FORK]["y"]))
    code, _ = w.act(row, "redirect", {"place": UPPER})
    w.check("a person sends it on", code == 200, code)
    fails_as_mismatch(w, order)


def label(port: str) -> str:
    """What the simulated reader reads a payload taken from `port` as."""
    return f"{port.rsplit('-', 1)[0]}/{port}"


def reads(w: World, serial: str) -> bool:
    """Whether the robot has a label reader."""
    robots = http("GET", f"{ROBOT_SIM}/robots", token())
    ours = w.robots[serial]["robot_id"]
    return any(r["robot_id"] == ours and "scan_other_id" in r["accepts"] for r in robots)


def stuck(w: World, step: str = "pick", how: str = "midway", then: str | None = None) -> tuple[str, dict]:
    """An order whose `step` fails as the scenario `how` says, once the robot is reset."""
    serial, ports = TRANSFERS, WORKS[TRANSFERS]
    for port in ports:
        w.port(port, how if port == ports[step == "drop"] else None)
    order = w.order(serial, *ports, label(ports[0]) if reads(w, serial) else None, then)
    row = w.is_held(order, 180)
    w.pump()
    w.say(f"{serial} at ({w.robots[serial]['x']:.2f}, {w.robots[serial]['y']:.2f}) alarms {sorted(w.codes(serial))}")
    w.need(f"held in the {step}", row.get("stopped_in") == step, (row.get("cause"), row.get("stopped_in")))
    w.reset(serial)
    w.wait("the robot is ready again", lambda: w.robots[serial]["fault"] == "None", 20)
    return order, w.held(order) or row


def again(w: World, order: str, row: dict, found: str | None) -> dict | None:
    """A person resets the robot and resumes the mission, saying the payload is `found`; the
    row it is held by once more, or `None` once the order ended."""
    serial = TRANSFERS
    if w.robots[serial]["fault"] != "None":
        w.reset(serial)
        w.wait("the robot is ready again", lambda: w.robots[serial]["fault"] == "None", 20)
    code, _ = w.act(row, "resume", {"payload": found} if found else None)
    w.need(f"resumed as {found or 'nothing said'}", code == 200, code)
    if found:
        # Reset before the word came, it was sent out of the dock again and stopped again.
        time.sleep(1.5)
        w.pump()
        if w.robots[serial]["fault"] != "None":
            w.reset(serial)

    def over():
        # The row it had stands until the fleet has the robot go on.
        now = w.held(order)
        return w.status(order).get("state") in ENDED or now and now["since_ms"] != row["since_ms"]
    w.wait("it ends or is held once more", over, 150)
    now = w.held(order)
    if now:
        now = w.is_held(order, 5)
        w.pump()
        w.say(f"{serial} at ({w.robots[serial]['x']:.2f}, {w.robots[serial]['y']:.2f}) alarms {sorted(w.codes(serial))}")
    return now


def completes(w: World, order: str) -> None:
    end = w.ended(order, 150)
    w.check("completed", end.get("state") == "ORDER_COMPLETED", end.get("state"))
    w.closes(order)


def told_place(w: World, order: str, kind: str, target: str) -> None:
    """The last status the upstream had of `order` says its payload is at `target`."""
    told = w.told(order)
    place = (told[-1].get("payloadLocation") or {}) if told else {}
    w.check(f"the upstream is told the payload is at {target}",
            (place.get("kind"), place.get("target")) == (kind, target), place)


def midway_unsaid(w: World) -> None:
    order, row = stuck(w)
    row = again(w, order, row, None) or {}
    w.need("it stays in the dock, held again", row.get("stopped_in") == "pick" and w.in_dock(TRANSFERS),
           (row.get("stopped_in"), row.get("refused_reason")))
    goes_on(w, order, row, None, "between")


def midway(w: World) -> None:
    order, row = stuck(w)
    w.port(WORKS[TRANSFERS][1], "midway")
    row = again(w, order, row, "between") or {}
    w.check("the pick is finished from midway, and the drop is stuck", row.get("stopped_in") == "drop", row.get("stopped_in"))
    if again(w, order, row, "between"):
        w.check("the drop is finished from midway", False)
    completes(w, order)


def goes_on(w: World, order: str, row: dict, moved: str | None, found: str) -> None:
    """The port is mended, people move the payload (or leave it), say where it is, and the
    order goes on to its end."""
    w.port(WORKS[TRANSFERS][row["stopped_in"] == "drop"], None)
    if moved:
        w.moves_payload(moved)
    now = again(w, order, row, found)
    if now and now.get("cause") == "payload_unread":
        # The pick failed before the reader was asked: a person reads the label.
        code, _ = w.act(now, "payload-id", {"payload_id": now["payload_identity"]["expected"]})
        w.need("the id a person entered is taken", code == 200, code)
        now = None
    w.check("held no more", now is None)
    completes(w, order)


def not_aboard_after_all(w: World) -> tuple[str, dict]:
    """A pick stuck midway, told to be aboard: the robot does not come out of the dock."""
    order, row = stuck(w)
    row = again(w, order, row, "on_robot") or {}
    w.need("it did not come out of the dock, and is held in the pick again",
           row.get("stopped_in") == "pick" and w.in_dock(TRANSFERS), row.get("stopped_in"))
    return order, row


def said_again(w: World) -> None:
    order, row = not_aboard_after_all(w)
    goes_on(w, order, row, "port", "at_equipment")


def refused_pick(w: World) -> tuple[str, dict]:
    """Told the payload is at the port, which the robot reads aboard: it refuses the pick."""
    order, row = not_aboard_after_all(w)
    row = again(w, order, row, "at_equipment") or {}
    w.need("the robot refuses the pick, and the mission is held again", bool(row.get("refused_reason")),
           row.get("refused_reason"))
    return order, row


def said_wrong(w: World) -> None:
    order, row = refused_pick(w)
    goes_on(w, order, row, "robot", "on_robot")


def said_wrong_end(w: World) -> None:
    order, row = refused_pick(w)
    w.port(WORKS[TRANSFERS][0], None)
    w.moves_payload("away")
    code, _ = w.act(row, "settle", {"outcome": "returned_to_origin"})
    w.check("a person settles it", code == 200, code)
    end = w.ended(order, 30)
    w.check("the order failed", end.get("state") == "ORDER_FAILED", end.get("state"))
    w.closes(order)


def failed(w: World, step: str, how: str, moved: str | None, found: str) -> None:
    order, row = stuck(w, step, how)
    goes_on(w, order, row, moved, found)


def units() -> dict[str, dict]:
    rows = http("GET", f"{SOLUTION}/api/v1/payload-instances?page=0&page_size=200", access())["items"]
    return {row["serial_number"]: row for row in rows}


def access() -> str:
    return http("POST", f"{SOLUTION}/api/v1/auth/login", body={"username": "developer", "password": "developer"})["access_token"]


def told_of(w: World, serial: str, uses: int, place: tuple) -> None:
    """The unit comes to `uses` and `place`, read from the fleet once a minute."""
    def now():
        unit = units()[serial]
        return unit["usage_count"], (unit["place_kind"], unit["place_id"])
    w.wait(f"{serial} is told of", lambda: now() == (uses, place), 100)
    w.check(f"{serial} is {place} after {uses} uses", now() == (uses, place), now())


def untold() -> int:
    """The moves of units in the fleet's ledger that Solution has yet to take."""
    return int(psql("probe-timescale", "probe_fleet", "SELECT count(*) FROM ledger.payload_moves"))


def put_down(w: World, order: str) -> int:
    """How often the unit of `order` is told to be put down, in the fleet's ledger or taken from it."""
    query = f"SELECT id FROM %s WHERE order_id = '{w.status(order)['orderId']}' AND kind = 'put_down'"
    rows = psql("probe-timescale", "probe_fleet", query % "ledger.payload_moves").split()
    return len({*rows, *solution_sql(query % "payload_moves").split()})


def drops_done(w: World, order: str) -> int:
    """How many drops of `order` its robot ended well, by the robot's own log: a payload nobody read
    is no unit whose moves are told of."""
    missions = w.status(order).get("linkedMissionIds") or []
    with ROBOT_LOG.open(encoding="utf-8", errors="replace") as log:
        lines = log.readlines()
    drops = {line.split("took task ")[1].split()[0] for line in lines
             if "(drop) of mission" in line and any(m in line for m in missions)}
    return sum(f"task {drop} done" in line for drop in drops for line in lines)


def restart_fleet(w: World) -> None:
    w.say("the fleet alone is started again")
    models = ["scan-fork.toml", "scan-fork.toml" if reads(w, CONVEYOR) else "scan-conveyor.toml"]
    stack("-RestartFleet", "-Conduit", "-Plaintext", "-NoPatrol", "-RobotModels", ",".join(models),
          *(["-SwInstanceId", INSTALL] if INSTALL else []))
    w.stream = Stream()


def instances_restart(w: World) -> None:
    serial, (pick, drop) = TRANSFERS, WORKS[TRANSFERS]
    named = label(pick)
    w.wait("what was moved before is told", lambda: untold() == 0, 150)
    uses = units()[named]["usage_count"]
    w.need("completed", w.ended(w.order(serial, pick, drop, named), 240).get("state") == "ORDER_COMPLETED")
    w.say(f"{untold()} moves are yet to be told")
    restart_fleet(w)
    told_of(w, named, uses + 1, ("port", drop))
    time.sleep(65)
    w.check("counted once", units()[named]["usage_count"] == uses + 1, units()[named]["usage_count"])


def instances(w: World) -> None:
    serial, (pick, drop) = TRANSFERS, WORKS[TRANSFERS]
    named = label(pick)
    tote = next(p for p in http("GET", f"{SOLUTION}/api/v1/payloads?page=0&page_size=200", access())["items"]
                if p["name"] == "drill-tote")
    for unit in (named, OTHER):
        if unit not in units():
            http("POST", f"{SOLUTION}/api/v1/payload-instances", access(), {"payload_id": tote["id"], "serial_number": unit})
            w.say(f"{unit} registered")
    w.wait("what was moved before is told", lambda: untold() == 0, 150)
    before = {name: unit["usage_count"] for name, unit in units().items()}
    w.need("completed", w.ended(w.order(serial, pick, drop, named), 240).get("state") == "ORDER_COMPLETED")
    told_of(w, named, before[named] + 1, ("port", drop))
    site = units()[named]["place_solution_id"]
    for round_, (kind, place) in enumerate((("port", drop), ("unknown", None)), 1):
        if kind == "unknown":
            unit = units()[named]
            http("PUT", f"{SOLUTION}/api/v1/payload-instances/{unit['id']}/tracking", access(),
                 {"place": {"kind": "port", "id": pick, "solution_id": site},
                  "seen_last_tracked_at": unit["last_tracked_at"]})
            w.say(f"a person says {named} is at {pick}")
        w.cause(serial, "scan_other_id", {"id": OTHER})
        order = w.order(serial, pick, drop, named)
        row = w.is_held(order, 240)
        w.cause(serial, "scan_other_id", None)
        w.need("held for another payload", row.get("cause") == "payload_mismatch", row.get("cause"))
        w.act(row, "redirect", {"place": drop})
        w.check("failed as another payload", w.ended(order, 240).get("endReason") == "END_REASON_PAYLOAD_MISMATCH")
        told_of(w, OTHER, before[OTHER] + round_, ("port", drop))
        told_of(w, named, before[named] + 1, (kind, place))


def hold(w: World) -> None:
    serial, (pick, drop) = TRANSFERS, WORKS[TRANSFERS]
    robot = w.robots[serial]["robot_id"]
    order = w.order(serial, pick, drop, label(pick))
    mission = {"mission_id": w.wait("planned", lambda: w.status(order).get("linkedMissionIds"), 20)[0]}
    code, _ = w.act(mission, "hold", None)
    w.check("work with nothing aboard is not held", code == 409, code)
    w.need("on its way with the payload", bool(w.wait("it", lambda: w.robots[serial]["load"]
           and w.robots[serial]["run_state"] == "Navigating" and not w.in_dock(serial), 120)))
    code, _ = w.act(mission, "hold", None)
    w.check("work its robot is at is not held", code == 409, code)
    http("POST", f"{FLEET_HTTP}/robots/{robot}/estop", token(), {})
    row = w.is_held(order, 30)
    w.need("the emergency stop holds it", row.get("cause") == "emergency_stop", row.get("cause"))
    code, _ = w.act(row, "resume", None)
    w.check("resumed with the stop still on the robot", code == 200, code)
    time.sleep(5)
    w.check("nothing holds it now", w.held(order) is None)
    code, _ = w.act(mission, "hold", None)
    w.need("a person has it held", code == 200, code)
    row = w.is_held(order, 5)
    w.moves_payload("away")
    code, _ = w.act(row, "settle", {"outcome": "returned_to_origin"})
    w.check("settled", code == 200, code)
    w.check("the order failed", w.ended(order, 30).get("state") == "ORDER_FAILED")
    http("POST", f"{FLEET_HTTP}/estop/release", token(), {})
    http("POST", f"{FLEET_HTTP}/estop/resume", token(), {})
    time.sleep(2)
    w.reset(serial)  # stopped on its way out of a dock, it waits for a person
    w.closes(order)


def near_dock(w: World) -> None:
    hold(w)
    serial, (pick, drop) = TRANSFERS, WORKS[TRANSFERS]
    x, y = DOCKS[serial]

    def off() -> float:
        robot = w.robots[serial]
        return math.dist((x, y), (robot["x"], robot["y"]))
    w.pump()
    w.need("it stands on the link out of the dock", 0.2 < off() < ENTRY_M - 0.2, f"{off():.2f} m off the dock")
    order = w.order(serial, pick, drop, label(pick) if reads(w, serial) else None)
    w.need("it backs out to the entry node", bool(w.wait("it", lambda: off() > ENTRY_M - 0.2, 40)), f"{off():.2f} m off")
    w.need("it comes in again", bool(w.wait("it", lambda: w.in_dock(serial), 60)))
    w.check("it refused no work", "fleet_dispatch_refused" not in w.codes(serial), sorted(w.codes(serial)))
    completes(w, order)
    told_place(w, order, "PAYLOAD_PLACE_DESTINATION", drop)


def near_dock_drop(w: World) -> None:
    serial, (pick, drop) = TRANSFERS, WORKS[TRANSFERS]
    robot, (x, y) = w.robots[serial]["robot_id"], DROP_DOCKS[serial]

    def off() -> float:
        return math.dist((x, y), (w.robots[serial]["x"], w.robots[serial]["y"]))
    order = w.order(serial, pick, drop, label(pick) if reads(w, serial) else None)
    w.need("it drives in with the payload",
           bool(w.wait("it", lambda: w.robots[serial]["load"] and 1 < off() < ENTRY_M - 0.6, 150)), f"{off():.2f} m off")
    http("POST", f"{FLEET_HTTP}/robots/{robot}/estop", token(), {})
    row = w.is_held(order, 30)
    w.pump()
    w.need("it stands on the link into the dock, held in the drop",
           0.2 < off() < ENTRY_M - 0.2 and row.get("stopped_in") == "drop", (f"{off():.2f} m off", row.get("stopped_in")))
    http("POST", f"{FLEET_HTTP}/estop/release", token(), {})
    http("POST", f"{FLEET_HTTP}/estop/resume", token(), {})
    time.sleep(2)
    w.reset(serial)
    w.wait("the robot is ready again", lambda: w.robots[serial]["fault"] == "None", 20)
    code, _ = w.act(w.held(order) or row, "resume", {"payload": "on_robot"})
    w.need("a person lets it on", code == 200, code)
    w.need("it backs out to the entry node", bool(w.wait("it", lambda: off() > ENTRY_M - 0.2, 60)), f"{off():.2f} m off")
    w.check("with the payload aboard", w.robots[serial]["load"])
    w.need("it comes in again", bool(w.wait("it", lambda: off() < 0.2, 60)), f"{off():.2f} m off")
    w.check("it refused no work", "fleet_dispatch_refused" not in w.codes(serial), sorted(w.codes(serial)))
    completes(w, order)
    told_place(w, order, "PAYLOAD_PLACE_DESTINATION", drop)
    count = put_down(w, order) if reads(w, serial) else drops_done(w, order)
    w.check("the unit is put down once", count == 1, count)


def drop_wrong(w: World, then: str | None = None) -> None:
    order, row = stuck(w, "drop", "midway", then)
    w.port(WORKS[TRANSFERS][1], None)
    w.moves_payload("robot")
    time.sleep(1)
    code, _ = w.act(row, "resume", {"payload": "at_equipment"})
    w.check("refused while the robot reads it aboard", code == 409, code)
    time.sleep(3)
    w.check("the unit is not told to be put down", put_down(w, order) == 0, put_down(w, order))
    if code == 200:
        time.sleep(1.5)
        w.pump()
        if w.robots[TRANSFERS]["fault"] != "None":
            w.reset(TRANSFERS)
        w.wait("it ends or is held once more", lambda: w.status(order).get("state") in ENDED
               or (now := w.held(order)) and now["since_ms"] != row["since_ms"], 90)
        row = w.held(order) and w.is_held(order, 5)
    w.need("the order goes on with the payload aboard", w.status(order).get("state") not in ENDED, w.status(order).get("state"))
    w.need("it is a person's to say", bool(row), (code, (row or {}).get("refused_reason")))
    w.check("the drop goes once more", again(w, order, row, "on_robot") is None)
    completes(w, order)
    told_place(w, order, "PAYLOAD_PLACE_DESTINATION", WORKS[TRANSFERS][1])
    w.check("the unit is put down once", put_down(w, order) == 1, put_down(w, order))


def withdrawn_away(w: World) -> None:
    serial, (pick, drop) = TRANSFERS, WORKS[TRANSFERS]

    def off(node: str, robot: dict) -> float:
        return math.dist(WAIT_NODES[node], (robot["x"], robot["y"]))
    first = next((n for n in WAIT_NODES if all(off(n, r) > 1 for r in w.robots.values())), None)
    w.need("a wait node is free", first is not None)
    order = w.order(serial, pick, drop, label(pick) if reads(w, serial) else None, first=first)
    w.need(f"it came to {first}", bool(w.wait("it", lambda: off(first, w.robots[serial]) < 0.5, 120)))
    w.need("it drives on to the pick", bool(w.wait("it", lambda: off(first, w.robots[serial]) > 1.5, 60))
           and not w.in_dock(serial) and w.robots[serial]["carrying"] != "present",
           (w.robots[serial]["x"], w.robots[serial]["y"], w.robots[serial]["carrying"]))
    answer = grpc("CancelOrder", {"envelope": {"message_id": str(uuid.uuid4())}, "external_id": order})
    w.say(f"withdrawn: {answer}")
    w.check("the order is withdrawn", w.ended(order, 60).get("state") == "ORDER_CANCELLED")
    w.closes(order)
    w.check("no withdrawal is refused", not any(s.get("cancelRefusal") for s in w.told(order)))
    told_place(w, order, "PAYLOAD_PLACE_ORIGIN", pick)


def silent_hold(w: World) -> None:
    serial, (pick, drop) = TRANSFERS, WORKS[TRANSFERS]
    named = label(pick) if reads(w, serial) else None
    order = w.order(serial, pick, drop, named)
    mission = w.wait("planned", lambda: w.status(order).get("linkedMissionIds"), 20)[0]
    w.need("on its way with the payload", bool(w.wait("it", lambda: w.robots[serial]["load"]
           and w.robots[serial]["run_state"] == "Navigating" and not w.in_dock(serial), 120)))
    w.cause(serial, "fleet_link_lost", {"mode": "silent"})
    w.cause(serial, "estop_pressed", {})
    try:
        w.need("the fleet hears nothing of it", bool(w.wait("it", lambda: "robot_comms_lost" in w.codes(serial), 60)))

        def offered() -> bool:
            return any(m["mission_id"] == mission and m.get("can_hold") for m in w.missions)
        w.check("a person is offered to have the work held", bool(w.wait("it", offered, 30)))
        code, _ = w.act({"mission_id": mission}, "hold", None)
        w.need("a person has it held", code == 200, code)
        row = w.is_held(order, 5)
        w.moves_payload("away")
        code, _ = w.act(row, "settle", {"outcome": "elsewhere", "place": "beside the lane"})
        w.check("settled with nothing heard of the robot", code == 200, code)
        w.check("the order failed", w.ended(order, 30).get("state") == "ORDER_FAILED")
    finally:
        w.cause(serial, "estop_pressed", None)
        w.cause(serial, "fleet_link_lost", None)
    w.wait("it is heard again", lambda: "robot_comms_lost" not in w.codes(serial), 60)
    w.reset(serial)
    w.wait("the robot is ready again", lambda: w.robots[serial]["fault"] == "None", 20)
    w.closes(order)
    completes(w, w.order(serial, pick, drop, named))


def id_in_dock(w: World) -> None:
    order, row = stuck(w)
    row = again(w, order, row, None) or {}
    w.need("held in the dock for its id", row.get("cause") == "payload_unread" and w.in_dock(TRANSFERS), row.get("cause"))
    if w.robots[TRANSFERS]["fault"] != "None":
        w.reset(TRANSFERS)
    code, _ = w.act(row, "payload-id", {"payload_id": row["payload_identity"]["expected"]})
    w.check("the id is taken", code == 200, code)
    now = w.wait("held once more", lambda: (r := w.held(order)) and r["since_ms"] != row["since_ms"] and r, 60)
    w.need("the robot does not come out, and it is held again", bool(now) and w.in_dock(TRANSFERS),
           now and (now["cause"], now["stopped_in"], now["refused_reason"]))
    goes_on(w, order, w.is_held(order, 5), None, "between")


SCENES = {
    "match": match, "other": other, "redirect": redirect, "unread": unread,
    "unread-other": unread_other, "restart": restart,
    "midway": midway, "midway-unsaid": midway_unsaid, "said-again": said_again, "said-wrong": said_wrong,
    "said-wrong-end": said_wrong_end,
    "instances": instances, "instances-restart": instances_restart, "hold": hold, "near-dock": near_dock,
    "near-dock-drop": near_dock_drop, "drop-wrong": drop_wrong,
    "drop-wrong-away": lambda w: drop_wrong(w, "W1"), "id-in-dock": id_in_dock,
    "withdrawn-away": withdrawn_away, "silent-hold": silent_hold, "spaced": spaced, "nul": nul,
    "drop-robot": lambda w: failed(w, "drop", "midway", "robot", "on_robot"),
    "drop-equipment": lambda w: failed(w, "drop", "midway", "port", "at_equipment"),
    "failed-robot": lambda w: failed(w, "pick", "error:6", None, "on_robot"),
    "failed-equipment": lambda w: failed(w, "pick", "error:6", "port", "at_equipment"),
}
NAMED = "pl-5/pl-5-A1"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scenes", nargs="+", choices=list(SCENES))
    parser.add_argument("--sw-instance", default="", help="the fleet install the stack was started with (-SwInstanceId)")
    parser.add_argument("--robot", default=FORK, choices=list(WORKS), help="the robot whose transfers fail")
    args = parser.parse_args()
    global INSTALL, TRANSFERS
    INSTALL, TRANSFERS = args.sw_instance, args.robot
    w = World()
    if not w.wait("both robots are there", lambda: {FORK, CONVEYOR} <= w.robots.keys(), 30):
        return 1
    try:
        for name in args.scenes:
            print(f"== {name}", flush=True)
            SCENES[name](w)
    except Stopped as e:
        w.say(f"the run stops here: {e}")
    finally:
        for port in WORKS[TRANSFERS]:
            w.port(port, None)
        w.upstream.stop()
    print("PASS" if not w.failed else f"FAILED {len(w.failed)}: " + "; ".join(w.failed))
    return 1 if w.failed else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as e:
        sys.exit(f"FAIL: {e} {e.stderr}")
