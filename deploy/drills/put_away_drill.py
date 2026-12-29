"""What a site makes of a payload that is not its order's, or that nobody could read, through the
real Solution, fleet and robot-sim (ADR-115): put away at a port of its own, or carried on.

The payload identity drill has what every site gets: the robot waits for a person. This one has
the site's options, each on a solution promoted with it. Seed and start the stack as that drill
says, with `-ScanDrill`, then:

  python deploy/drills/put_away_drill.py --set put-away
  (the stack started again)
  python deploy/drills/put_away_drill.py put-away put-away-restart put-away-stopped \
      put-away-started put-away-silent carry-unread
  python deploy/drills/put_away_drill.py --set no-port
  (the stack started again)
  python deploy/drills/put_away_drill.py no-port
  python deploy/drills/put_away_drill.py --set back
  (the stack started again)
  python deploy/drills/payload_identity_drill.py other unread

--set promotes a copy of the live solution that differs from it in these alone, and stops the
live one, which waits for its robots to end their work. Have both idle first: one that charges
outlasts the minute it is waited for, and the copy is left a draft:

  put-away      payload_hold.on_mismatch = put_away at the conveyor of cell 1, and drill-tote
                carried on when nobody could read it
  no-port       put_away with no port named
  back          the policy and the payload type as they were before

The scenes, on the fork, which carries from the rack's lower level to its upper one:

  put-away          another payload than the order's: with no stop for a person it goes to the
                    port the site names, the order fails as PAYLOAD_MISMATCH, and the unit read
                    is on record there
  put-away-restart  the same, with the fleet alone started again on the way
  put-away-stopped  the solution stops as the robot picks, so nothing sends the payload away; people
                    take it off the robot, and started again the robot does not set off for it:
                    the held row and the alarm say why, and a person settles it
  put-away-started  the same with the payload left on the robot: started again it goes
  put-away-silent   the same with the robot's link faded as the solution is started: the payload is not
                    sent away while nothing is heard of the robot, and is once it is heard
  no-port           nowhere to put it away: the robot waits at a wait node, the alarm and the
                    held row say why, and a person sends it on
  carry-unread      nobody could read it: it goes where the order says and the order completes,
                    told to be unread, the alarm at the grade that calls nobody, and no unit is
                    said to have moved

Exit 0 = every expectation held.
"""

import argparse
import json
import subprocess
import sys
import time

import payload_identity_drill as base
from drill_common import psql
from drive_limits_drill import SOLUTION, http, token
from payload_identity_drill import FORK, NAMED, OTHER, RACK, UPPER, Stopped, World
from priority_policy_drill import SEED_SOLUTION, developer, named, promote_with
from robot_sim_orders import SCRATCH

PUT_AWAY = "pl-2-A1"
SAVED = SCRATCH / "put-away-before.json"
MISMATCH, UNREAD = "order_payload_id_mismatch", "order_payload_id_unread"
HOLDS = {"put-away": {"on_mismatch": "put_away", "put_away_at": PUT_AWAY}, "no-port": {"on_mismatch": "put_away"}}


def tote(bearer: str) -> dict:
    listed = http("GET", f"{SOLUTION}/api/v1/payloads?page=0&page_size=200", bearer)["items"]
    return next(p for p in listed if p["name"] == "drill-tote")


def carry_unread(on: bool) -> None:
    bearer = developer()
    was = tote(bearer)
    http("PUT", f"{SOLUTION}/api/v1/payloads/{was['id']}", bearer, was | {"carry_unread": on})
    print(f"drill-tote: carry_unread = {on}")


def set_options(which: str) -> int:
    """Promotes the options `which` names over what the site had before the first of them."""
    live = named(developer(), "live") or sys.exit(f"FAIL: no live {SEED_SOLUTION}: seed it first")
    if not SAVED.exists():
        if which == "back":
            sys.exit(f"FAIL: no {SAVED}: nothing was changed by this drill")
        policy = http("GET", f"{SOLUTION}/api/v1/solutions/{live['id']}", developer()).get("policy_json") or {}
        SAVED.parent.mkdir(parents=True, exist_ok=True)
        SAVED.write_text(json.dumps(policy), encoding="utf-8")
    before = json.loads(SAVED.read_text(encoding="utf-8"))
    carry_unread(which == "put-away")
    if which == "back":
        promote_with(before)
        SAVED.unlink()
        return 0
    promote_with(before | {"payload_hold": (before.get("payload_hold") or {}) | HOLDS[which]})
    return 0


def alarm(w: World, code: str) -> dict:
    """The alarm `code` as it stands, empty when it does not."""
    w.pump()
    return next((a for a in w.alarms if a["code"] == code), {})


def params(w: World, code: str) -> dict:
    return alarm(w, code).get("params") or {}


def uses_so_far(w: World) -> int:
    """How often the other payload was used, once all that was moved before is told."""
    w.wait("what was moved before is told", lambda: base.untold() == 0, 150)
    return base.units()[OTHER]["usage_count"]


def picks_other(w: World) -> str:
    """An order whose robot reads another payload than the one it names."""
    w.cause(FORK, "scan_other_id", {"id": OTHER})
    return w.order(FORK, RACK, UPPER, NAMED)


def goes_away(w: World) -> None:
    """The robot is on its way to put the payload away."""
    def sent():
        to = w.robots[FORK].get("redirect")
        return to and to.get("put_away") and to
    to = w.wait("it is sent to put the payload away", sent, 150) or {}
    w.cause(FORK, "scan_other_id", None)
    w.need("it goes to the port the site names, sent by nobody",
           (to.get("place"), to.get("by")) == (PUT_AWAY, None), to)
    said = params(w, MISMATCH)
    w.check("the alarm says so", (said.get("variant"), said.get("put_away_at")) == ("put_away", PUT_AWAY), said)


def told_put_away(w: World, order: str) -> None:
    """The upstream is told the port by its name: it is not where the order was to go."""
    told = w.told(order)
    place = (told[-1].get("payloadLocation") or {}) if told else {}
    w.check(f"the upstream is told the payload is at {PUT_AWAY}",
            (place.get("kind"), place.get("place")) == ("PAYLOAD_PLACE_NAMED", PUT_AWAY), place)


def is_put_away(w: World, order: str, uses: int) -> None:
    base.fails_as_mismatch(w, order)
    told_put_away(w, order)
    w.check("the ledger has it put away by nobody", "PayloadPutAway" in w.ledger(order))
    base.told_of(w, OTHER, uses + 1, ("port", PUT_AWAY))


def put_away(w: World) -> None:
    uses = uses_so_far(w)
    order = picks_other(w)
    goes_away(w)
    w.check("no person is waited for", w.held(order) is None)
    is_put_away(w, order, uses)


def put_away_restart(w: World) -> None:
    uses = uses_so_far(w)
    order = picks_other(w)
    goes_away(w)
    w.wait("on its way", lambda: w.robots[FORK]["load"] and w.robots[FORK]["run_state"] == "Navigating", 60)
    base.restart_fleet(w)
    w.wait("the robot is heard again", lambda: w.robots[FORK].get("redirect"), 60)
    is_put_away(w, order, uses)


def solution(w: World, act: str, state: str) -> None:
    """Has the live solution `act`, and waits until it is `state`."""
    bearer = developer()
    url = f"{SOLUTION}/api/v1/solutions/{named(bearer, 'live')['id']}"
    http("POST", f"{url}/{act}", bearer, {})
    w.need(f"the solution is {state}", bool(w.wait("it", lambda: http("GET", url, bearer)["state"].startswith(state), 120)))


def held_by_a_stop(w: World) -> str:
    """An order whose robot took another payload on as the solution stopped, and stands with it."""
    order = picks_other(w)
    w.need("it is at the pick", bool(w.wait("it", lambda: w.robots[FORK]["run_state"] == "Working", 90)))
    solution(w, "stop", "Stopped")
    row = w.is_held(order)
    w.cause(FORK, "scan_other_id", None)
    w.need("held for another payload", row.get("cause") == "payload_mismatch", row.get("cause"))
    w.need("with it aboard, sent nowhere", w.robots[FORK]["load"] and not w.robots[FORK].get("redirect"))
    return order


def put_away_started(w: World) -> None:
    uses = uses_so_far(w)
    order = held_by_a_stop(w)
    solution(w, "start", "Running")
    goes_away(w)
    is_put_away(w, order, uses)


def put_away_silent(w: World) -> None:
    uses = uses_so_far(w)
    order = held_by_a_stop(w)
    w.cause(FORK, "fleet_link_lost", {"mode": "silent"})
    try:
        w.need("nothing is heard of the robot", bool(w.wait("it", lambda: "robot_comms_lost" in w.codes(FORK), 60)))
        solution(w, "start", "Running")
        until, sent = time.monotonic() + 30, None
        while time.monotonic() < until and not sent:
            w.pump()
            sent = w.robots[FORK].get("redirect")
            time.sleep(0.3)
        w.check("it is not sent off while nothing is heard of it", not sent, sent)
    finally:
        w.cause(FORK, "fleet_link_lost", None)
    goes_away(w)
    is_put_away(w, order, uses)


def put_away_stopped(w: World) -> None:
    uses = uses_so_far(w)
    order = held_by_a_stop(w)
    http("POST", f"{base.ROBOT_SIM}/robots/{w.robots[FORK]['robot_id']}/move_payload", token(), {"to": "away"})
    w.wait("the robot reads empty", lambda: not w.robots[FORK]["load"], 10)
    solution(w, "start", "Running")
    until = time.monotonic() + 30
    while time.monotonic() < until and not w.robots[FORK].get("redirect"):
        w.pump()
        time.sleep(0.3)
    w.check("it does not set off", not w.robots[FORK].get("redirect"), w.robots[FORK].get("redirect"))
    row, said = w.held(order) or {}, params(w, MISMATCH)
    w.check("the held row and the alarm say why",
            row.get("not_put_away") == said.get("variant") == "not_aboard", (row.get("not_put_away"), said))
    code, _ = w.act(row, "settle", {"outcome": "elsewhere", "place": "beside the rack"})
    w.check("settled", code == 200, code)
    base.fails_as_mismatch(w, order)
    w.check("it was put away nowhere", base.units()[OTHER]["usage_count"] == uses)


def no_port(w: World) -> None:
    order = picks_other(w)
    row = w.is_held(order)
    w.cause(FORK, "scan_other_id", None)
    w.need("held for another payload", row.get("cause") == "payload_mismatch", row.get("cause"))
    w.waits_at(FORK)
    row = w.held(order) or {}
    w.check("the held row says why", row.get("not_put_away") == "no_port", row.get("not_put_away"))
    said = params(w, MISMATCH)
    w.check("the alarm says why", said.get("variant") == "no_port", said)
    code, _ = w.act(row, "redirect", {"place": PUT_AWAY})
    w.need("a person sends it on", code == 200, code)
    base.fails_as_mismatch(w, order)
    told_put_away(w, order)


def moved(order: str) -> int:
    """How many moves of a payload unit `order` made, in the fleet's ledger or taken from it."""
    query = f"SELECT id FROM %s WHERE order_id = '{order}'"
    rows = psql("probe-timescale", "probe_fleet", query % "ledger.payload_moves").split()
    return len({*rows, *base.solution_sql(query % "payload_moves").split()})


def carries_unread(w: World) -> None:
    w.cause(FORK, "scan_unreadable", {})
    order = w.order(FORK, RACK, UPPER, NAMED)
    found = w.wait("the alarm of an unread payload", lambda: alarm(w, UNREAD), 150) or {}
    w.cause(FORK, "scan_unreadable", None)
    w.check("at the grade that calls nobody", found.get("grade") == "Caution", found.get("grade"))
    w.check("no person is waited for", w.held(order) is None)
    end = w.ended(order, 180)
    w.check("completed", end.get("state") == "ORDER_COMPLETED", end.get("state"))
    w.check("told to be unread", base.identity(end) == "PAYLOAD_IDENTITY_UNREADABLE", base.identity(end))
    base.told_place(w, order, "PAYLOAD_PLACE_DESTINATION", UPPER)
    w.check("the alarm is gone", bool(w.wait("it", lambda: not alarm(w, UNREAD), 20)))
    count = moved(end["orderId"])
    w.check("no unit is said to have moved", count == 0, count)
    w.closes(order)


SCENES = {
    "put-away": put_away, "put-away-restart": put_away_restart,
    "put-away-silent": put_away_silent, "put-away-stopped": put_away_stopped, "put-away-started": put_away_started,
    "no-port": no_port, "carry-unread": carries_unread,
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scenes", nargs="*", choices=[[], *SCENES])
    parser.add_argument("--set", choices=(*HOLDS, "back"), help="promote the options, or what the site had before")
    parser.add_argument("--sw-instance", default="", help="the fleet install the stack was started with (-SwInstanceId)")
    args = parser.parse_args()
    if bool(args.set) == bool(args.scenes):
        parser.error("either --set or scenes")
    if args.set:
        return set_options(args.set)
    base.INSTALL = args.sw_instance
    w = World()
    if not w.wait("the fork is there", lambda: FORK in w.robots, 30):
        return 1
    try:
        for name in args.scenes:
            print(f"== {name}", flush=True)
            SCENES[name](w)
    except Stopped as e:
        w.say(f"the run stops here: {e}")
    finally:
        for cause in ("scan_other_id", "scan_unreadable"):
            w.cause(FORK, cause, None)
        w.upstream.stop()
    print("PASS" if not w.failed else f"FAILED {len(w.failed)}: " + "; ".join(w.failed))
    return 1 if w.failed else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as e:
        sys.exit(f"FAIL: {e} {e.stderr}")
