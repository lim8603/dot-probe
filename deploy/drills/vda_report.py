"""Reads what virtual VDA 5050 robots recorded (`vda-robot-serve --record`) and says how their fleet treated them.

    python deploy/drills/vda_report.py <record.jsonl> [--from <epoch s>] [--to <epoch s>] \\
        [--wait 60] [--restart <epoch s>] [--robots]

It knows the standard and not the fleet: an order is done when the robot has no node and
no edge of it left and every action has ended, whatever the fleet made of that.

  orders     taken, done, canceled, cleared by the robot for a mode a person turned it to,
             and left under way at the end, with how long the done ones took
  refused    the errors by which a robot refused a message, and what else it reported
  waits      times longer than `--wait` s in which a robot had nodes left and none
             released: it stood for want of the fleet's word. A pause in between
             ends one, and is listed by itself
  pauses     by whom: `fleet` when a startPause was under way or done as it began,
             `panel` otherwise
  actions    the instant actions by type and the status they came to
  links      connections lost, and the longest time until the robot was back
  restart    with the time the fleet was killed: how long each robot took to be back,
             and what became of the order it had

`--robots` adds a line to a robot. Exits 1 when an order was left under way for longer
than `--wait` s without news, or a robot was not back at the end.
"""

import argparse
import collections
import json
import pathlib
import statistics
import sys

ENDED = ("FINISHED", "FAILED")
# The modes a robot clears its order for.
CLEARING = ("MANUAL", "STARTUP", "SERVICE", "TEACH_IN")


class Robot:
    """One robot's record, read in the order it was written."""

    def __init__(self, name: str, wait_ms: int):
        self.name = name
        self.wait_ms = wait_ms
        self.taken = {}  # order id -> when it was first in a state
        self.done = {}  # order id -> when nothing of it was left
        self.canceled = set()
        self.cleared = set()
        self.order_messages = 0
        self.lost_messages = 0
        self.errors = collections.Counter()
        self.actions = {}  # action id -> (type, status)
        self.waits = []  # (from, to, order id, node)
        self.pauses = []  # [from, to or None, by]
        self.breaks = []  # [from, back or None]
        self.last = None  # the last state
        self.last_at = None
        self.waiting = None  # (since, order id, node)
        self.held_errors = set()

    def read(self, line: dict) -> None:
        at, way, topic, message = line["at"], line["way"], line["topic"], line["message"]
        if way == "link":
            # Dial after dial fails while the broker is away: one break.
            if not self.breaks or self.breaks[-1][1] is not None:
                self.breaks.append([at, None])
        elif way == "lost":
            self.lost_messages += 1
        elif way == "in" and topic == "order":
            self.order_messages += 1
        elif way == "out" and topic == "connection":
            if message["connectionState"] == "ONLINE" and self.breaks and self.breaks[-1][1] is None:
                self.breaks[-1][1] = at
        elif way == "out" and topic == "state":
            self.state(at, message)

    def state(self, at: int, state: dict) -> None:
        order = state["orderId"]
        actions = state["actionStates"]
        ahead = state["nodeStates"]
        if order and order not in self.taken:
            self.taken[order] = at
        for action in state["instantActionStates"]:
            before = self.actions.get(action["actionId"], (None, None))[1]
            self.actions[action["actionId"]] = (action["actionType"], action["actionStatus"])
            if action["actionType"] == "cancelOrder" and action["actionStatus"] == "FINISHED" != before:
                self.canceled.add(order)
        nothing_left = self.nothing_left(state)
        if state["operatingMode"] in CLEARING and self.last is not None and self.last["orderId"] == order \
                and not self.nothing_left(self.last) and order not in self.canceled:
            self.cleared.add(order)
        if order in self.cleared:
            pass
        elif order and nothing_left:
            self.done.setdefault(order, at)
        elif order in self.done:
            # An update gave a done order more to do.
            del self.done[order]

        # The same error stays from state to state; it counts once each time it comes.
        errors = {(e["errorType"], json.dumps(e.get("errorReferences"), sort_keys=True)) for e in state["errors"]}
        self.errors.update(kind for kind, _ in errors - self.held_errors)
        self.held_errors = errors

        if state["paused"] and (not self.pauses or self.pauses[-1][1] is not None):
            by_fleet = any(a["actionType"] == "startPause" and a["actionStatus"] == "FINISHED"
                           and self.was(a["actionId"]) != "FINISHED"
                           for a in state["instantActionStates"])
            self.pauses.append([at, None, "fleet" if by_fleet else "panel"])
        elif not state["paused"] and self.pauses and self.pauses[-1][1] is None:
            self.pauses[-1][1] = at

        stands_for_word = bool(ahead) and not any(n["released"] for n in ahead) and not state["paused"] \
            and not state["driving"] and all(a["actionStatus"] in (*ENDED, "WAITING") for a in actions)
        where = (order, ahead[0]["nodeId"]) if stands_for_word else None
        if self.waiting and self.waiting[1:] != where:
            self.end_wait(at)
        if where and not self.waiting:
            self.waiting = (at, *where)
        self.last, self.last_at = state, at

    @staticmethod
    def nothing_left(state: dict) -> bool:
        return not state["nodeStates"] and not state["edgeStates"] and all(
            a["actionStatus"] in ENDED for a in state["actionStates"])

    def was(self, action_id: str) -> str | None:
        """The status an instant action had in the state before."""
        if self.last is None:
            return None
        return next((a["actionStatus"] for a in self.last["instantActionStates"]
                     if a["actionId"] == action_id), None)

    def end_wait(self, at: int) -> None:
        since, order, node = self.waiting
        if at - since > self.wait_ms:
            self.waits.append((since, at, order, node))
        self.waiting = None

    def close(self, end: int) -> None:
        if self.waiting:
            self.end_wait(end)

    def under_way(self) -> list[str]:
        """The orders taken and never seen through: the last one, or one another took
        the place of."""
        return [o for o in self.taken if o not in self.done and o not in self.cleared]


def read(lines, wait_ms: int, start: float | None = None, end: float | None = None) -> tuple[dict, int, int]:
    """The robots of a record by name, with the times of its first and last line, ms."""
    robots, first, last = {}, None, None
    for line in lines:
        if not line.strip():
            continue
        try:
            line = json.loads(line)
        except ValueError:
            # A process killed as it wrote leaves half a line.
            continue
        if (start and line["at"] < start * 1000) or (end and line["at"] > end * 1000):
            continue
        first, last = first or line["at"], line["at"]
        robots.setdefault(line["robot"], Robot(line["robot"], wait_ms)).read(line)
    for robot in robots.values():
        robot.close(last)
    return robots, first or 0, last or 0


def seconds(ms: float) -> str:
    return f"{ms / 1000:.0f} s"


def spread(values: list[float]) -> str:
    if not values:
        return "none"
    values = sorted(values)
    return f"median {seconds(statistics.median(values))}, longest {seconds(values[-1])}"


def after_restart(robot: Robot, killed: int) -> tuple[int | None, str]:
    """How long after `killed` the robot was back, ms, and what became of the order it
    had."""
    broke = next((b for b in robot.breaks if b[0] >= killed), None)
    if broke is None:
        return None, "never lost its broker"
    had = [o for o, at in robot.taken.items() if at < killed and robot.done.get(o, killed) >= killed]
    if broke[1] is None:
        return None, "not back"
    if not had:
        return broke[1] - killed, "had no order"
    order = had[-1]
    if order in robot.canceled:
        became = "canceled"
    elif order in robot.cleared:
        became = "cleared"
    elif order in robot.done:
        became = "done"
    else:
        became = "still under way"
    return broke[1] - killed, became


def report(robots: dict, first: int, last: int, killed: float | None, each: bool) -> tuple[str, bool]:
    out = [f"{len(robots)} robots over {seconds(last - first)}"]
    every = list(robots.values())
    taken = sum(len(r.taken) for r in every)
    canceled = sum(len(r.canceled) for r in every)
    cleared = sum(len(r.cleared) for r in every)
    took = [r.done[o] - r.taken[o] for r in every for o in r.done if o not in r.canceled]
    open_orders = [(r.name, o) for r in every for o in r.under_way()]
    out.append(f"orders     {taken} taken · {len(took)} done ({spread(took)}) · {canceled} canceled · "
               f"{cleared} cleared · {len(open_orders)} under way at the end")
    messages, lost = sum(r.order_messages for r in every), sum(r.lost_messages for r in every)
    out.append(f"           {messages} order messages, {messages / taken:.1f} to an order" if taken else
               f"           {messages} order messages")
    if lost:
        out.append(f"           {lost} more were lost on the way, as the roster has it")

    errors = sum((r.errors for r in every), collections.Counter())
    out.append("errors     " + (" · ".join(f"{k} {n}" for k, n in errors.most_common()) or "none"))
    waits = sorted(((b - a, r.name, order, node) for r in every for a, b, order, node in r.waits), reverse=True)
    out.append(f"waits      {len(waits)} longer than {seconds(every[0].wait_ms if every else 0)}")
    out += [f"           {seconds(ms)} {name} for {node} of {order}" for ms, name, order, node in waits[:10]]
    for by in ("fleet", "panel"):
        pauses = [(b or last) - a for r in every for a, b, who in r.pauses if who == by]
        out.append(f"pauses     {by}: {len(pauses)} ({spread(pauses)})")
    actions = collections.Counter(a for r in every for a in r.actions.values())
    out.append("actions    " + (" · ".join(f"{t} {s} {n}" for (t, s), n in sorted(actions.items())) or "none"))
    breaks = [(b or last) - a for r in every for a, b in r.breaks]
    away = [r.name for r in every if r.breaks and r.breaks[-1][1] is None]
    out.append(f"links      {len(breaks)} lost, back after {spread(breaks)}"
               + (f" · not back: {', '.join(away)}" if away else ""))
    if killed:
        fates = {r.name: after_restart(r, int(killed * 1000)) for r in every}
        back = [ms for ms, _ in fates.values() if ms is not None]
        what = collections.Counter(became for _, became in fates.values())
        out.append(f"restart    {len(back)} of {len(every)} back, {spread(back)} after the kill · orders: "
                   + " · ".join(f"{k} {n}" for k, n in what.most_common()))
    if each:
        out += [f"  {r.name:12} {len(r.taken)} taken {len(r.done)} done {len(r.canceled)} canceled · "
                f"{len(r.waits)} waits · {len(r.pauses)} pauses · {len(r.breaks)} breaks · {dict(r.errors)}"
                for r in sorted(every, key=lambda r: r.name)]
    # News is any state with an event in it.
    silent = [(r.name, o) for r in every for o in r.under_way()[-1:]
              if o == r.last["orderId"] and last - r.last_at > r.wait_ms]
    out += [f"STUCK      {name}: {order} without news for longer than the wait" for name, order in silent]
    return "\n".join(out), not (silent or away)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("record", type=pathlib.Path)
    parser.add_argument("--from", dest="start", type=float, help="leaves out what came before, epoch s")
    parser.add_argument("--to", dest="end", type=float, help="leaves out what came after, epoch s")
    parser.add_argument("--wait", type=float, default=60.0, help="the shortest wait worth listing, s")
    parser.add_argument("--restart", type=float, help="when the fleet was killed, epoch s")
    parser.add_argument("--robots", action="store_true", help="a line to a robot")
    args = parser.parse_args()
    with args.record.open(encoding="utf-8") as lines:
        robots, first, last = read(lines, int(args.wait * 1000), args.start, args.end)
    if not robots:
        print("the record holds nothing of that time", file=sys.stderr)
        return 1
    text, well = report(robots, first, last, args.restart, args.robots)
    print(text)
    return 0 if well else 1


if __name__ == "__main__":
    sys.exit(main())
