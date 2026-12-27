"""Where working robots' time goes in a recorded run (redis-cli --no-raw XRANGE dump).

Per frame, each robot with status Working is put in one class, weighted by the
time to the next frame (capped at 2 s):
  moving            |v| > 0.05 m/s
  stall:<variant>   standing under a robot_drive_stalled alarm (traffic_node,
                    traffic, traffic_ring, ...)
  unconfirmed       standing under SAFETY_FIELD_SET_UNCONFIRMED
  protective        standing under another Danger / Emergency alarm
  warning_field     standing under warning-field alarms only
  no_alarm          standing with no alarm of its own

Also counts how often working robots stood on a route and set off again: per
robot-hour on a route, the times a robot went from standing (|v| <= 0.05 m/s) to
moving after it had already moved on the same task, so leaving the place a task
starts at does not count. Each is split by what the stand showed: the fleet held
the robot paused, else it turned on the spot (its heading moved more than
TURNED_RAD), else neither, which is where waiting on traffic falls; each with the
median length of the stand. Where the frames carry the fleet's flow cap, it gives
the share of moving time spent under one.

Also lists the junction zones (taxonomy route) the standing stalled robots were
in or nearest to, and where each ring of waiting robots stood. Ends with the
traffic waits by case and by place (see traffic_cases.py).

usage: run_shares.py <dump> <overlay.json>
"""
import collections
import json
import math
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fleet_frames_from_redis import entries  # noqa: E402
from traffic_cases import Counter as TrafficCases  # noqa: E402

MOVE_V = 0.05
TURNED_RAD = 0.35
dump, overlay_path = sys.argv[1], sys.argv[2]


def text(v):
    return v.decode("utf-8", "replace") if isinstance(v, bytes) else v


overlay = json.load(open(overlay_path, encoding="utf-8"))
boxes = {}
for z in overlay["zones"]:
    if z.get("taxonomy") != "route":
        continue
    xs = [p[0] for p in z["polygon"]]
    ys = [p[1] for p in z["polygon"]]
    boxes[z["id"]] = (min(xs), min(ys), max(xs), max(ys))


def zone_at(x, y):
    """The junction zone holding the point, or the nearest one, with its distance in metres."""
    best, best_d = None, 1e9
    for zid, (x0, y0, x1, y1) in boxes.items():
        dx = max(x0 - x, 0.0, x - x1)
        dy = max(y0 - y, 0.0, y - y1)
        d = (dx * dx + dy * dy) ** 0.5
        if d < best_d:
            best, best_d = zid, d
    return best, best_d


frames = []
traffic = TrafficCases()
with open(dump, "rb") as fh:
    for _sid, fields in entries(fh):
        f = {text(k): v for k, v in fields.items()}
        if text(f.get("kind")) == "AlarmRaised":
            traffic.event(json.loads(text(f["payload"])))
        if text(f.get("kind")) != "Frame":
            continue
        frames.append(json.loads(text(f["payload"])))
        traffic.frame(frames[-1])
frames.sort(key=lambda fr: fr["wall_time_ms"])
print(f"frames {len(frames)}  span {(frames[-1]['wall_time_ms'] - frames[0]['wall_time_ms']) / 1000:.0f} s  "
      f"robots {len(frames[0]['robots'])}")

share = collections.Counter()
stall_zone = collections.Counter()
ring_seen = collections.OrderedDict()
working_s = 0.0
# Per robot on a route, on the task it drives: whether it has moved on it, and
# the stand it is in, if any.
drives = {}
stands = collections.defaultdict(list)
on_route_s = moving_s = capped_s = 0.0
for fr, nxt in zip(frames, frames[1:]):
    dt = min((nxt["wall_time_ms"] - fr["wall_time_ms"]) / 1000.0, 2.0)
    by_robot = collections.defaultdict(list)
    for a in fr.get("alarms", []):
        by_robot[a.get("source")].append(a)
    for r in fr["robots"]:
        if r.get("status") != "Working":
            continue
        working_s += dt
        moving = abs(r.get("velocity") or 0.0) > MOVE_V
        task = r.get("current_task")
        if task and r.get("route"):
            drive = drives.get(r["robot_id"])
            if drive is None or drive["task"] != task:
                drive = drives[r["robot_id"]] = {"task": task, "moved": False, "stand": None}
            on_route_s += dt
            theta = r.get("theta") or 0.0
            if moving:
                stand = drive["stand"]
                if drive["moved"] and stand:
                    kind = "paused" if stand["paused"] else "turned" if stand["turned"] else "neither"
                    stands[kind].append(stand["s"])
                drive["moved"], drive["stand"] = True, None
                moving_s += dt
                if r.get("speed_cap_mps") is not None:
                    capped_s += dt
            else:
                stand = drive["stand"]
                if stand is None:
                    stand = drive["stand"] = {"theta": theta, "turned": False, "paused": False, "s": 0.0}
                turn = math.remainder(theta - stand["theta"], math.tau)
                stand["turned"] |= abs(turn) > TURNED_RAD
                stand["paused"] |= bool(r.get("paused"))
                stand["s"] += dt
        if moving:
            share["moving"] += dt
            continue
        alarms = by_robot.get(r["robot_id"], [])
        stalls = [a for a in alarms if a.get("code") == "robot_drive_stalled"]
        if stalls:
            variant = (stalls[0].get("params") or {}).get("variant")
            share[f"stall:{variant}"] += dt
            zid, d = zone_at(r["x"], r["y"])
            stall_zone[(variant, zid if d < 15.0 else "elsewhere")] += dt
            if variant == "traffic_ring":
                key = (stalls[0].get("raised_at_ms"), (stalls[0].get("params") or {}).get("holders"))
                ring_seen.setdefault(key, []).append(
                    (fr["wall_time_ms"], r.get("serial_number") or r["robot_id"], r["x"], r["y"], zid, round(d, 1)))
        elif any(a.get("code") == "SAFETY_FIELD_SET_UNCONFIRMED" for a in alarms):
            share["unconfirmed"] += dt
        # The software protective field stops the robot at any grade: it starts as a Warning.
        elif any(a.get("grade") in ("Danger", "Emergency", "Critical")
                 or a.get("code") == "SAFETY_FIELD_SW_PROTECTIVE" for a in alarms):
            share["protective"] += dt
        elif alarms:
            share["warning_field"] += dt
        else:
            share["no_alarm"] += dt

print(f"working robot time {working_s:.0f} robot-s")
for name, secs in share.most_common():
    print(f"  {name:22s} {secs:9.0f} s  {100 * secs / working_s:5.1f} %")
if on_route_s:
    hours = on_route_s / 3600
    restarts = sum(len(v) for v in stands.values())
    print(f"on a route {on_route_s:.0f} robot-s  stood and set off again {restarts} times  "
          f"= {restarts / hours:.1f} per robot-hour  "
          f"moving under a flow cap {100 * capped_s / max(moving_s, 1e-9):.1f} % of {moving_s:.0f} s")
    for kind in ("neither", "turned", "paused"):
        lengths = stands.get(kind, [])
        median = statistics.median(lengths) if lengths else 0.0
        print(f"  {kind:8s} {len(lengths):6d}  = {len(lengths) / hours:6.1f} per robot-hour  "
              f"stand p50 {median:5.1f} s  total {sum(lengths):8.0f} s")
print("standing under a stall alarm, by junction zone within 15 m (top 15):")
for (variant, zid), secs in stall_zone.most_common(15):
    box = boxes.get(zid)
    print(f"  {variant:14s} {zid:14s} {secs:7.0f} s  {box if box else ''}")
print(f"ring alarms seen standing: {len(ring_seen)}")
for (raised, holders), rows in list(ring_seen.items())[:12]:
    first = rows[0]
    span = (rows[-1][0] - rows[0][0]) / 1000.0
    print(f"  raised_at {raised} seen {span:5.1f} s  {first[1]} at ({first[2]:.1f}, {first[3]:.1f}) "
          f"near {first[4]} ({first[5]} m) holders {holders}")
sys.stdout.reconfigure(encoding="utf-8")
print(traffic.report())
