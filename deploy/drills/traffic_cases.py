"""Counts where robots stood on traffic in a recorded run, by case and by place.

A wait that keeps coming back at one place is a layout to change; a case met at
many places is a traffic rule to change. Two kinds of record are counted, off a
redis-cli --no-raw XRANGE dump of the run:

  stall      a robot_drive_stalled alarm over a traffic wait, read off the frames;
             the robots of one ring are one stall
  resolved   a robot_route_changed note of a wait the fleet ended itself, by
             sending a robot round or having it give way

A record names a case (`TC-NN`) only where the fleet could tell; the rest are
counted as unnamed. A place is a link, a node or a zone waited for. The column
`field` counts the records of a ring a robot stopped on its protective field
closes.

Told apart from both are the robots whose work came no nearer however often they were sent
aside or round (the alarm's variant `no_nearer`), with whom they met, and the robot sent round
most often: one sent many times with no such alarm stands for a wait nobody was told of.

usage: traffic_cases.py <dump>
"""
import collections
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fleet_frames_from_redis import entries  # noqa: E402

STALL_CODE = "robot_drive_stalled"
CHANGED_CODE = "robot_route_changed"
# The route changes that end a wait on traffic; the others answer a door or a
# switched-off link.
TRAFFIC_CHANGES = {"robots", "stopped", "gives_way"}
UNNAMED = "(unnamed)"
# How far apart two stretches of one ring's alarms still count as one stall.
RING_GAP_MS = 2000


def places(params):
    """The places `params` names: links, then the nodes no link of its ends at, then zones."""
    def listed(name):
        return [p for p in params.get(name, "").split(", ") if p]

    links = listed("link")
    ends = {link.split(" → ")[-1] for link in links}
    return ([f"link {link}" for link in links]
            + [f"node {node}" for node in listed("nodes") if node not in ends]
            + [f"zone {zone}" for zone in listed("zones")])


def is_traffic_stall(params):
    return str(params.get("variant", "")).startswith("traffic") or "case" in params


def richness(params):
    """How much a stall's values say: a case above a ring above a plain wait."""
    return ("case" in params, params.get("variant") == "traffic_ring")


class Counter:
    """Takes a run's frames and events in stream order and keeps only what it counts."""

    def __init__(self):
        # (robot, raised at) -> what its stall said, and when it was seen.
        self.stalls = {}
        self.changes = []
        # (robot, raised at) -> the robots that kept it from its way.
        self.no_nearer = {}
        self.sent_round = collections.Counter()

    def frame(self, frame):
        now = frame.get("wall_time_ms", 0)
        for alarm in frame.get("alarms", []):
            params = alarm.get("params") or {}
            if alarm.get("code") == STALL_CODE and params.get("variant") == "no_nearer":
                self.no_nearer[(alarm.get("source"), alarm.get("raised_at_ms"))] = params.get("holders", "")
            if alarm.get("code") != STALL_CODE or not is_traffic_stall(params):
                continue
            key = (alarm.get("source"), alarm.get("raised_at_ms"))
            stall = self.stalls.get(key)
            if stall is None:
                self.stalls[key] = {"params": params, "first": now, "last": now}
                continue
            stall["last"] = now
            # The latest of the fullest: a wait that turns into a ring is one.
            if richness(params) >= richness(stall["params"]):
                stall["params"] = params

    def event(self, event):
        if event.get("type") != "AlarmRaised" or event.get("alarm_code") != CHANGED_CODE:
            return
        params = event.get("params") or {}
        if params.get("variant") in TRAFFIC_CHANGES:
            self.changes.append(params)
            self.sent_round[event.get("source")] += 1

    def records(self):
        """Each record as (kind, params), the robots of one ring merged."""
        out = []
        rings = collections.defaultdict(list)
        for stall in self.stalls.values():
            if stall["params"].get("variant") == "traffic_ring":
                rings[stall["params"].get("ring")].append(stall)
            else:
                out.append(("stall", stall["params"]))
        for stalls in rings.values():
            stalls.sort(key=lambda s: s["first"])
            current, until = None, None
            for stall in stalls:
                if current is not None and stall["first"] <= until + RING_GAP_MS:
                    until = max(until, stall["last"])
                    if richness(stall["params"]) > richness(current):
                        current = stall["params"]
                    continue
                if current is not None:
                    out.append(("stall", current))
                current, until = stall["params"], stall["last"]
            out.append(("stall", current))
        out.extend(("resolved", params) for params in self.changes)
        return out

    def tables(self):
        """The case table and the place table, each a list of (name, counts), most first."""
        cases = collections.defaultdict(collections.Counter)
        where = collections.defaultdict(collections.Counter)
        for kind, params in self.records():
            rows = [cases[params.get("case", UNNAMED)]]
            rows += [where[place] for place in places(params) or ["(no place)"]]
            for row in rows:
                row["total"] += 1
                row[kind] += 1
                if params.get("protective_stop") == "true":
                    row["field"] += 1

        def ordered(table):
            return sorted(table.items(), key=lambda item: (-item[1]["total"], item[0]))

        return ordered(cases), ordered(where)

    def report(self):
        cases, where = self.tables()
        lines = []
        for title, rows in (("case", cases), ("place", where)):
            width = max([len(title)] + [len(name) for name, _ in rows])
            lines.append(f"traffic waits by {title}: {len(rows)}")
            if not rows:
                continue
            lines.append(f"  {title:{width}s} {'total':>6s} {'stall':>6s} {'resolved':>8s} {'field':>6s}")
            for name, row in rows:
                lines.append(f"  {name:{width}s} {row['total']:6d} {row['stall']:6d} "
                             f"{row['resolved']:8d} {row['field']:6d}")
        lines.append(f"robots whose work came no nearer: {len(self.no_nearer)}")
        lines += [f"  {robot} kept by {holders or 'nobody named'}" for (robot, _), holders in self.no_nearer.items()]
        for robot, times in self.sent_round.most_common(1):
            lines.append(f"sent round most often: {robot}, {times} times")
        return "\n".join(lines)


def read(lines):
    """The counter over a dump's lines."""
    counter = Counter()
    for _sid, fields in entries(lines):
        kind = fields.get(b"kind")
        if kind == b"Frame":
            counter.frame(json.loads(fields[b"payload"]))
        elif kind == b"AlarmRaised":
            counter.event(json.loads(fields[b"payload"]))
    return counter


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    with open(sys.argv[1], "rb") as dump:
        print(read(dump).report())


if __name__ == "__main__":
    main()
