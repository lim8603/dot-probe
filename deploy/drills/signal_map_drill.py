"""The signal map from a wireless field laid in robot-sim to the cells and dead zones the fleet
answers, through the real Solution, fleet and robot-sim (ADR-110).

The field `deploy/robot-sim/signal-shade.toml` has the link fade out for seven metres of the lane
between N1 and N3, and read weak on the way from N3 to W1. CONDUIT-02 drives through both, there
and back, until its link has dropped at the same end of the shade three times. The fleet then says:

  - each drop where it was: it begins and ends within 3 m of the shade
  - the shade a dead zone, with the drops counted in it, and no dead zone anywhere else
  - the weak stretch weak or bad, not dead, and the ways around the wait nodes good
  - the new dead zone once on its timeline
  - no robot_comms_lost for a fade shorter than the offline threshold

Seed as payload_identity_drill.py says, and start the stack with the field and a map that is added
to every minute instead of every ten:

  $env:FLEET_SIGNAL_MAP_MINUTES = "1"
  powershell -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol
      -RobotModels scan-fork.toml,scan-conveyor.toml -Signal deploy/robot-sim/signal-shade.toml
  python deploy/drills/signal_map_drill.py [--trips 3]

Drops from before the drill are left out by when they began, and a dead zone the map knew already is
not told of again. Exit 0 = every expectation held.
"""

import argparse
import subprocess
import sys
import time
import tomllib

import payload_identity_drill as base
from drive_limits_drill import FLEET_HTTP
from payload_identity_drill import CONVEYOR, FORK, Stopped, World, http, token
from robot_sim_orders import REPO, move

FIELD = REPO / "deploy" / "robot-sim" / "signal-shade.toml"
# How far from the shade a drop may begin or end, m: a report's way at full speed, and the link
# comes back 3 dB above where it dropped.
NEAR_M = 3.0
# Where nothing shades the link: round the wait nodes, m.
CLEAR_M = 2.5
DEAD_ZONE = "signal_dead_zone_found"
# The map is added to each minute and the same question has the same answer for another, s.
READ_ANEW_S = 135


def shades(field: str) -> list[dict]:
    """The shadows of a field, the deepest first."""
    return sorted(tomllib.loads(field).get("shadow", []), key=lambda s: -s["loss_db"])


def within(shade: dict, x: float, y: float, margin: float = 0.0) -> bool:
    return (shade["min_x"] - margin <= x <= shade["max_x"] + margin
            and shade["min_y"] - margin <= y <= shade["max_y"] + margin)


def judge_drops(drops: list[dict], dead: dict, wanted: int) -> list[str]:
    """What failed of the drops: as many as trips at least, each at the shade."""
    failed = [] if len(drops) >= wanted else [f"{len(drops)} drops are told of, not {wanted}"]
    for d in drops:
        for end in ("from", "to"):
            x, y = d[f"{end}_x"], d[f"{end}_y"]
            if not within(dead, x, y, NEAR_M):
                failed.append(f"a drop's {end} is at ({x:.1f}, {y:.1f}), away from the shade")
    return failed


def judge_zones(zones: list[dict], dead: dict) -> list[str]:
    """What failed of the dead zones: one at least, all of them the shade, drops counted."""
    if not zones:
        return ["no dead zone is told of"]
    failed = [f"a dead zone is told of at ({z['x']:.1f}, {z['y']:.1f}), away from the shade"
              for z in zones if not within(dead, z["x"], z["y"], NEAR_M)]
    if not any(z["drops"] for z in zones):
        failed.append("no dead zone has a drop")
    return failed


def judge_cells(cells: list[dict], dead: dict, weak: dict, clear: list[tuple[float, float]]) -> list[str]:
    """What failed of the cells' grades, in the weak stretch and where nothing shades the link."""
    inside = [c["grade"] for c in cells if within(weak, c["x"], c["y"], -0.5)]
    failed = []
    if not inside:
        failed.append("no cell is told of in the weak stretch")
    elif not set(inside) & {"weak", "bad"}:
        failed.append(f"the weak stretch reads {sorted(set(inside))}")
    if "dead" in inside:
        failed.append("the weak stretch reads dead")
    for x, y in clear:
        near = {c["grade"] for c in cells if abs(c["x"] - x) < CLEAR_M and abs(c["y"] - y) < CLEAR_M}
        if near - {"good"} or not near:
            failed.append(f"round ({x:.0f}, {y:.0f}) reads {sorted(near)}, not good")
    return failed


def ask(what: str) -> dict:
    return http("GET", f"{FLEET_HTTP}/signal/{what}?days=1&medium=wifi", token())


def found_zones(since_ms: int) -> int:
    """How many dead zones the timeline says were found since."""
    rows = http("GET", f"{FLEET_HTTP}/timeline/list?limit=500", token())["rows"]
    return sum(r["code"] == DEAD_ZONE and r["wall_ms"] >= since_ms for r in rows)


def run(w: World, trips: int) -> None:
    dead, weak = shades(FIELD.read_text(encoding="utf-8"))
    since_ms = round(time.time() * 1000)
    window = ask("cells")["window"]
    w.need("the map is added to every minute", window["every_secs"] == 60, window)
    known = ask("zones")["zones"]
    for trip in range(trips):
        for node in ("N1", "W1"):
            end = w.ended(move(w, CONVEYOR, node), 180)
            w.need(f"trip {trip + 1} came to {node}", end.get("state") == "ORDER_COMPLETED", end.get("state"))
    lost = {k for k in w.raised if k.endswith("robot_comms_lost")}
    w.check("no fade is told as a lost robot", not lost, lost)
    w.say(f"the map is read anew in {READ_ANEW_S} s")
    time.sleep(READ_ANEW_S)
    drops = [d for d in ask("drops")["drops"] if d["started_ms"] >= since_ms]
    zones, cells = ask("zones")["zones"], ask("cells")["cells"]
    for d in drops:
        w.say(f"drop of {d['duration_ms'] / 1000:.1f} s from ({d['from_x']:.1f}, {d['from_y']:.1f}) to ({d['to_x']:.1f}, {d['to_y']:.1f})")
    for z in zones:
        w.say(f"dead zone at ({z['x']:.1f}, {z['y']:.1f}): {z['area_m2']:.0f} m², {z['drops']} drops, {z['low_dbm']} dBm")
    clear = [base.WAIT_NODES["W1"]]
    for what, failed in (("the drops are at the shade", judge_drops(drops, dead, 2 * trips)),
                         ("the shade is the dead zone", judge_zones(zones, dead)),
                         ("the grades are the field's", judge_cells(cells, dead, weak, clear))):
        w.check(what, not failed, "; ".join(failed))
    new = found_zones(since_ms)
    w.check("a new dead zone is on the timeline once, a known one not again", new == (not known),
            f"{new} found, {len(known)} known before")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--trips", type=int, default=3, help="how often the robot drives there and back")
    args = parser.parse_args()
    w = World()
    if not w.wait("both robots are there", lambda: {FORK, CONVEYOR} <= w.robots.keys(), 30):
        return 1
    try:
        run(w, args.trips)
    except Stopped as e:
        w.say(f"the run stops here: {e}")
    finally:
        w.upstream.stop()
    print("PASS" if not w.failed else f"FAILED {len(w.failed)}: " + "; ".join(w.failed))
    return 1 if w.failed else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as e:
        sys.exit(f"FAIL: {e} {e.stderr}")
