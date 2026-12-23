"""The priority policy drill: what a site's policy makes of waiting orders, through the real Solution, fleet and robot-sim.

A site may have an order waiting for a robot grow more urgent by itself
(`orders.waiting`), and may have an urgent order no other robot can take cut a
charge short (`charge.release_for_urgent`). Both are off until its policy says
so. See ADR-114.

Both runs are on the charge seed with CONDUIT-01 switched off by the operator's
override, so CONDUIT-02, charging at K2, is the only robot there is: every order
waits, and only its charge stands between an order and a robot.

--run keep, on the policy the seed leaves, neither set:

  1 not raised      an order waits three times as long as the other run raises
                    one after, and stays as it was asked
  2 not cut         an urgent order waits while CONDUIT-02 charges on past the
                    charge the other run lets a robot go at

--run raise, on the policy `--set-policy raise` promotes, a raise after 10 s and
an urgent order cutting a charge from 0.36 on:

  3 raised          orders asked as low and as normal, one made high by its
                    upstream and one by a Manager go up one level each 10 s and
                    stop at urgent; the ledger tells the raises from the changes
                    by the upstream and the person
  4 restarted       the fleet is restarted right after a Manager changed one:
                    the new run reads every level and who set it as they were,
                    and the wait goes on from the change, not from the restart
  5 raised, not cut CONDUIT-02 charges on past 0.36 with only orders waiting made
                    urgent
  6 another robot   an urgent order CONDUIT-01, on again, can take goes to it and
                    the charge goes on
  7 cut             an urgent order from the upstream lets CONDUIT-02 go at once,
                    and it carries the order out
  8 floor           charging again, it is asked for below 0.36: it charges on to
                    0.36, is let go there and carries the order out

A live solution's policy is frozen, so `--set-policy raise` promotes a copy of the
live one with the two set, and `--set-policy back` one with the policy it had
before. Either stops the live one, which waits for a charge under way to end: do
it on a stack of robots that need none, and start the stack again after. The raise is after 10 s, not the least
the policy takes (1 s), for a change by a person to fall between two raises.

  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol
  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -ChargeDrill -SecondWaitNode -WhenDone wait_node -DriveLimits
  powershell -File deploy/run-local-stack.ps1 -Stop
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger -RobotModels dev-amr-contactor.toml,dev-amr-charge-memory.toml -RobotStarts "3:23" -SwInstanceId <install id>
  python deploy/drills/priority_policy_drill.py --run keep --sw-instance-id <install id>
  (the stack started again without -RobotModels and -RobotStarts)
  python deploy/drills/priority_policy_drill.py --set-policy raise
  (the stack started again as above)
  python deploy/drills/priority_policy_drill.py --run raise --sw-instance-id <install id>
  (the stack started again without -RobotModels and -RobotStarts)
  python deploy/drills/priority_policy_drill.py --set-policy back

Exit 0 = every expectation held.
"""

import argparse
import json
import re
import sys
import time
import uuid

from drill_common import stack_robot_id
from drive_limits_drill import FLEET_HTTP, SOLUTION, http, token
from fleet_restart_drill import (
    AT_M, CHARGERS, HIGH, LOW, NORMAL, URGENT, Charging, Drill, Manager, RestartWorld, Restarts, ask_priority,
    distance, priority_events, set_priority, settle_until, soc,
)
from link_loss_drill import C1, C2, CELLS, cancel, declared_payload, hold, move
from rename_drill import Master
from robot_sim_orders import REPO, grpc

API = f"{SOLUTION}/api/v1"
SEED_SOLUTION = "dev-robot-cells"
SAVED = REPO / "storages" / "priority-policy-drill" / "policy.json"
RAISE_AFTER_S = 10
RELEASE_SOC = 0.36
POLICY = {"orders": {"waiting": "raise", "raise_after_s": RAISE_AFTER_S},
          "charge": {"release_for_urgent": "urgent", "release_for_urgent_soc": RELEASE_SOC}}
# How far past the release level a charge is before going on says it was not cut, 0 - 1.
PAST = 0.01
# How long a charge that must go on, or a level that must stay, is watched, s.
WATCH_S = 20.0
# How far off its time a raise may be seen, s: a frame, a tick and the ledger's write.
RAISE_SLACK_S = 2.0
LET_GO = re.compile(r"a charging robot is let go for work no other robot can take robot=(\S+) soc=([\d.]+) task=(\S+)")


class LevelWorld(RestartWorld):
    """The frames, with each level an order was seen at: when, the level and who set it."""

    def __init__(self, still_s: float):
        super().__init__(still_s)
        self.levels: dict[str, list[tuple[float, int, str]]] = {}

    def take(self, t: float, frame: dict) -> None:
        super().take(t, frame)
        if "robots" not in frame:
            return
        at = int(frame.get("wall_time_ms") or 0) / 1000
        for order, row in self.orders.items():
            seen = self.levels.setdefault(order, [])
            now = (row.get("priority"), row.get("priority_by"))
            if not seen or seen[-1][1:] != now:
                seen.append((at, *now))


def raises_verdict(name: str, seen: list[tuple[float, int, str]], after_s: float) -> list[str]:
    """What is wrong with the levels an order was seen at, ending raised to urgent by
    waiting: each raise is one level, `after_s` after the level before it was set."""
    f = []
    for (t0, was, _), (t1, now, by) in zip(seen, seen[1:]):
        if by != "waiting":
            continue
        if now != was + 1:
            f.append(f"{name} was raised from {was} to {now}")
        if abs(t1 - t0 - after_s) > RAISE_SLACK_S:
            f.append(f"{name} was raised to {now} after {t1 - t0:.1f} s, not {after_s}")
    if not seen or seen[-1][1:] != (URGENT, "waiting"):
        f.append(f"{name} did not end urgent by waiting: {seen[-1:]}")
    return f


def developer() -> str:
    return http("POST", f"{API}/auth/login", body={"username": "developer", "password": "developer"})["access_token"]


def named(bearer: str, lifecycle: str) -> dict | None:
    listing = http("GET", f"{API}/solutions?page_size=100&filter[lifecycle]={lifecycle}", bearer)
    rows = listing["items"] if isinstance(listing, dict) else listing
    return next((s for s in rows if s["name"] == SEED_SOLUTION and s.get("lifecycle") == lifecycle), None)


def promote_with(policy: dict) -> None:
    """Promotes and starts a copy of the live solution that differs from it in its policy."""
    bearer = developer()
    if named(bearer, "draft"):
        sys.exit(f"FAIL: a draft named {SEED_SOLUTION} is there already: settle it first")
    live = named(bearer, "live")
    if not live:
        sys.exit(f"FAIL: no live {SEED_SOLUTION}: seed it first")
    draft = http("POST", f"{API}/solutions/{live['id']}/clone", bearer, {"name": SEED_SOLUTION})
    url = f"{API}/solutions/{draft['id']}"
    s = http("GET", url, bearer)
    kept = ("name", "robot_assignments", "sw_package_ids", "work_instruction_ids", "job_template_ids",
            "payload_ids", "organization_id", "sim_order_sw_instance_id", "sim_robot_sw_instance_id")
    http("PUT", url, bearer, {k: s.get(k) for k in kept} | {"policy_json": policy})

    def state() -> str:
        return http("GET", f"{API}/solutions/{live['id']}", bearer)["state"]

    if state() != "Stopped":
        http("POST", f"{API}/solutions/{live['id']}/stop", bearer, {})
        deadline = time.monotonic() + 60
        while state() != "Stopped":
            if time.monotonic() > deadline:
                sys.exit(f"FAIL: {SEED_SOLUTION} did not stop within 60 s: {state()}")
            time.sleep(0.5)
    promoted = http("POST", f"{url}/promote", bearer, {})
    if not promoted.get("promoted"):
        checks = [c for c in promoted["gate"]["checks"] if c.get("status") == "failed" and c.get("severity") == "blocking"]
        sys.exit(f"FAIL: the promotion was refused: {checks}")
    http("POST", f"{url}/start", bearer, {})
    print(f"{SEED_SOLUTION} {draft['id']} is live with the policy {json.dumps(policy)}: start the stack again")


def set_policy(which: str) -> int:
    if which == "back":
        if not SAVED.exists():
            sys.exit(f"FAIL: no {SAVED}: the policy was not changed by this drill")
        promote_with(json.loads(SAVED.read_text(encoding="utf-8")))
        SAVED.unlink()
        return 0
    if SAVED.exists():
        sys.exit(f"FAIL: {SAVED} is there: an earlier run did not put the policy back (--set-policy back)")
    live = named(developer(), "live") or sys.exit(f"FAIL: no live {SEED_SOLUTION}: seed it first")
    before = http("GET", f"{API}/solutions/{live['id']}", developer()).get("policy_json") or {}
    SAVED.parent.mkdir(parents=True, exist_ok=True)
    SAVED.write_text(json.dumps(before), encoding="utf-8")
    promote_with(before | {key: (before.get(key) or {}) | rules for key, rules in POLICY.items()})
    return 0


class PolicyDrill(Drill):
    """The run, with CONDUIT-01 off and CONDUIT-02 charging."""

    def __init__(self, args):
        super().__init__(args)
        self.w = LevelWorld(still_s=60.0)
        self.restarts = Restarts(self.w, self.fleet_log, args.sw_instance_id)
        self.master = Master(self.w)
        self.c1 = stack_robot_id(0)
        self.payload = declared_payload()
        self.open: list[str] = []

    def switch(self, on: bool) -> list[str]:
        """Switches CONDUIT-01 and waits for the frames to say it."""
        self.master.switch("robot", self.c1, on)
        if settle_until(self.w, lambda: (self.w.robot[C1].get("enabled") is not False) == on, 30):
            return []
        return [f"the frames never read {C1} switched {'on' if on else 'off'}"]

    def submit(self, level: int, node: str | None = None) -> str:
        """An order of `level` naming no robot: cell 2's pick and drop, or a move to `node`."""
        cell = CELLS[C2]
        what = {"kind": "ORDER_KIND_MOVE", "dest_zone_id": node} if node else {
            "source_zone_id": cell["pick"], "dest_zone_id": cell["drop"], "payload_type": self.payload,
            "steps": [{"kind": "STEP_PICK", "target": cell["pick"]}, {"kind": "STEP_DROP", "target": cell["drop"]}]}
        answer = grpc("SubmitOrder", {"order_source": "MES", "envelope": {"message_id": str(uuid.uuid4())},
                                      "priority": level} | what)
        if not answer.get("success"):
            raise RuntimeError(f"the order was refused: {answer}")
        self.open.append(answer["orderId"])
        self.w.say(f"order {answer['orderId']} at level {level}: {node or 'cell 2'}")
        return answer["orderId"]

    def listed(self, *orders: str) -> bool:
        return settle_until(self.w, lambda: all(self.w.waits.get(o) for o in orders), 10)

    def own(self, order: str) -> str:
        """The fleet's own id of the order, as the console and the ledger know it."""
        return str(self.w.orders[order]["order_id"])

    def withdraw(self, *orders: str) -> None:
        for order in orders:
            cancel(self.w, order)
            self.open.remove(order)
        settle_until(self.w, lambda: all(self.w.orders.get(o, {}).get("state") in (None, "Cancelled") for o in orders), 15)

    def battery(self) -> float:
        return soc(self.w.robot[C2])

    def at_charger(self) -> bool:
        r = self.w.robot[C2]
        return r.get("status") == "Charging" and distance(r, CHARGERS[C2][1]) <= AT_M

    def charging(self, timeout_s: float) -> bool:
        """Waits for CONDUIT-02 to charge at K2; whether it does."""
        rising = Charging(C2)
        return settle_until(self.w, lambda: rising(self.w.robot[C2]), timeout_s)

    def let_go(self) -> list[tuple[float, str]]:
        """Each time the running fleet let CONDUIT-02 go for work, from the log's mark on: its SoC, the task."""
        return [(float(m[2]), m[3]) for m in self.fleet_log.matches(LET_GO) if m[1] == self.w.robot_id(C2)]

    def charges_on(self, until) -> list[str]:
        """Watches CONDUIT-02 charge until `until()`; what cut it short."""
        begun = self.battery()
        off = settle_until(self.w, lambda: not self.at_charger() or bool(self.let_go()) or until(), 600)
        cut = self.let_go()
        self.w.say(f"charged on from {begun:.3f} to {self.battery():.3f}, let go for work: {cut}")
        if cut or not self.at_charger():
            return [f"the charge was cut at {self.battery():.3f}: let go for work {cut}, "
                    f"status {self.w.robot[C2].get('status')}"]
        return [] if off else ["the watch did not end within 600 s"]

    def past_and_watched(self) -> list[str]:
        """Watches the charge go on past the release level and `WATCH_S` more."""
        f = self.charges_on(lambda: self.battery() >= RELEASE_SOC + PAST)
        end = time.monotonic() + WATCH_S
        return f or self.charges_on(lambda: time.monotonic() > end)

    def put_back(self) -> None:
        for order in list(self.open):
            try:
                cancel(self.w, order)
            except Exception as e:  # noqa: BLE001 - each is tried whatever became of the others
                self.w.say(f"order {order} not cancelled: {e!r}")
        self.master.switch("robot", self.c1, None)


def applied() -> dict:
    return http("GET", f"{FLEET_HTTP}/policy/applied", token())["policy"]


def run_keep(d: PolicyDrill) -> int:
    w, policy = d.w, applied()
    if policy["orders"]["waiting"] != "keep" or policy["charge"]["release_for_urgent"] != "off":
        sys.exit(f"FAIL: the fleet's policy sets what this run needs unset: {policy['orders']} {policy['charge']}")
    f = d.switch(False)
    if not d.charging(300):
        d.scene("1 not raised", f, [f"{C2} never stood charging at K2 within 300 s"])
        return d.finish([])
    waits = d.submit(NORMAL)
    listed = d.listed(waits)
    began = time.monotonic()
    f += d.charges_on(lambda: time.monotonic() - began > 3 * RAISE_AFTER_S)
    seen = w.levels.get(waits, [])
    w.say(f"after {time.monotonic() - began:.0f} s waiting: {seen}, in the ledger {priority_events(d.own(waits))}")
    if [s[1:] for s in seen] != [(NORMAL, "order")] or priority_events(d.own(waits)):
        f.append(f"the order did not stay as asked: {seen}")
    d.scene("1 not raised", f, [] if listed and w.waits.get(waits) else ["the order was not seen waiting throughout"])

    urgent = d.submit(URGENT)
    listed = d.listed(urgent)
    f = d.past_and_watched()
    d.scene("2 not cut", f, [] if listed and w.waits.get(urgent) else ["the urgent order was not seen waiting throughout"])
    d.withdraw(waits, urgent)
    return d.finish([])


def scene_raised(d: PolicyDrill, manager: Manager) -> dict[str, str]:
    """Scene 3; the orders it leaves waiting, by name."""
    w = d.w
    orders = {"low": d.submit(LOW), "normal": d.submit(NORMAL),
              "by upstream": d.submit(NORMAL), "by person": d.submit(NORMAL)}
    if not d.listed(*orders.values()):
        d.scene("3 raised", [], ["the four orders were not seen waiting together"])
        return orders
    f = []
    answer = ask_priority(orders["by upstream"], HIGH)
    answered = set_priority(d.own(orders["by person"]), HIGH, manager.bearer)
    w.say(f"made high by the upstream: {answer}; by a Manager: {answered}")
    if not answer.get("accepted") or answered[0] != 200:
        f.append(f"the two changes were not both taken: {answer} {answered}")
    settle_until(w, lambda: all(w.levels[o][-1][1] == URGENT for o in orders.values()), 4 * RAISE_AFTER_S + 10)
    hold(w, RAISE_AFTER_S + RAISE_SLACK_S)
    for name, order in orders.items():
        seen = w.levels[order]
        w.say(f"{name}: {[(round(t - seen[0][0], 1), level, by) for t, level, by in seen]}")
        f += raises_verdict(name, seen, RAISE_AFTER_S)
    person = ("person", manager.id, "Manager")
    asked = {"low": [(0, 1), (1, 2), (2, 3)], "normal": [(1, 2), (2, 3)],
             "by upstream": [(1, 2), (2, 3)], "by person": [(1, 2), (2, 3)]}
    first = {"by upstream": ("upstream", None, None), "by person": person}
    for name, steps in asked.items():
        setters = [first.get(name, ("waiting", None, None))] + [("waiting", None, None)] * (len(steps) - 1)
        rows = priority_events(d.own(orders[name]))
        got = [((r["body"]["from"], r["body"]["to"]), (r["body"].get("by"), r["sub"], r["role"])) for r in rows]
        w.say(f"ledger, {name}: {got}")
        if got != list(zip(steps, setters)):
            f.append(f"the ledger holds {got} for {name}, not {list(zip(steps, setters))}")
    gone = [n for n, o in orders.items() if o in w.went]
    d.scene("3 raised", f, [f"{', '.join(gone)} went to a robot"] if gone else [])
    return orders


def scene_restarted(d: PolicyDrill, manager: Manager, orders: dict[str, str]) -> None:
    """Scene 4, with the orders of scene 3 urgent and one more."""
    w = d.w
    late = orders["late"] = d.submit(NORMAL)
    if not d.listed(late):
        return d.scene("4 restarted", [], ["the late order was not seen waiting"])
    f = []
    answered = set_priority(d.own(late), HIGH, manager.bearer)
    changed_at = time.time()
    if answered[0] != 200:
        f.append(f"the Manager's change was refused: {answered}")
    before = {n: w.levels[o][-1][1:] for n, o in orders.items()} | {"late": (HIGH, "person")}
    _, after = d.restart()
    settle_until(w, lambda: all(o in after.orders for o in orders.values()), 30)
    read = {n: after.orders.get(o, (None, None, None)) for n, o in orders.items()}
    w.say(f"the new run reads (level, set by, still waiting): {read}")
    f += after.failures()
    f += [f"the new run reads {n} at {read[n][:2]}, not {before[n]}" for n in orders if read[n][:2] != before[n]]
    raised = settle_until(w, lambda: w.levels[late][-1][1:] == (URGENT, "waiting"), RAISE_AFTER_S + 10)
    waited = w.levels[late][-1][0] - changed_at
    w.say(f"the late order: {w.levels[late][-1][1:]} {waited:.1f} s after the Manager's change")
    if not raised or abs(waited - RAISE_AFTER_S) > RAISE_SLACK_S:
        f.append(f"the late order was {'' if raised else 'not '}raised {waited:.1f} s after the change, not {RAISE_AFTER_S}")
    return d.scene("4 restarted", f)


def carried_out(d: PolicyDrill, order: str) -> list[str]:
    """Waits for the order to end, carried out by CONDUIT-02; what went wrong."""
    ends = d.settle({"the urgent order": order})
    d.open.remove(order)
    return [f"{n} {e}" for n, e in ends.items() if e != "ORDER_COMPLETED"]


def scene_floor(d: PolicyDrill) -> None:
    """Scene 8: CONDUIT-02 driven down to the low SoC, then asked for while it charges below the level."""
    w, name = d.w, "8 floor"
    low = applied()["charge"]["low_soc"]
    nodes = ["N3", "W1"]
    for i in range(20):
        if d.battery() <= low + 0.01:
            break
        d.settle({f"{C2} driven down": move(w, C2, nodes[i % 2])})
    d.fleet_log.mark()
    if not d.charging(300):
        return d.scene(name, [], [f"{C2}, at {d.battery():.3f}, did not charge again within 300 s"])
    asked_at = d.battery()
    order = d.submit(URGENT)
    if asked_at > RELEASE_SOC - PAST or not d.listed(order):
        return d.scene(name, [], [f"the order was not waiting with the charge below the level: asked at {asked_at:.3f}"])
    settle_until(w, lambda: bool(d.let_go()) or not d.at_charger(), 180)
    cut = d.let_go()
    w.say(f"asked for at {asked_at:.3f}, let go for work: {cut}")
    f = []
    if not cut:
        f.append(f"it was not let go: at {d.battery():.3f}, {w.robot[C2].get('status')}")
    elif not RELEASE_SOC - 0.001 <= cut[0][0] <= RELEASE_SOC + PAST:
        f.append(f"it was let go at {cut[0][0]:.3f}, not at {RELEASE_SOC}")
    return d.scene(name, f + carried_out(d, order))


def run_raise(d: PolicyDrill) -> int:
    w, policy = d.w, applied()
    wrong = [f"{key}.{rule}" for key, rules in POLICY.items() for rule, v in rules.items() if policy[key][rule] != v]
    if wrong:
        sys.exit(f"FAIL: the fleet's policy differs in {wrong}: --set-policy raise, then start the stack again")
    f = d.switch(False)
    if f or not d.charging(300):
        d.scene("3 raised", f, [f"{C2} never stood charging at K2 within 300 s"])
        return d.finish([])
    manager = Manager()
    try:
        orders = scene_raised(d, manager)
        scene_restarted(d, manager, orders)
    finally:
        manager.delete()

    f = d.past_and_watched()
    levels = {n: w.levels[o][-1][1:] for n, o in orders.items()}
    d.scene("5 raised, not cut", f, [] if set(levels.values()) == {(URGENT, "waiting")} and all(
        w.waits.get(o) for o in orders.values()) else [f"the orders were not all waiting, urgent by waiting: {levels}"])
    d.withdraw(*orders.values())

    f = d.switch(True)
    past = d.battery() >= RELEASE_SOC
    order = d.submit(URGENT, "W2")
    f += carried_out(d, order)
    end = time.monotonic() + WATCH_S / 2
    f += d.charges_on(lambda: time.monotonic() > end)
    d.scene("6 another robot", f, [] if past else [f"{C2} was at {d.battery():.3f}, below the level"])
    f = d.switch(False)

    asked_at = d.battery()
    order = d.submit(URGENT)
    settle_until(w, lambda: bool(d.let_go()), 15)
    cut = d.let_go()
    w.say(f"asked for at {asked_at:.3f}, let go for work: {cut}")
    if not cut:
        f.append("it was not let go within 15 s")
    works_from = policy["charge"]["release_for_work_soc"]
    f += carried_out(d, order)
    d.scene("7 cut", f, [] if RELEASE_SOC <= asked_at < works_from else [
        f"{C2} was asked for at {asked_at:.3f}, where the policy sets no urgent order apart"])
    scene_floor(d)
    return d.finish([])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    what = parser.add_mutually_exclusive_group(required=True)
    what.add_argument("--run", choices=("keep", "raise"), help="the scenes of the policy the stack is up with")
    what.add_argument("--set-policy", choices=("raise", "back"), help="promote the policy, or the one before it")
    parser.add_argument("--timeout", type=float, default=300, help="for each order, s")
    parser.add_argument("--sw-instance-id", default="",
                        help="the install the stack's fleet names (-SwInstanceId), if it was given one")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    if args.set_policy:
        return set_policy(args.set_policy)
    d = PolicyDrill(args)
    d.wait_for_robots()
    try:
        return {"keep": run_keep, "raise": run_raise}[args.run](d)
    finally:
        d.put_back()


if __name__ == "__main__":
    sys.exit(main())
