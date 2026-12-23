"""The link switch-off drill: a link switched off ahead of a driving robot through the real Solution, fleet and robot-sim (ADR-068).

A link is switched off the way a site does for a repair, as an operational
override on the live solution (`PUT /solutions/{id}/overrides/link/L-N1-N3`),
while CONDUIT-01 is on its way over it from W2 to N3 on the curve seed; the
fleet takes it at once. Three scenes, each read off the fleet's frames (Redis):

  1 ahead     switched off as CONDUIT-01 sets off from W2, far from the link:
              its move is cancelled and sent out again on a route the graph
              still has (round by CH), it never drives on the link, the order
              completes and no passing is noted
  2 on it     switched off once CONDUIT-01 is 3 m into the link: it drives on
              to N3, the order completes, and the fleet notes the passing once
              on the timeline (robot_passed_switched_off, naming N1 and N3)
  3 back on   the override cleared, the link is routed over and driven again

Through every scene no robot touches another (robot-sim's collisions) and no
passing is noted on CONDUIT-02, which waits at W1 throughout. The override is
cleared after each scene and before the drill starts, so a run that stopped
half way leaves no link off for the next.

Needs the plaintext conduit stack, its order ledger emptied, after the curve seed
went live with robots that wait where their work ended:

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill -WorkDone stay
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger
  python deploy/drills/link_switch_off_drill.py

The drill neither starts nor stops the stack. The robots must stand idle when it
starts; it sends them to their wait nodes, CONDUIT-01 to W2 and CONDUIT-02 to W1,
and each scene starts from there. Exit 0 = every expectation held.
"""

import argparse
import math
import sys
import time
import urllib.error
from collections import defaultdict

from drive_limits_drill import SOLUTION, http, token
from link_loss_drill import (AT_M, C1, C2, HOME_ORDER, NODES, SEED_SOLUTION, World, collisions,
                             home, items, move, settle)

# The link switched off, as the seed names it, and its ends.
LINK = ("N1", "N3")
LINK_ID = "L-N1-N3"
PASSED = "robot_passed_switched_off"
COMPLETED = "ORDER_COMPLETED"
# Nearer a link's end nodes than this, a robot stands at the node, not on the link, m.
OFF_NODE_M = 1.0
# Further from the link's centre line than this, a robot is beside it, m.
BESIDE_M = 0.5
# Scene 1 switches the link off only while CONDUIT-01 is at least this far short
# of N1, well past its stopping distance, m.
FAR_M = 3.0
# Scene 2 switches the link off once CONDUIT-01 is this far into it, m.
INTO_M = 3.0


def crosses(route, a: str, b: str) -> bool:
    """Whether `route` (node ids in order) runs over the link from `a` to `b`."""
    return any(x == a and y == b for x, y in zip(route, route[1:]))


def into(at: tuple[float, float], a: str, b: str) -> float:
    """How far `at` is along the link from `a` towards `b`, m; negative short of `a`."""
    (ax, ay), (bx, by) = NODES[a], NODES[b]
    length = math.hypot(bx - ax, by - ay)
    return ((at[0] - ax) * (bx - ax) + (at[1] - ay) * (by - ay)) / length


def on_link(at: tuple[float, float], a: str, b: str) -> bool:
    """Whether `at` is on the link from `a` to `b`, clear of both its nodes."""
    (ax, ay), (bx, by) = NODES[a], NODES[b]
    length = math.hypot(bx - ax, by - ay)
    along = into(at, a, b)
    beside = abs((at[0] - ax) * (by - ay) - (at[1] - ay) * (bx - ax)) / length
    return beside <= BESIDE_M and OFF_NODE_M < along < length - OFF_NODE_M


class SwitchWorld(World):
    """The world, with each robot's track, the routes it was sent on and the
    passings the fleet noted."""

    def __init__(self, still_s: float):
        super().__init__(still_s)
        # serial -> (t, x, y, task) for each frame.
        self.track: dict[str, list[tuple[float, float, float, str | None]]] = defaultdict(list)
        # serial -> (t, task, route) each time the route or its task changes.
        self.routes: dict[str, list[tuple[float, str | None, tuple[str, ...]]]] = defaultdict(list)
        # (t, serial, params) for each passing the fleet noted.
        self.passed: list[tuple[float, str, dict]] = []

    def take(self, t: float, frame: dict) -> None:
        super().take(t, frame)
        for r in frame.get("robots", []):
            serial = r.get("serial_number")
            if not serial:
                continue
            task = r.get("current_task")
            task = str(task) if task else None
            self.track[serial].append((t, r["x"], r["y"], task))
            route = tuple(r.get("route") or ())
            seen = self.routes[serial]
            if route and (not seen or seen[-1][1:] != (task, route)):
                seen.append((t, task, route))
        for event in frame.get("events", []):
            if event.get("kind") == "AlarmRaised" and event.get("code") == PASSED:
                serial = self.name(str(event.get("robot_id")))
                self.passed.append((t, serial, event.get("params") or {}))
                self.say(f"{serial}: {PASSED} {event.get('params')}")


class Mark:
    """Where CONDUIT-01's records stood, and the task it was on, as a scene's
    switch came."""

    def __init__(self, w: SwitchWorld):
        self.track = len(w.track[C1])
        self.routes = len(w.routes[C1])
        self.passed = len(w.passed)
        task = w.robot.get(C1, {}).get("current_task")
        self.task = str(task) if task else None


def since(w: SwitchWorld, mark: Mark):
    """CONDUIT-01's track, its routes and its passings since `mark`."""
    return (w.track[C1][mark.track:], w.routes[C1][mark.routes:],
            [p for _, s, p in w.passed[mark.passed:] if s == C1])


def turned_off(w: SwitchWorld, mark: Mark, end: str) -> list[str]:
    """What went wrong in scene 1: the robot must be replanned off the link.

    A replan is read off the route, not the task: the fleet sends the cancelled
    task out again as its next attempt, under the same id. Every route the robot
    is sent on once the link is off keeps off it.
    """
    track, routes, passed = since(w, mark)
    f = [] if end == COMPLETED else [f"the move ended {end}"]
    f += [f"{C1} drove on {LINK_ID} at ({x:.1f}, {y:.1f}), {t:.1f} s"
          for t, x, y, _ in track if on_link((x, y), *LINK)][:1]
    f += [f"{C1} routed over {LINK_ID} after the switch: {list(route)}"
          for _, _, route in routes if crosses(route, *LINK)]
    if not routes:
        f.append(f"{C1} was sent on no new route after the switch: no replan")
    f += ended_short(track)
    if passed:
        f.append(f"{PASSED} noted {len(passed)} time(s) on a robot far from the link: {passed}")
    return f


def drove_on(w: SwitchWorld, mark: Mark, end: str) -> list[str]:
    """What went wrong in scene 2: the robot must drive on and be noted once."""
    track, _, passed = since(w, mark)
    f = [] if end == COMPLETED else [f"the move ended {end}"]
    if len(passed) != 1:
        f.append(f"{PASSED} noted {len(passed)} times, not once: {passed}")
    f += [f"{PASSED} names {p.get('from')} -> {p.get('to')}, not {LINK[0]} -> {LINK[1]}"
          for p in passed if (p.get("from"), p.get("to")) != LINK]
    return f + ended_short(track)


def ended_short(track) -> list[str]:
    """The robot's move ended away from N3, where it was sent: a completed order
    alone does not say where it stands."""
    if not track:
        return [f"{C1} was not seen after the switch"]
    _, x, y, _ = track[-1]
    n3 = NODES[LINK[1]]
    if math.hypot(x - n3[0], y - n3[1]) > AT_M:
        return [f"{C1} ended at ({x:.1f}, {y:.1f}), not at {LINK[1]}"]
    return []


def back_on(w: SwitchWorld, mark: Mark, end: str) -> list[str]:
    """What went wrong in scene 3: the link switched on again is routed over again."""
    track, routes, passed = since(w, mark)
    f = [] if end == COMPLETED else [f"the move ended {end}"]
    if not any(crosses(route, *LINK) for _, _, route in routes):
        f.append(f"{C1} was not routed over {LINK_ID} again: {[list(r) for _, _, r in routes]}")
    if not any(on_link((x, y), *LINK) for _, x, y, _ in track):
        f.append(f"{C1} did not drive on {LINK_ID} again")
    if passed:
        f.append(f"{PASSED} noted with the link on: {passed}")
    return f


def bearer() -> str:
    return http("POST", f"{SOLUTION}/api/v1/auth/login",
                body={"username": "developer", "password": "developer"})["access_token"]


def live_solution() -> str:
    live = [s for s in items(http("GET", f"{SOLUTION}/api/v1/solutions?page_size=100&filter[lifecycle]=live", bearer()))
            if s.get("name") == SEED_SOLUTION and s.get("lifecycle") == "live"
            and str(s.get("state", "")).startswith("Running")]
    if not live:
        sys.exit(f"FAIL: no running live {SEED_SOLUTION}: seed it first")
    return live[0]["id"]


class Override:
    """The link's operational override on the live solution. Each call logs in
    afresh: the drill outlasts a token."""

    def __init__(self, w: SwitchWorld, solution: str):
        self.w = w
        self.url = f"{SOLUTION}/api/v1/solutions/{solution}/overrides/link/{LINK_ID}"

    def off(self) -> None:
        http("PUT", self.url, bearer(), {"enabled": False, "reason": "link switch-off drill"})
        self.w.say(f"{LINK_ID} switched off")

    def clear(self) -> None:
        try:
            http("DELETE", self.url, bearer())
        except urllib.error.HTTPError as e:
            if e.code != 404:
                raise
        self.w.say(f"{LINK_ID} override cleared")


def pump_until(w: SwitchWorld, done, timeout_s: float) -> bool:
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        w.pump()
        if done():
            return True
        time.sleep(0.1)
    return False


def at(w: SwitchWorld) -> tuple[float, float]:
    r = w.robot[C1]
    return r["x"], r["y"]


def routed_over(w: SwitchWorld) -> bool:
    r = w.robot.get(C1, {})
    return bool(r.get("current_task")) and crosses(r.get("route") or [], *LINK)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--timeout", type=float, default=180, help="for each order, s")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    touched_before = len(collisions(token()))
    w = SwitchWorld(still_s=60)
    link = Override(w, live_solution())
    link.clear()

    def ready() -> bool:
        return (all(s in w.robot for s in (C1, C2))
                and not any(w.robot[s].get("current_task") for s in (C1, C2)))

    if not pump_until(w, ready, 30):
        busy = {s: w.robot.get(s, {}).get("current_task") for s in (C1, C2)}
        sys.exit(f"FAIL: the robots do not stand idle ({busy}): "
                 "seed -WorkDone stay and start the stack with -ResetLedger")
    results: list[tuple[str, list[str]]] = []

    def scene(name: str, failures: list[str]) -> None:
        results.append((name, failures))
        w.say(f"scene {name}: {'PASS' if not failures else 'FAIL ' + '; '.join(failures)}")

    def send(until, why: str) -> tuple[str | None, list[str]]:
        """Sends CONDUIT-01 from W2 to N3 and pumps until `until` holds; the order,
        or what went wrong."""
        order = move(w, C1, LINK[1])
        if not pump_until(w, lambda: routed_over(w), 15):
            return order, [f"{C1} was not routed over {LINK_ID}: {w.robot[C1].get('route')}"]
        if not pump_until(w, until, args.timeout):
            return order, [f"{C1} never came {why}: at ({at(w)[0]:.1f}, {at(w)[1]:.1f})"]
        return order, []

    # 1 ahead: switched off as the robot sets off, far short of the link.
    f = home(w, args.timeout, HOME_ORDER)
    order, wrong = send(lambda: w.robot[C1].get("current_task") is not None, "under way")
    f += wrong
    if not wrong:
        short = math.dist(at(w), NODES[LINK[0]])
        w.say(f"{C1} {short:.1f} m short of {LINK[0]}")
        if short < FAR_M:
            f.append(f"{C1} only {short:.1f} m short of {LINK[0]} at the switch, not {FAR_M} m")
        mark = Mark(w)
        link.off()
        end = settle(w, {C1: order}, args.timeout)[C1]
        f += turned_off(w, mark, end)
    link.clear()
    scene("1 ahead", f)

    # 2 on it: switched off once the robot is well onto the link.
    f = home(w, args.timeout, HOME_ORDER)
    order, wrong = send(lambda: on_link(at(w), *LINK) and into(at(w), *LINK) >= INTO_M,
                        f"{INTO_M} m into {LINK_ID}")
    f += wrong
    if not wrong:
        w.say(f"{C1} {into(at(w), *LINK):.1f} m into {LINK_ID}")
        mark = Mark(w)
        link.off()
        end = settle(w, {C1: order}, args.timeout)[C1]
        f += drove_on(w, mark, end)
    link.clear()
    scene("2 on it", f)

    # 3 back on: the override cleared, the link is routed over again.
    f = home(w, args.timeout, HOME_ORDER)
    mark = Mark(w)
    order, wrong = send(lambda: True, "under way")
    f += wrong
    end = settle(w, {C1: order}, args.timeout)[C1]
    f += back_on(w, mark, end)
    f += home(w, args.timeout, HOME_ORDER)
    scene("3 back on", f)

    others = [(t, s, p) for t, s, p in w.passed if s != C1]
    if others:
        results.append(("no other passing", [f"{PASSED} on another robot: {others}"]))
    touched = collisions(token())[touched_before:]
    if touched:
        results.append(("no collisions", [f"{len(touched)} collision(s): {touched}"]))
    print()
    for name, failures in results:
        print(f"{name}: {'PASS' if not failures else 'FAIL'}")
        for failure in failures:
            print(f"  - {failure}")
    return 0 if all(not failures for _, failures in results) else 1


if __name__ == "__main__":
    sys.exit(main())
