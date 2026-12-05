"""The speed cap drill: one robot following another down a link, through the real Solution, fleet and robot-sim (ADR-103).

The fleet caps a robot held short of another's way so it comes to the end of
what it was let drive as the other clears the way, rather than drive there at
full speed, stand and set off again. The scene is the same in every run:

  follow   CONDUIT-01 stands at C1B and CONDUIT-02 at C3B, the ends of two of the
           curve seed's corners; CONDUIT-02 is sent to W1 and, 5 m on its way,
           CONDUIT-01 to N3: CONDUIT-01 is held short of the hub CH while
           CONDUIT-02 crosses it, then follows it down CH - N3, held short of
           N3 while CONDUIT-02 turns there for W1

A corner is a dead-end lane, which a robot inside holds whole both ways: no
robot follows another into one, so the scene follows out of them.

Each run is one seed of the site's speed cap and, for the alarm scenes, a
cause on the follower CONDUIT-01 that has it fail the cap (robot-sim
`speed_cap_unheeded`):

  --run off      seed -SpeedCap off: no robot is capped
  --run on       seed -SpeedCap on: the follower echoes a cap and its drive
                 limits name the fleet's traffic as what sets its speed
  --run echoed   seed -SpeedCap on, the follower echoes the cap and drives as
                 if it had none
  --run silent   seed -SpeedCap on, the follower neither holds nor echoes the cap

A run passes when both orders complete and the fleet's `traffic_speed_cap_unheeded`
stands only where it should: never on a robot that heeds its cap, with the cap
off or on; with the cap on, the follower echoes one and its speed limit names
`fleet_traffic`; on the follower put to fail it, of the variant `over_speed`
when it echoes the cap and of none when it does not. Each such alarm is listed
with its parameters and the robot's velocity and echoed cap in the frame it
stood up.

Each run reports, for each robot on its task: how often it stood and set off
again short of its destination (a stand = under 0.05 m/s for a second or more,
read off its pose), split by what the stand showed (paused by the fleet, turning
on the spot, neither), each stand's length, the caps it echoed, what set its
speed limit while it drove capped, the alarms raised, and how long the orders
took. A stand of 10 s or more is long enough for the robot's start warning
(10 s standstill by default): it is listed with how long the robot stood after
the robot ahead had cleared the way.

Needs the plaintext conduit stack (`run-local-stack.ps1 -Conduit -Plaintext
-NoPatrol -ResetLedger`) and the curve seed (`seed-protocol-port.ps1 -Plaintext
-Redraw -CurveDrill -WorkDone stay -DriveLimits -SpeedCap off|on`):

  python deploy/drills/speed_cap_drill.py --run off
"""

from __future__ import annotations

import argparse
import math
import sys
import time
from collections import Counter

from drive_limits_drill import FLEET_HTTP, http, token
from link_loss_drill import (
    C1, C2, NODES, ROBOT_SIM, World, home, hold, move, settle,
)

NODES.update({"CH": (19, 20), "C1B": (34, 9), "C3B": (32, 7)})
# The robot ahead and the one following it, and where each stands as the scene begins.
FRONT, FOLLOWER = C2, C1
PLACES = ((FOLLOWER, "C1B"), (FRONT, "C3B"))
# What each run seeds the site's speed cap with, and the cause it puts on the follower.
RUNS = {"off": ("off", None), "on": ("on", None),
        "echoed": ("on", "echoed"), "silent": ("on", "silent")}
# Under this a robot stands, m/s (the T8 baseline's threshold).
STANDING_MPS = 0.05
# A stand counts once it lasts this long, s: shorter is a pose report's jitter.
STAND_S = 1.0
# The window a speed is read over, s: a robot's pose changes every ~430 ms.
SPEED_WINDOW_S = 1.0
# A stand over which the heading changed more than this is a turn on the spot, rad.
TURN_RAD = 0.35
# How long a robot stands before it warns as it sets off, s (StartWarningConfig default).
WARNING_STANDSTILL_S = 10.0
# How far the robot ahead has driven before the follower is sent, m: sent at
# once, either may reach the hub first, and a follower that leads stands idle
# at N3 on the other's way to W1.
LEAD_M = 5.0
# How often the follower's drive limits are read while it is capped, s.
LIMITS_EVERY_S = 1.0
# The fleet's alarm on a robot that does not heed its flow cap.
UNHEEDED = "traffic_speed_cap_unheeded"


class Track(World):
    """The frames, with each robot's pose kept by the frame's wall time."""

    def __init__(self, still_s: float):
        super().__init__(still_s)
        # serial -> [(wall s, x, y, theta, task, paused, cap m/s)]
        self.track: dict[str, list[tuple]] = {}
        # Each unheeded alarm as it stood up: (wall s, serial, params, the
        # robot's velocity m/s and echoed cap m/s in that frame).
        self.unheeded: list[tuple] = []
        # Whether a frame with the robots has been taken: what the first one
        # stands stood before the drill.
        self.heard = False

    def take(self, t: float, frame: dict) -> None:
        before = set(self.standing)
        super().take(t, frame)
        wall = int(frame.get("wall_time_ms") or 0) / 1000.0
        if "robots" in frame and not self.heard:
            self.heard = True
        elif "robots" in frame:
            by_id = {str(r["robot_id"]): r for r in frame["robots"]}
            for a in frame.get("alarms", []):
                key = (a["source"], a["code"])
                if a["code"] == UNHEEDED and key not in before:
                    r = by_id.get(str(a["source"]), {})
                    self.unheeded.append((wall, self.name(str(a["source"])), a.get("params") or {},
                                          r.get("velocity"), r.get("speed_cap_mps")))
        for r in frame.get("robots", []):
            serial = r.get("serial_number")
            if serial in (C1, C2) and wall:
                self.track.setdefault(serial, []).append(
                    (wall, r["x"], r["y"], r["theta"], r.get("current_task"),
                     bool(r.get("paused")), r.get("speed_cap_mps")))


def speeds(samples: list[tuple]) -> list[tuple[float, float, float]]:
    """Each sample's (wall s, speed m/s, heading change rad) over the next `SPEED_WINDOW_S`."""
    out = []
    j = 0
    for i, s in enumerate(samples):
        j = max(j, i)
        while j + 1 < len(samples) and samples[j][0] - s[0] < SPEED_WINDOW_S:
            j += 1
        e = samples[j]
        dt = e[0] - s[0]
        if dt <= 0:
            continue
        turn = abs(math.atan2(math.sin(e[3] - s[3]), math.cos(e[3] - s[3])))
        out.append((s[0], math.hypot(e[1] - s[1], e[2] - s[2]) / dt, turn))
    return out


def stands(samples: list[tuple], ahead: list[tuple] | None) -> tuple[float | None, list[dict]]:
    """The robot's departure delay on its task and each stand it set off from again.

    `samples` are the robot's while on its task. A stand that runs to the last
    sample is where its task ended, not a stand. For each stand, `cleared_s` is
    how long the robot stood on after `ahead`'s robot last moved past 0.5 m away
    from where it was when the stand began; `None` with no robot ahead.

    A sample's speed is read over the `SPEED_WINDOW_S` after it, so the first
    sample read moving comes up to that window before the robot moves: a set
    off is read that much later.
    """
    sp = speeds(samples)
    if not sp:
        return None, []
    paused_at = {s[0]: s[5] for s in samples}
    pose_at = {s[0]: s for s in samples}
    start = sp[0][0]
    departed = next((t for t, v, _ in sp if v >= STANDING_MPS), None)
    out = []
    i = 0
    # Skip the departure: the robot standing before it first moves.
    while i < len(sp) and sp[i][1] < STANDING_MPS:
        i += 1
    while i < len(sp):
        if sp[i][1] >= STANDING_MPS:
            i += 1
            continue
        j = i
        while j < len(sp) and sp[j][1] < STANDING_MPS:
            j += 1
        if j == len(sp):
            break
        t0, t1 = sp[i][0], sp[j][0]
        set_off = t1 + SPEED_WINDOW_S
        if set_off - t0 >= STAND_S:
            first, last = pose_at[t0], pose_at[t1]
            turn = abs(math.atan2(math.sin(last[3] - first[3]), math.cos(last[3] - first[3])))
            kind = ("paused" if any(paused_at[t] for t in paused_at if t0 <= t <= t1)
                    else "turn" if turn > TURN_RAD else "held")
            cleared = None
            if ahead:
                origin = next((a for a in ahead if a[0] >= t0), None)
                if origin:
                    gone = next((a[0] for a in ahead
                                 if a[0] >= t0 and math.hypot(a[1] - origin[1], a[2] - origin[2]) > 0.5),
                                None)
                    cleared = set_off - gone if gone else None
            out.append({"at": t0, "s": set_off - t0, "kind": kind, "x": first[1], "y": first[2],
                        "cleared_s": cleared})
        i = j
    return (departed + SPEED_WINDOW_S - start if departed else None), out


def on_task(w: Track, serial: str, since: float, until: float) -> list[tuple]:
    """`serial`'s samples from wall `since` to `until` while it held a task."""
    return [s for s in w.track.get(serial, []) if since <= s[0] <= until and s[4]]


def verdict(run: str, w: Track, limits: Counter, follower: list[tuple]) -> list[str]:
    """What the run showed against what it should: no unheeded alarm on a robot
    that heeds its cap; with the cap on, the follower capped and its speed set
    by the fleet's traffic; the alarm's variant on the follower put to fail it
    (over_speed when it echoes the cap, none when it does not)."""
    f = []
    on_follower = [u for u in w.unheeded if u[1] == FOLLOWER]
    f += [f"{UNHEEDED} on {u[1]}, which heeds its cap" for u in w.unheeded if u[1] != FOLLOWER]
    capped = any(s[6] is not None for s in follower)
    if run == "off":
        f += [f"{UNHEEDED} on {FOLLOWER} with the cap off" for _ in on_follower]
        if capped:
            f.append(f"{FOLLOWER} echoed a cap with the site's cap off")
    elif run == "on":
        f += [f"{UNHEEDED} on {FOLLOWER}, which heeds its cap" for _ in on_follower]
        if not capped:
            f.append(f"{FOLLOWER} echoed no cap")
        if not any(source == "fleet_traffic" for source, _ in limits):
            f.append(f"{FOLLOWER}'s speed limit never named fleet_traffic")
    else:
        want = "over_speed" if run == "echoed" else None
        if not on_follower:
            f.append(f"no {UNHEEDED} on {FOLLOWER}")
        elif on_follower[0][2].get("variant") != want:
            f.append(f"{UNHEEDED} on {FOLLOWER} of variant {on_follower[0][2].get('variant')}, not {want}")
    return f


def put_cause(serial_id: str, mode: str | None) -> None:
    url = f"{ROBOT_SIM}/robots/{serial_id}/causes/speed_cap_unheeded"
    if mode:
        http("PUT", url, token(), {"mode": mode})
    else:
        http("DELETE", url, token())


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--run", choices=sorted(RUNS), required=True)
    parser.add_argument("--timeout", type=float, default=300, help="for each order, s")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)
    want_cap, fault = RUNS[args.run]
    bearer = token()
    applied = http("GET", f"{FLEET_HTTP}/policy/applied", bearer)["policy"]
    seeded = (applied.get("traffic") or {}).get("speed_cap")
    if seeded != want_cap:
        sys.exit(f"FAIL: the fleet's speed cap is {seeded}, the run wants {want_cap}: "
                 f"seed -Redraw -SpeedCap {want_cap}")
    w = Track(still_s=1e9)

    def ready() -> bool:
        return (all(s in w.robot for s in (C1, C2))
                and not any(w.robot[s].get("current_task") for s in (C1, C2)))

    deadline = time.monotonic() + 30
    while time.monotonic() < deadline and not ready():
        w.pump()
        time.sleep(0.5)
    if not ready():
        sys.exit("FAIL: the robots do not stand idle: seed -WorkDone stay and start the stack with -ResetLedger")
    standing = [who for who, _ in w.standing_of(UNHEEDED)]
    if standing:
        sys.exit(f"FAIL: {UNHEEDED} stands on {', '.join(standing)} from before, and the fleet caps it no "
                 "more until it connects anew: restart the stack")
    away = home(w, args.timeout)
    if away:
        sys.exit(f"FAIL: {'; '.join(away)}: the scene starts from the wait nodes W1 and W2")
    for serial, node in PLACES:
        ends = settle(w, {f"{serial} to {node}": move(w, serial, node)}, args.timeout)
        if any(e != "ORDER_COMPLETED" for e in ends.values()):
            sys.exit(f"FAIL: {serial} did not reach {node}: {ends}")
    hold(w, 3.0)
    misplaced = [f"{s} at {w.where(s)}" for s, n in PLACES if not w.at(s, n)]
    if misplaced:
        sys.exit(f"FAIL: {'; '.join(misplaced)}: the scene starts from C1B and C3B")
    follower_id = w.robot_id(FOLLOWER)
    if fault:
        put_cause(follower_id, fault)
        w.say(f"{FOLLOWER} put to fail the speed cap: {fault}")
    raised_from = len(w.raised)
    limits: Counter = Counter()
    decels: set = set()
    last_read = [0.0]

    def read_limits() -> None:
        if time.monotonic() - last_read[0] < LIMITS_EVERY_S:
            return
        last_read[0] = time.monotonic()
        if w.robot.get(FOLLOWER, {}).get("speed_cap_mps") is None and not fault:
            return
        reported = http("GET", f"{FLEET_HTTP}/robots/{follower_id}/drive-limits", bearer).get("reported") or {}
        speed = next((a for a in reported.get("axes", []) if a.get("axis") == "speed_mps"), None)
        if speed:
            limits[(speed["source"], round(speed["value"], 2))] += 1
        for axis in reported.get("axes", []):
            if axis.get("axis") in ("decel_mps2", "jerk_mps3"):
                decels.add((axis["axis"], axis["source"], round(axis["value"], 2)))

    try:
        since = time.time()
        began = time.monotonic()
        lead = move(w, FRONT, "W1")
        start = (w.robot[FRONT]["x"], w.robot[FRONT]["y"])
        while time.monotonic() - began < args.timeout:
            w.pump()
            r = w.robot[FRONT]
            if math.hypot(r["x"] - start[0], r["y"] - start[1]) >= LEAD_M:
                break
            time.sleep(0.2)
        follow = move(w, FOLLOWER, "N3")
        ends = settle(w, {"front": lead, "follow": follow}, args.timeout, during=read_limits)
        took = time.monotonic() - began
        until = time.time()
        hold(w, 2.0)
    finally:
        if fault:
            put_cause(follower_id, None)
            w.say(f"{FOLLOWER}'s cause fixed")
    raised = w.raised[raised_from:]
    ahead = on_task(w, FRONT, since, until)
    report = [f"run {args.run}: speed cap {seeded}, fault {fault or 'none'}; orders {ends}, {took:.1f} s"]
    for serial, others in ((FRONT, None), (FOLLOWER, ahead)):
        samples = on_task(w, serial, since, until)
        departure, found = stands(samples, others)
        kinds = Counter(s["kind"] for s in found)
        caps = sorted({round(s[6], 2) for s in samples if s[6] is not None})
        report.append(f"{serial}: {len(found)} restart(s) {dict(kinds)}; departure "
                      f"{departure if departure is None else round(departure, 1)} s; caps echoed {caps or 'none'}; "
                      f"{sum(1 for s in samples if s[6] is not None)} of {len(samples)} frames capped")
        for s in found:
            long_ = " LONG (start warning)" if s["s"] >= WARNING_STANDSTILL_S else ""
            cleared = ("" if s["cleared_s"] is None or s["kind"] != "held"
                       else f", stood {s['cleared_s']:.1f} s after the robot ahead moved off")
            report.append(f"  stand {s['kind']} {s['s']:.1f} s at ({s['x']:.1f}, {s['y']:.1f}){cleared}{long_}")
    report.append(f"{FOLLOWER} speed limit while capped: {dict(limits) or 'never read capped'}; "
                  f"decel and jerk {sorted(decels) or 'none read'}")
    for wall, who, params, velocity, cap in w.unheeded:
        stamp = time.strftime('%H:%M:%S', time.localtime(wall))
        report.append(f"  {UNHEEDED} on {who} at {stamp}: {params}, velocity {velocity}, echoed cap {cap}")
    codes = Counter(code for _, _, code, _ in raised)
    report.append(f"alarms raised: {dict(codes) or 'none'}")
    for t, who, code, grade in raised:
        report.append(f"  {t:6.1f} s {who} {code} {grade}")
    f = verdict(args.run, w, limits, on_task(w, FOLLOWER, since, until))
    f += [f"{name} {state}" for name, state in ends.items() if state != "ORDER_COMPLETED"]
    away = home(w, args.timeout)
    if away:
        report.append(f"back home: {'; '.join(away)}")
    report.append(f"verdict: {'PASS' if not f else 'FAIL ' + '; '.join(f)}")
    print("\n".join(report))
    return 0


if __name__ == "__main__":
    sys.exit(main())
