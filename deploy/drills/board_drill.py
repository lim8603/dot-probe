"""The board drill: scenes that need a full site around them, on a mixed run that is under way.

  round      a robot of the site's own has something in its protective field while another is
             already on a route through it: ten seconds after it stopped, and not before,
             the other is sent round it and drives on, the field still breached
  elsewhere  a VDA 5050 robot comes back where it stood naming another map than the fleet's:
             an alarm says so, nobody drives into it, and a robot whose way leads through it
             waits and says for whom. A restart of the fleet changes nothing. Taken off the
             solution's robots, it is in nobody's way any more

    python deploy/drills/board_drill.py <run folder> --seed <seed folder> [--scenes round,elsewhere]
        [--solution BATT-100] -- <command that starts the fleet again>

The run folder is one that vda_mix.py's rosters, `vda-robot-serve --record record.jsonl` and
the stack run on: `roster.toml` (the bodies), `vda.toml` and `record.jsonl` are read there, and
what the drill saw is written to `board/` in it. The robots of a scene are chosen by what the
traffic offers, so a scene may not come about; it then reads NOT REACHED, never PASS.

`elsewhere` starts `vda-robot-serve` again, so every VDA robot loses the order it was on: judge
the run itself by what was recorded before this drill. robot-sim's collisions know nothing of
VDA robots; whether anybody drove into the one that names another map is judged here, by the
bodies, against the place it was started at.

Exit 0 = every scene chosen passed.
"""

import argparse
import collections
import json
import math
import pathlib
import re
import subprocess
import sys
import time
import tomllib
import urllib.request

from drive_limits_drill import SOLUTION, http
from fleet_restart_drill import sim_cause
from pio_step_drill import Stream

REPO = pathlib.Path(__file__).resolve().parents[2]
VDA_SERVE = REPO / "target" / "release" / "vda-robot-serve.exe"
# How long a robot stands before those behind it are sent round it, s. See ADR-105.
STOPPED_AFTER_S = 10.0
# How early and how late that may show in the frames: they and the robots' reports come some
# time after, and the robot sent round first has to let its task go.
ROUND_EARLY_S, ROUND_LATE_S = 1.0, 30.0
# How far a robot sent round drives before it counts as gone on, m.
GONE_ON_M = 5.0
MOVING_MPS, STANDS_MPS = 0.2, 0.05
# How far ahead of the one behind the robot to be stopped is, m: far enough for the ten
# seconds to pass before it is reached.
AHEAD_M = (12.0, 60.0)
TRIES = 6
FIELD, ELSEWHERE, STALLED = "SAFETY_FIELD_SW_PROTECTIVE", "VDA5050_MAP_NOT_ENABLED", "robot_drive_stalled"
OTHER_MAP = "another-floor"
# How long a robot is watched for somebody to wait for it, and again after a restart, s.
WAITED_FOR_S, AGAIN_S = 300, 120
PREFIX = "V-"


# ── the ways ───────────────────────────────────────────────────────────


class Ways:
    """The seed's nodes and links."""

    def __init__(self, overlay: dict):
        self.at = {n["id"]: (n["position"]["x"], n["position"]["y"]) for n in overlay["nodes"]}
        self.on = collections.defaultdict(list)
        for link in overlay["links"]:
            self.on[link["from"]].append(link["to"])

    def ahead(self, route: list[str], x: float, y: float) -> list[str]:
        """What is left of `route` for a robot at (`x`, `y`), from the node nearest it on."""
        known = [n for n in route if n in self.at]
        if not known:
            return []
        nearest = min(range(len(known)), key=lambda i: math.dist(self.at[known[i]], (x, y)))
        return known[nearest:]

    def leads(self, start: str, end: str, off: set[str]) -> bool:
        """Whether a way leads from `start` to `end` that keeps off the nodes `off`."""
        if end in off:
            return False
        seen, todo = {start}, [start]
        while todo:
            node = todo.pop()
            if node == end:
                return True
            for to in self.on[node]:
                if to not in seen and to not in off:
                    seen.add(to)
                    todo.append(to)
        return False


def behind(ways: Ways, robots: dict[str, dict], alarmed: set[str]) -> list[tuple[str, str]]:
    """The pairs (robot to stop, robot behind it) the traffic offers: the first of the site's
    own, both driving, the first on the second's way and a way round what it has left."""
    drives = {s: r for s, r in robots.items()
              if r.get("current_task") and r.get("route") and abs(r.get("velocity") or 0.0) > MOVING_MPS
              and r["robot_id"] not in alarmed}
    left = {s: ways.ahead(r["route"], r["x"], r["y"]) for s, r in drives.items()}
    found = []
    for first, r in drives.items():
        if first.startswith(PREFIX) or not left[first]:
            continue
        for second, other in drives.items():
            if second == first or left[first][0] not in left[second][1:]:
                continue
            apart = math.dist((r["x"], r["y"]), (other["x"], other["y"]))
            if AHEAD_M[0] <= apart <= AHEAD_M[1] and ways.leads(left[second][0], left[second][-1], set(left[first])):
                found.append((first, second))
    return found


def in_the_way(ways: Ways, robots: dict[str, dict], place: tuple[float, float]) -> list[str]:
    """The robots whose way leads through `place` with no way round it."""
    node = min(ways.at, key=lambda n: math.dist(ways.at[n], place))
    found = []
    for serial, r in robots.items():
        left = ways.ahead(r.get("route") or [], r["x"], r["y"]) if r.get("current_task") else []
        if node in left[1:] and not ways.leads(left[0], left[-1], {node}):
            found.append(serial)
    return found


# ── the bodies ─────────────────────────────────────────────────────────


def corners(x: float, y: float, theta: float, body: tuple[float, float]) -> list[tuple[float, float]]:
    cos, sin = math.cos(theta), math.sin(theta)
    return [(x + a * cos - b * sin, y + a * sin + b * cos)
            for a, b in ((sx * body[0] / 2, sy * body[1] / 2) for sx, sy in ((1, 1), (1, -1), (-1, -1), (-1, 1)))]


def overlap(p: list[tuple[float, float]], q: list[tuple[float, float]]) -> bool:
    """Whether two convex outlines share any ground: no edge of either parts them."""
    for shape in (p, q):
        for i, (x, y) in enumerate(shape):
            nx, ny = shape[(i + 1) % 4][1] - y, x - shape[(i + 1) % 4][0]
            a = [nx * u + ny * v for u, v in p]
            b = [nx * u + ny * v for u, v in q]
            if max(a) < min(b) or max(b) < min(a):
                return False
    return True


def bodies(roster: str) -> dict[str, tuple[float, float]]:
    """Each robot's length and width, m, by its serial in the roster seed_reference.py wrote."""
    found, serial = {}, None
    for line in roster.splitlines():
        if m := re.match(r"# (\S+) at \S+\s*$", line):
            serial = m[1]
        elif m := re.match(r"\s*body\s*=.*length_m\s*=\s*([\d.]+).*width_m\s*=\s*([\d.]+)", line):
            found[serial] = float(m[1]), float(m[2])
    return found


# ── what a scene is judged by ──────────────────────────────────────────


def judge_round(stopped_at: float | None, sent_round_at: float | None, gone_on: bool) -> tuple[list[str], str | None]:
    """What failed of the robot behind a stopped one, and why the try shows nothing. Sent
    round sooner than the fleet does for a stopped robot, it was for the traffic."""
    if stopped_at is None:
        return ["the robot did not stop for its field"], None
    if sent_round_at is None:
        return [], "nobody was sent round it"
    after = sent_round_at - stopped_at
    if after < STOPPED_AFTER_S - ROUND_EARLY_S:
        return [], f"another way was taken after {after:.0f} s, before the robot counts as stopped"
    failed = [f"it was sent round after {after:.0f} s"] if after > STOPPED_AFTER_S + ROUND_LATE_S else []
    if not gone_on:
        failed.append("sent round, it did not drive on")
    return failed, None


def judge_elsewhere(serial: str, alarm: dict | None, waits: list[dict], into: list[str]) -> tuple[list[str], str | None]:
    """What failed of a robot that names another map, by its `alarm`'s parameters, those of
    the alarms of robots that wait (`waits`) and who drove into it; and why it shows nothing."""
    failed = []
    if alarm is None:
        failed.append(f"no {ELSEWHERE} on {serial}")
    elif alarm.get("variant") != "elsewhere" or alarm.get("stands_on") != OTHER_MAP:
        failed.append(f"{ELSEWHERE} says {alarm}, not that it stands on {OTHER_MAP}")
    failed += [f"{other} drove into {serial}" for other in sorted(set(into))]
    told = f"{serial} (not_localized)"
    return failed, None if any(told in (w.get("stuck") or "") for w in waits) else f"nobody waited for {told}"


def without(assignments: list[dict], robot: str) -> list[dict]:
    """A solution's robot assignments with `robot` taken out."""
    return [{**a, "instances": [i for i in a["instances"] if i != robot]} for a in assignments]


# ── the rosters ────────────────────────────────────────────────────────


def last_states(record: pathlib.Path) -> dict[str, dict]:
    """The last state each VDA robot sent, by serial."""
    states = {}
    with record.open(encoding="utf-8", errors="replace") as lines:
        for line in lines:
            try:
                d = json.loads(line)
            except ValueError:
                # The record of a server that was killed may end in half a line.
                continue
            if d["way"] == "out" and d["topic"] == "state":
                states[d["robot"]] = d["message"]
    return states


def where_they_stood(roster: str, states: dict[str, dict], elsewhere: str | None, gone: str | None = None) -> str:
    """The VDA robots' roster with each where its last state had it, charged and laden as it
    was, `elsewhere` naming another map and `gone` left out."""
    out = []
    for block in re.split(r"(?m)^(?=\[\[robots\]\])", roster):
        if block.startswith("[[robots]]"):
            serial = tomllib.loads(block)["robots"][0]["serial_number"]
            if serial == gone:
                continue
            state = states.get(serial)
            if state and state.get("mobileRobotPosition"):
                p = state["mobileRobotPosition"]
                block = re.sub(r"(?m)^start = \{.*?map = ",
                               f"start = {{ x = {p['x']:.4f}, y = {p['y']:.4f}, theta = {p['theta']:.6f}, map = ", block)
                charge = state["powerSupply"].get("stateOfCharge")
                if charge is not None:
                    block = re.sub(r"(?m)^start_charge = .*$", f"start_charge = {charge:.3f}", block)
                if state.get("loads") and "start_loaded" not in block:
                    block = re.sub(r"(?m)^(start_charge = .*)$", r"\1\nstart_loaded = true", block)
            if serial == elsewhere:
                block = re.sub(r'(?m)^(start = .*map = )"[^"]*"', rf'\1"{OTHER_MAP}"', block)
                block = re.sub(r"(?m)^maps = .*$", f'maps = [{{ id = "{OTHER_MAP}", version = "1" }}]', block)
        out.append(block)
    return "".join(out)


# ── the run ────────────────────────────────────────────────────────────


def solution_token() -> str:
    return http("POST", f"{SOLUTION}/api/v1/auth/login",
                body={"username": "developer", "password": "developer"})["access_token"]


class Board:
    """The run's newest frame, and what the scenes do to it."""

    def __init__(self, args):
        self.args = args
        self.run = args.run
        self.out = args.run / "board"
        self.out.mkdir(exist_ok=True)
        self.ways = Ways(json.loads((args.seed / "overlay.json").read_text(encoding="utf-8")))
        self.bodies = bodies((args.run / "roster.toml").read_text(encoding="utf-8"))
        self.stream, self.frame, self.robots = Stream(), {}, {}
        self.started = time.monotonic()
        self.vda: subprocess.Popen | None = None
        self.parts = 0

    def say(self, what: str) -> None:
        line = f"{time.strftime('%H:%M:%S')} {what}"
        print(line, flush=True)
        with (self.out / "board.log").open("a", encoding="utf-8") as f:
            f.write(line + "\n")

    def until(self, holds, within: float, each=lambda: None) -> bool:
        """Takes the frames in until `holds`, calling `each` after every one."""
        deadline = time.monotonic() + within
        while time.monotonic() < deadline:
            for frame in self.stream.frames():
                if "robots" in frame:
                    self.frame = frame
                    self.robots = {r["serial_number"]: r for r in frame["robots"]}
                    each()
                    if holds():
                        return True
            time.sleep(0.3)
        return False

    def now(self) -> float:
        return self.frame["wall_time_ms"] / 1000

    def alarms(self, code: str) -> dict[str, dict]:
        """The parameters of each alarm `code` that stands, by the robot's id."""
        return {str(a["source"]): a.get("params") or {} for a in self.frame.get("alarms", []) if a["code"] == code}

    def serve_vda(self, elsewhere: str | None, gone: str | None = None) -> dict[str, dict]:
        """Starts the VDA robots again where they stood; their last states before."""
        subprocess.run(["taskkill", "/F", "/IM", VDA_SERVE.name], capture_output=True, check=False)
        time.sleep(0.5)
        newest = max([self.run / "record.jsonl", *self.out.glob("record-*.jsonl")], key=lambda p: p.stat().st_mtime)
        states = last_states(newest)
        self.parts += 1
        roster = self.out / f"vda-{self.parts}.toml"
        written = where_they_stood((self.run / "vda.toml").read_text(encoding="utf-8"), states, elsewhere, gone)
        roster.write_text(written, encoding="utf-8")
        self.vda = subprocess.Popen(
            [str(VDA_SERVE), str(roster), "--record", str(self.out / f"record-{self.parts}.jsonl")],
            stdout=(self.out / f"vda-{self.parts}.log").open("wb"), stderr=subprocess.STDOUT, cwd=REPO)
        time.sleep(3)
        if self.vda.poll() is not None:
            sys.exit(f"FAIL: vda-robot-serve ended with {self.vda.returncode}: see {self.out / f'vda-{self.parts}.log'}")
        return states


def one_round(b: Board) -> tuple[list[str], str | None]:
    """One robot stopped by its field with another behind it."""
    found: list[tuple[str, str]] = []

    def offered() -> bool:
        alarmed = {str(a["source"]) for a in b.frame.get("alarms", [])}
        found[:] = behind(b.ways, b.robots, alarmed)
        return bool(found)

    if not b.until(offered, 120):
        return [], "no robot drove behind another with a way round it"
    first, second = found[0]
    robot = b.robots[first]["robot_id"]
    before = list(b.robots[second]["route"])
    seen: dict[str, float] = {}
    at: dict[str, tuple[float, float]] = {}

    def look() -> None:
        r, other = b.robots[first], b.robots[second]
        if "stopped" not in seen:
            if robot in b.alarms(FIELD) and abs(r.get("velocity") or 0.0) < STANDS_MPS:
                seen["stopped"] = b.now()
                seen["node"] = b.ways.ahead(r.get("route") or before, r["x"], r["y"])[0]
        elif "round" not in seen:
            route = other.get("route") or []
            if route and route != before and seen["node"] not in b.ways.ahead(route, other["x"], other["y"]):
                seen["round"] = b.now()
                at["round"] = other["x"], other["y"]

    def gone_on() -> bool:
        other = b.robots[second]
        return "round" in seen and math.dist(at["round"], (other["x"], other["y"])) > GONE_ON_M

    b.say(f"{first} blocked by its field, {second} behind it")
    sim_cause(robot, "field_breach", {"field": "protective"})
    try:
        went = b.until(gone_on, STOPPED_AFTER_S + ROUND_LATE_S + 60, look)
    finally:
        sim_cause(robot, "field_breach", None)
    failed, gap = judge_round(seen.get("stopped"), seen.get("round"), went)
    b.say(f"{first} / {second}: {failed or gap or 'sent round it'}")
    return failed, gap


def round_stopped(b: Board) -> tuple[list[str], list[str]]:
    gaps = []
    for _ in range(TRIES):
        failed, gap = one_round(b)
        if not gap:
            return failed, []
        gaps.append(gap)
    return [], gaps


def elsewhere(b: Board) -> tuple[list[str], list[str]]:
    found: list[tuple[int, str]] = []

    def offered() -> bool:
        states = [(s, r) for s, r in b.robots.items()
                  if s.startswith(PREFIX) and r.get("carrying") != "present" and r.get("localized", True)]
        found[:] = sorted(((len(in_the_way(b.ways, {o: x for o, x in b.robots.items() if o != s}, (r["x"], r["y"]))), s)
                           for s, r in states), reverse=True)
        return bool(found) and found[0][0] > 0

    if not b.until(offered, 300):
        return [], ["no VDA robot stood where another has to pass"]
    serial = found[0][1]
    robot = b.robots[serial]["robot_id"]
    states = b.serve_vda(serial)
    p = states[serial]["mobileRobotPosition"]
    outline = corners(p["x"], p["y"], p["theta"], b.bodies[serial])
    b.say(f"{serial} stands at ({p['x']:.1f}, {p['y']:.1f}) and names {OTHER_MAP}")
    into: list[str] = []
    alarm: list[dict] = []
    waits: dict[str, dict] = {}

    def look() -> None:
        alarm[:] = [b.alarms(ELSEWHERE)[robot]] if robot in b.alarms(ELSEWHERE) else []
        for source, params in b.alarms(STALLED).items():
            if serial in (params.get("stuck") or ""):
                waits[source] = params
        for other, r in b.robots.items():
            if other != serial and r.get("localized", True) and other in b.bodies \
                    and math.dist((r["x"], r["y"]), (p["x"], p["y"])) < 5.0 \
                    and overlap(outline, corners(r["x"], r["y"], r["theta"], b.bodies[other])):
                into.append(other)

    b.until(lambda: bool(alarm and waits), WAITED_FOR_S, look)
    failed, gap = judge_elsewhere(serial, alarm[0] if alarm else None, list(waits.values()), into)
    b.say(f"before a restart: {failed or gap or 'kept off, and waited for'}")
    if gap:
        b.serve_vda(None)
        return failed, [gap]

    b.say("the fleet is killed and started again")
    alarm.clear()
    waits.clear()
    pid = next(int(x.split()[0]) for x in (REPO / "storages/local-stack/stack.pids").read_text(encoding="utf-8-sig").splitlines()
               if x.split()[1:] == ["fleet"])
    subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True, check=False)
    with (b.out / "restart.out").open("wb") as out:
        subprocess.run(b.args.restart, stdout=out, stderr=subprocess.STDOUT, check=False, cwd=REPO)
    b.until(lambda: bool(alarm and waits), WAITED_FOR_S, look)
    b.until(lambda: False, AGAIN_S, look)
    more, gap = judge_elsewhere(serial, alarm[0] if alarm else None, list(waits.values()), into)
    failed += [f"after a restart, {f}" for f in more]
    b.say(f"after it: {more or gap or 'the same'}")
    waiting = {s for s, r in b.robots.items() if r["robot_id"] in waits}
    since = {s: (b.robots[s]["x"], b.robots[s]["y"]) for s in waiting}

    solution = next(s for s in listed("solutions?page_size=100&filter[lifecycle]=live") if s["name"] == b.args.solution and s["lifecycle"] == "live")
    url = f"{SOLUTION}/api/v1/solutions/{solution['id']}/robot-assignments"
    try:
        put(url, without(solution["robot_assignments"], robot))
        b.say(f"{serial} is off the solution's robots")
        # Whoever takes a robot off the roster has taken it away.
        b.serve_vda(None, gone=serial)
        went = b.until(lambda: bool(waiting) and all(
            s in b.robots and math.dist(since[s], (b.robots[s]["x"], b.robots[s]["y"])) > GONE_ON_M for s in waiting), 180)
        if not went:
            failed.append(f"{', '.join(sorted(waiting)) or 'nobody'} did not go on with {serial} off the solution's robots")
    finally:
        put(url, solution["robot_assignments"])
        b.serve_vda(None)
        b.say(f"{serial} is one of the solution's robots again")
    return failed, [f"after a restart, {gap}"] if gap else []


def listed(what: str) -> list[dict]:
    answer = http("GET", f"{SOLUTION}/api/v1/{what}", solution_token())
    return answer if isinstance(answer, list) else answer.get("items") or answer.get("data") or []


def put(url: str, assignments: list[dict]) -> None:
    request = urllib.request.Request(url, data=json.dumps({"robot_assignments": assignments}).encode(), method="PUT",
                                     headers={"content-type": "application/json", "authorization": f"Bearer {solution_token()}"})
    with urllib.request.urlopen(request, timeout=30):
        pass


SCENES = {"round": round_stopped, "elsewhere": elsewhere}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("run", type=pathlib.Path)
    parser.add_argument("--seed", type=pathlib.Path, required=True)
    parser.add_argument("--solution", default="BATT-100")
    parser.add_argument("--scenes", type=lambda s: s.split(","), default=list(SCENES))
    parser.add_argument("restart", nargs="*", help="after `--`: the command that starts the fleet again")
    args = parser.parse_args()
    if unknown := set(args.scenes) - SCENES.keys():
        sys.exit(f"no scene {', '.join(sorted(unknown))}")
    if "elsewhere" in args.scenes and not args.restart:
        sys.exit("elsewhere starts the fleet again: give the command after `--`")
    b = Board(args)
    verdicts = []
    for name in args.scenes:
        b.say(f"── {name}")
        failed, gaps = SCENES[name](b)
        verdict = "FAIL" if failed else "NOT REACHED" if gaps else "PASS"
        verdicts.append(verdict)
        b.say(f"{verdict} {name}" + "".join(f"\n    {w}" for w in [*failed, *gaps]))
    return 0 if all(v == "PASS" for v in verdicts) else 1


if __name__ == "__main__":
    sys.exit(main())
