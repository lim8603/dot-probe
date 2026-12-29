"""Orders by a job template that says which payload they carry, through the real Solution, fleet and
robot-sim (ADR-086).

Seed and start the stack as payload_identity_drill.py says, both robots idle, then:

  python deploy/drills/job_template_drill.py --set
  (the stack started again)
  python deploy/drills/job_template_drill.py carried other
  python deploy/drills/job_template_drill.py --back
  (the stack started again)

--set makes the job template `drill-carry`, a pick at `{from}` and a drop at `{to}` of drill-tote,
and promotes a copy of the live solution that has it; --back promotes one without it.

  carried  an order by the template that says no payload type of its own: the fleet's frames name
           drill-tote on it, and it completes
  other    the same with a payload id, and another payload read at the pick: what the template says
           it carries is a type the robots read, so the robot waits with it for a person, who
           sends it on
  other-put-away  the same on a site that puts such a payload away (put_away_drill.py --set put-away,
           beside --set here, before the stack is started again): it goes to the port the site
           names, sent by nobody

Exit 0 = every expectation held.
"""

import argparse
import json
import subprocess
import sys
import time
import uuid

import payload_identity_drill as base
import put_away_drill as away
from payload_identity_drill import FORK, OTHER, RACK, UPPER, Stopped, World, http
from priority_policy_drill import API, SEED_SOLUTION, developer, named
from robot_sim_orders import grpc

TEMPLATE, PAYLOAD = "drill-carry", "drill-tote"
STEPS = [{"kind": "Primitive", "action": "pick", "target": "{from}"},
         {"kind": "Primitive", "action": "drop", "target": "{to}"}]
# What a copy of a solution keeps of it: a PUT that leaves one out empties it.
KEPT = ("name", "robot_assignments", "sw_package_ids", "work_instruction_ids", "job_template_ids", "payload_ids",
        "organization_id", "sim_order_sw_instance_id", "sim_robot_sw_instance_id", "policy_json")


def listed(what: str, name: str, bearer: str) -> dict | None:
    rows = http("GET", f"{API}/{what}?page=0&page_size=200", bearer)["items"]
    return next((r for r in rows if r["name"] == name), None)


def template(bearer: str) -> str:
    """The id of the drill's template, made or put right."""
    body = {"name": TEMPLATE, "description": "The job template drill's.", "mission_skeleton": STEPS,
            "payload_id": listed("payloads", PAYLOAD, bearer)["id"]}
    if known := listed("job-templates", TEMPLATE, bearer):
        return http("PUT", f"{API}/job-templates/{known['id']}", bearer, body)["id"]
    return http("POST", f"{API}/job-templates", bearer, body)["id"]


def with_template(ids: list[str], ours: str, has: bool) -> list[str]:
    """The job templates of a solution, with `ours` or without it."""
    others = [i for i in ids if i != ours]
    return [*others, ours] if has else others


def promote(has: bool) -> int:
    bearer = developer()
    ours = template(bearer)
    if named(bearer, "draft"):
        sys.exit(f"FAIL: a draft named {SEED_SOLUTION} is there already: settle it first")
    live = named(bearer, "live") or sys.exit(f"FAIL: no live {SEED_SOLUTION}: seed it first")
    draft = http("POST", f"{API}/solutions/{live['id']}/clone", bearer, {"name": SEED_SOLUTION})
    url = f"{API}/solutions/{draft['id']}"
    whole = http("GET", url, bearer)
    http("PUT", url, bearer, {k: whole.get(k) for k in KEPT}
         | {"job_template_ids": with_template(whole.get("job_template_ids") or [], ours, has)})
    http("POST", f"{API}/solutions/{live['id']}/stop", bearer, {})
    until = time.monotonic() + 60
    while http("GET", f"{API}/solutions/{live['id']}", bearer)["state"] != "Stopped":
        if time.monotonic() > until:
            sys.exit(f"FAIL: {SEED_SOLUTION} did not stop within 60 s: {url} is left a draft")
        time.sleep(0.5)
    promoted = http("POST", f"{url}/promote", bearer, {})
    if not promoted.get("promoted"):
        failed = [c for c in promoted["gate"]["checks"] if c.get("status") == "failed" and c.get("severity") == "blocking"]
        sys.exit(f"FAIL: the promotion was refused: {json.dumps(failed)}")
    http("POST", f"{url}/start", bearer, {})
    print(f"{SEED_SOLUTION} {draft['id']} is live {'with' if has else 'without'} {TEMPLATE}: start the stack again")
    return 0


class Orders(World):
    """The frames, with what they say of each order."""

    def __init__(self):
        self.orders: dict[str, dict] = {}
        super().__init__()

    def pump(self) -> None:
        for frame in self.stream.frames():
            if "robots" not in frame:
                continue
            self.robots |= {r["serial_number"]: r for r in frame["robots"]}
            self.orders |= {o["external_id"]: o for o in frame.get("orders") or []}
            self.alarms = frame.get("alarms") or []


def by_template(w: Orders, payload_id: str | None) -> str:
    body = {"order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())}, "kind": "ORDER_KIND_JOB_TEMPLATE",
            "template_id": listed("job-templates", TEMPLATE, developer())["id"], "robot": FORK,
            "template_bindings": {"from": RACK, "to": UPPER}}
    answer = grpc("SubmitOrder", body | ({"payload_id": payload_id} if payload_id else {}))
    if not answer.get("success"):
        sys.exit(f"FAIL: the order was refused: {answer}")
    w.say(f"{FORK} by {TEMPLATE} {RACK} -> {UPPER} payload_id={payload_id}: order {answer['orderId']}")
    return answer["orderId"]


def carried(w: Orders) -> None:
    order = by_template(w, None)
    said = w.wait("the frames name its payload", lambda: (w.orders.get(order) or {}).get("payload_type"), 20)
    w.check(f"it carries {PAYLOAD}", said == PAYLOAD, said)
    base.completes(w, order)


def other(w: Orders) -> None:
    w.cause(FORK, "scan_other_id", {"id": OTHER})
    order = by_template(w, base.NAMED)
    row = w.is_held(order, 180)
    w.cause(FORK, "scan_other_id", None)
    w.need("held for another payload", row.get("cause") == "payload_mismatch", row.get("cause"))
    code, _ = w.act(row, "redirect", {"place": UPPER})
    w.need("a person sends it on", code == 200, code)
    base.fails_as_mismatch(w, order)


def other_put_away(w: Orders) -> None:
    uses = away.uses_so_far(w)
    w.cause(FORK, "scan_other_id", {"id": OTHER})
    order = by_template(w, base.NAMED)
    away.goes_away(w)
    w.check("no person is waited for", w.held(order) is None)
    away.is_put_away(w, order, uses)


SCENES = {"carried": carried, "other": other, "other-put-away": other_put_away}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scenes", nargs="*", choices=[[], *SCENES])
    parser.add_argument("--set", action="store_true", help="promote a copy with the job template")
    parser.add_argument("--back", action="store_true", help="promote a copy without it")
    args = parser.parse_args()
    if sum((bool(args.scenes), args.set, args.back)) != 1:
        parser.error("one of --set, --back and scenes")
    if not args.scenes:
        return promote(args.set)
    w = Orders()
    if not w.wait("the fork is there", lambda: FORK in w.robots, 30):
        return 1
    try:
        for name in args.scenes:
            print(f"== {name}", flush=True)
            SCENES[name](w)
    except Stopped as e:
        w.say(f"the run stops here: {e}")
    finally:
        w.cause(FORK, "scan_other_id", None)
        w.upstream.stop()
    print("PASS" if not w.failed else f"FAILED {len(w.failed)}: " + "; ".join(w.failed))
    return 1 if w.failed else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as e:
        sys.exit(f"FAIL: {e} {e.stderr}")
