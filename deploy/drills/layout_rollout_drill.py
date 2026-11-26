"""The layout rollout drill: a fleet hands its robots a new layout end to end through the real Solution, fleet and robot-sim (ADR-087).

Two scenes on the curve seed, both robots of robot-sim running the robot
server's fleet link:

  1 connect   each robot fetched the layout the fleet names at its handover and
              switched it on, both the same; CONDUIT-01 is sent to the wait node
              W2 at (3, 23) and back to N1 on it
  2 redraw    the live solution is redrawn the way a site would, with W2 moved
              1 m west to (2, 23) (seed -MovedWaitNode): the same node id at
              other coordinates. The fleet reserves the new world and tells the
              robots its layout as next; each robot fetches it and keeps it off,
              the fleet swaps the world in once both hold it, and each robot
              then switches it on. CONDUIT-01 sent to W2 again stands at
              (2, 23): it drives by the new layout

Through both scenes no robot touches another (robot-sim's collisions) and no
robot_layout_not_taken is raised: no robot is left on a layout the fleet no
longer runs.

The order of scene 2 is read off the logs, all stamped by the host's one clock:
the fleet's `InitFleet reserved its world` (fleet.log) comes before its
`reserved world swapped in`, each robot's `received layout` line (robot-sim.log)
before the swap, and the robot's `switched layout ... on` after it. A robot that
still holds the layout, as it does the one it last had on when the drill runs
again straight after a run, switches it on without receiving it.

Needs the plaintext conduit stack, its order ledger emptied, after the curve seed
went live with robots that wait where their work ended and W2 where it stands:

  powershell -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill -WorkDone stay
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -ResetLedger
  python deploy/drills/layout_rollout_drill.py

The drill neither starts nor stops the stack. It redraws the solution itself
(scene 2) and leaves it live with W2 moved: a run after it seeds again as above
first. The robots must stand idle when it starts, with no robot_capability_missing
standing: a model that declares a capability the robots do not report, as one a
charge drill's seed declared once did, keeps work from them. Between the scenes CONDUIT-02
waits at W1, off CONDUIT-01's way and drawn alike by both layouts, and CONDUIT-01
at N1, which both draw alike too, so neither stands off the new one as the world
swaps. Not both at their start nodes: a robot standing idle in the work area is
pushed out of the zone whenever the other waits on it (ADR-097), and the two
would chase each other off N1 and N3. Exit 0 = every expectation held.
"""

import argparse
import math
import re
import subprocess
import sys
import time
from datetime import datetime

from drive_limits_drill import FLEET_HTTP, http, token
from link_loss_drill import AT_M, C1, C2, World, collisions, home, move, settle
from robot_sim_orders import REPO, STACK

# Where the robots wait between the scenes, in the order they are sent there.
HOMES = ((C2, "W1"), (C1, "N1"))
SEED = REPO / "deploy" / "seed-protocol-port.ps1"
SEED_FLAGS = ["-Plaintext", "-Redraw", "-CurveDrill", "-WorkDone", "stay"]
# Where W2 stands on the seed and on the redrawn one.
W2_BEFORE, W2_MOVED = (3.0, 23.0), (2.0, 23.0)
NOT_TAKEN = "robot_layout_not_taken"
CAPABILITY_MISSING = "robot_capability_missing"
# How long the robots' switch lines are read for once the fleet swapped the world
# in, s: each robot writes its line on its next state frame, a heartbeat at most.
SWITCH_WAIT_S = 30
ANSI = re.compile(r"\x1b\[[0-9;]*m")


class Logs:
    """robot-sim's layout lines and the fleet's swaps written after the mark."""

    LAYOUT = re.compile(r"^(\S+?)Z .*fleet link: robot (\S+) (received|switched) layout (\S+) ")
    RESERVE = re.compile(r"^(\S+?)Z .*InitFleet reserved its world")
    SWAP = re.compile(r"^(\S+?)Z .*reserved world swapped in")

    def __init__(self):
        self.robot = STACK / "robot-sim.log"
        self.fleet = STACK / "fleet.log"
        self.at = {self.robot: 0, self.fleet: 0}

    def mark(self) -> None:
        self.at = {path: path.stat().st_size for path in self.at}

    def _lines(self, path) -> list[str]:
        with path.open("rb") as f:
            f.seek(self.at[path])
            text = f.read().decode("utf-8", errors="replace")
        return [ANSI.sub("", line) for line in text.splitlines()]

    @staticmethod
    def _when(stamp: str) -> datetime:
        return datetime.fromisoformat(stamp[:26])

    def layouts(self) -> list[tuple[datetime, str, str, str]]:
        """Each layout line as (UTC time, robot id, received | switched, hash)."""
        return [(self._when(m.group(1)), m.group(2), m.group(3), m.group(4))
                for m in map(self.LAYOUT.match, self._lines(self.robot)) if m]

    def reservations(self) -> list[datetime]:
        return [self._when(m.group(1)) for m in map(self.RESERVE.match, self._lines(self.fleet)) if m]

    def swaps(self) -> list[datetime]:
        return [self._when(m.group(1)) for m in map(self.SWAP.match, self._lines(self.fleet)) if m]


def first(lines, robot: str, what: str, layout: str) -> datetime | None:
    return next((t for t, r, w, h in lines if r == robot and w == what and h == layout), None)


def last_on(lines, robot: str) -> str | None:
    on = [h for _, r, w, h in lines if r == robot and w == "switched"]
    return on[-1] if on else None


def one_new_layout(on: dict[str, str | None], before: str | None) -> bool:
    """Whether every robot in `on` (serial -> layout last switched on) has one
    layout on, the same for all, and not `before`."""
    layouts = set(on.values())
    return None not in layouts and len(layouts) == 1 and before not in layouts


def switched_after_swap(logs: Logs, ids: dict[str, str], before: str | None, wait_s: float,
                        pump=lambda: None):
    """The layout lines, the fleet's swaps and the layout each robot (serial -> id)
    last switched on, read again until the fleet logged a swap and every robot
    switched one new layout on, or `wait_s` runs out.

    A robot logs its switch on its first state frame after the swap reaches it, a
    moment after the fleet logs the swap: read once, a rollout that went right
    fails on the slower robot.
    """
    end = time.monotonic() + wait_s
    while True:
        lines, swaps = logs.layouts(), logs.swaps()
        on = {serial: last_on(lines, robot) for serial, robot in ids.items()}
        if (swaps and one_new_layout(on, before)) or time.monotonic() >= end:
            return lines, swaps, on
        pump()
        time.sleep(0.2)


def rollout_order(w: World, lines, reservations: list[datetime], swapped: datetime,
                  robots: dict[str, tuple[str, str]]) -> list[str]:
    """What went wrong in the order of a rollout: the fleet reserves the new world
    before it swaps it in, and each robot in `robots` (serial -> id, layout)
    switches the layout on only once the world is swapped in, having received it
    before then.

    A robot need not fetch a layout it still holds: the one it last had on stays
    held until the fleet's next notice, so a world swapped back to it straight
    away is switched on without a fetch.
    """
    f = []
    if not any(t < swapped for t in reservations):
        f.append("the fleet swapped the world in without reserving it first")
    for serial, (robot, layout) in robots.items():
        got = first(lines, robot, "received", layout)
        switched = first(lines, robot, "switched", layout)
        stamp = lambda t: "-" if t is None else f"{t:%H:%M:%S.%f}"  # noqa: E731
        w.say(f"{serial}: received {stamp(got) if got else 'none, held already'}, "
              f"fleet swapped {stamp(swapped)}, switched on {stamp(switched)}")
        if switched is None or switched < swapped:
            f.append(f"{serial} switched the new layout on at {stamp(switched)}, not after the swap")
        if got is not None and not got < swapped:
            f.append(f"{serial} received the new layout at {stamp(got)}, after the swap")
    return f


def stands_at(w: World, serial: str, at: tuple[float, float]) -> bool:
    r = w.robot[serial]
    return math.hypot(r["x"] - at[0], r["y"] - at[1]) <= AT_M


def to_w2(w: World, timeout_s: float, at: tuple[float, float], other: tuple[float, float]) -> list[str]:
    """Sends CONDUIT-01 to W2 and back to N1; what went wrong."""
    f = []
    end = settle(w, {C1: move(w, C1, "W2")}, timeout_s)[C1]
    if end != "ORDER_COMPLETED":
        return [f"{C1} to W2: {end}"]
    r = w.robot[C1]
    w.say(f"{C1} stands at ({r['x']:.2f}, {r['y']:.2f})")
    if not stands_at(w, C1, at) or stands_at(w, C1, other):
        f.append(f"{C1} at W2 stands at ({r['x']:.2f}, {r['y']:.2f}), not {at}")
    return f + home(w, timeout_s, HOMES)


def missing_capabilities(w: World) -> list[str]:
    """Each robot a capability the seed's model declares is missing on: the seed
    and the robots robot-sim runs do not match, and the drill would judge a fleet
    that keeps work from them."""
    return [f"{serial} does not report {params.get('capabilities', '?')}"
            for serial, params in w.standing_of(CAPABILITY_MISSING)]


def not_taken(w: World, raised_from: int) -> list[str]:
    return [f"{NOT_TAKEN} raised on {s} at {t:.1f} s"
            for t, s, code, _ in w.raised[raised_from:] if code == NOT_TAKEN]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--timeout", type=float, default=180, help="for each order, s")
    parser.add_argument("--swap-timeout", type=float, default=300,
                        help="for the redrawn world to swap in, s")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    bearer = token()
    w = World(still_s=60)
    logs = Logs()
    touched_before = len(collisions(bearer))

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
    missing = missing_capabilities(w)
    if missing:
        sys.exit(f"FAIL: {CAPABILITY_MISSING} stands: {'; '.join(missing)}. The seed's model "
                 "declares what the robots are not fitted with: seed again as below")
    ids = {s: w.robot_id(s) for s in (C1, C2)}
    results: list[tuple[str, list[str]]] = []

    def scene(name: str, failures: list[str]) -> None:
        results.append((name, failures))
        w.say(f"scene {name}: {'PASS' if not failures else 'FAIL ' + '; '.join(failures)}")

    # 1 connect: the layout each robot switched on since the stack started.
    f = []
    since_start = logs.layouts()
    on = {s: last_on(since_start, ids[s]) for s in (C1, C2)}
    w.say(f"switched on: {on}")
    if None in on.values() or len(set(on.values())) != 1:
        f.append(f"the robots did not both switch one layout on: {on}")
    before = http("GET", f"{FLEET_HTTP}/world", bearer)
    w.say(f"world {before.get('current_hash')}, reserved {before.get('reserved')}")
    raised_from = len(w.raised)
    f += home(w, args.timeout, HOMES)
    f += to_w2(w, args.timeout, W2_BEFORE, W2_MOVED)
    f += not_taken(w, raised_from)
    scene("1 connect", f)
    layout_before = on[C1]

    # 2 redraw: W2 moved, the fleet reserves, the robots fetch, the world swaps
    # in and the robots switch the new layout on.
    f = []
    logs.mark()
    raised_from = len(w.raised)
    w.say("redrawing the solution with W2 moved")
    seed = subprocess.run(["powershell", "-ExecutionPolicy", "Bypass", "-File", str(SEED),
                           *SEED_FLAGS, "-MovedWaitNode"], capture_output=True, text=True,
                          encoding="utf-8", errors="replace")
    if seed.returncode != 0:
        sys.exit(f"FAIL: the redraw failed: {seed.stdout[-2000:]}{seed.stderr[-2000:]}")
    deadline = time.monotonic() + args.swap_timeout
    now = before
    swapped = False
    while time.monotonic() < deadline:
        w.pump()
        now = http("GET", f"{FLEET_HTTP}/world", bearer)
        if now.get("current_hash") != before.get("current_hash") and not now.get("reserved"):
            swapped = True
            break
        time.sleep(0.5)
    else:
        f.append(f"the redrawn world did not swap in within {args.swap_timeout:.0f} s: {now}")
    w.say(f"world {now.get('current_hash')}")
    lines, swaps, new = switched_after_swap(logs, ids, layout_before,
                                            SWITCH_WAIT_S if swapped else 0, w.pump)
    w.say(f"switched on: {new}")
    if not one_new_layout(new, layout_before):
        f.append(f"the robots did not both switch a new layout on: {new}")
    elif not swaps:
        f.append("the fleet logged no swap of a reserved world")
    else:
        f += rollout_order(w, lines, logs.reservations(), swaps[-1], {s: (ids[s], new[s]) for s in (C1, C2)})
    f += to_w2(w, args.timeout, W2_MOVED, W2_BEFORE)
    f += not_taken(w, raised_from)
    scene("2 redraw", f)

    touched = collisions(bearer)[touched_before:]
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
