"""Checks what vda_report.py reads out of a robot's record.

    python deploy/drills/tests/test_vda_report.py
"""

import importlib.util
import json
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("vda_report", HERE.parent / "vda_report.py")
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)


def line(at: float, way: str, topic: str, message=None, robot: str = "R1") -> str:
    return json.dumps({"at": int(at * 1000), "robot": robot, "way": way, "topic": topic, "message": message})


def state(at: float, order: str = "", ahead=(), driving=False, paused=False, actions=(), instants=(),
          errors=(), robot: str = "R1", mode: str = "AUTOMATIC") -> str:
    """`ahead` is (node, released) pairs; actions and instants are (id, type, status)."""
    def told(rows):
        return [{"actionId": i, "actionType": t, "actionStatus": s} for i, t, s in rows]

    return line(at, "out", "state", {
        "orderId": order, "nodeStates": [{"nodeId": n, "released": r} for n, r in ahead],
        "edgeStates": [{} for _ in ahead], "driving": driving, "paused": paused, "actionStates": told(actions),
        "instantActionStates": told(instants), "operatingMode": mode,
        "errors": [{"errorType": e, "errorReferences": []} for e in errors]}, robot)


def online(at: float, robot: str = "R1") -> str:
    return line(at, "out", "connection", {"connectionState": "ONLINE"}, robot)


def read(*lines, wait: int = 60, **window):
    robots, first, last = tool.read(lines, wait * 1000, **window)
    return robots["R1"], robots, first, last


class Orders(unittest.TestCase):
    def test_an_order_is_done_when_nothing_of_it_is_left(self):
        picking = [("p", "pick", "RUNNING")]
        r, *_ = read(line(0, "in", "order"), state(1, "o1", [("B", True)], driving=True),
                     state(9, "o1", [], actions=picking), state(14, "o1", [], actions=[("p", "pick", "FINISHED")]),
                     line(20, "in", "order"), state(20, "o2", [("C", True)]))
        self.assertEqual((r.taken, r.done), ({"o1": 1000, "o2": 20000}, {"o1": 14000}))
        self.assertEqual(r.under_way(), ["o2"])

    def test_an_update_of_a_done_order_opens_it_again(self):
        r, *_ = read(state(1, "o1", [("B", True)]), state(5, "o1"), state(6, "o1", [("C", True)]))
        self.assertEqual(r.under_way(), ["o1"])

    def test_a_canceled_order_counts_as_that(self):
        r, robots, first, last = read(
            state(1, "o1", [("B", True)], driving=True),
            state(2, "o1", [("B", True)], instants=[("c", "cancelOrder", "RUNNING")]),
            state(4, "o1", instants=[("c", "cancelOrder", "FINISHED")]),
            state(5, "o1", instants=[("c", "cancelOrder", "FINISHED")]))
        self.assertEqual(r.canceled, {"o1"})
        text, well = tool.report(robots, first, last, None, False)
        self.assertIn("1 taken · 0 done (none) · 1 canceled · 0 cleared · 0 under way", text)
        self.assertTrue(well)

    def test_an_order_cleared_for_a_mode_is_neither_done_nor_under_way(self):
        r, robots, first, last = read(
            state(1, "o1", [("B", True)], driving=True),
            state(2, "o1", mode="MANUAL"),
            state(3, "o1"),
            state(4, "o2", [("B", True)], driving=True),
            state(5, "o2"),
            state(6, "o2", mode="MANUAL"))
        self.assertEqual((r.cleared, set(r.done)), ({"o1"}, {"o2"}))
        text, well = tool.report(robots, first, last, None, False)
        self.assertIn("2 taken · 1 done (median 1 s, longest 1 s) · 0 canceled · 1 cleared · 0 under way", text)
        self.assertTrue(well)

    def test_an_error_counts_once_for_each_time_it_comes(self):
        r, *_ = read(state(1, errors=["A"]), state(2, errors=["A", "B"]), state(3), state(4, errors=["A"]))
        self.assertEqual(r.errors, {"A": 2, "B": 1})


class Standing(unittest.TestCase):
    def test_a_wait_is_a_robot_with_nothing_released(self):
        ahead = [("C", False)]
        r, *_ = read(state(0, "o1", [("B", True), ("C", False)], driving=True), state(10, "o1", ahead),
                     state(80, "o1", ahead, errors=["LOW"]), state(100, "o1", [("C", True)], driving=True),
                     state(110, "o1", [("D", False)]), state(130, "o1", [("D", True)], driving=True))
        self.assertEqual(r.waits, [(10000, 100000, "o1", "C")])

    def test_a_pick_under_way_is_no_wait(self):
        ahead = [("C", False)]
        r, *_ = read(state(0, "o1", ahead, actions=[("p", "pick", "RUNNING")]),
                     state(90, "o1", ahead, actions=[("p", "pick", "FINISHED")]), state(100, "o1", [("C", True)]))
        self.assertEqual(r.waits, [])

    def test_a_pause_is_the_fleets_only_when_its_action_made_it(self):
        done = [("s", "startPause", "FINISHED")]
        r, *_ = read(state(0), state(5, paused=True, instants=done), state(8, instants=done),
                     state(20, paused=True, instants=done), state(30, instants=done))
        self.assertEqual(r.pauses, [[5000, 8000, "fleet"], [20000, 30000, "panel"]])

    def test_an_order_without_news_is_stuck(self):
        _, robots, first, last = read(state(0, "o1", [("B", False)]), online(100, "R2"),
                                      state(100, robot="R2"))
        text, well = tool.report(robots, first, last, None, True)
        self.assertIn("STUCK      R1: o1", text)
        self.assertFalse(well)


class Links(unittest.TestCase):
    def test_a_restart_is_one_break_and_the_order_goes_on(self):
        lines = [online(0), state(1, "o1", [("B", True)], driving=True), line(10, "link", "lost", "gone"),
                 line(12, "link", "lost", "refused"), online(15), state(15, "o1", [("B", True)]),
                 state(30, "o1"), online(0, "R2"), line(10, "link", "lost", "gone", "R2")]
        r, robots, first, last = read(*lines)
        self.assertEqual(r.breaks, [[10000, 15000]])
        self.assertEqual(tool.after_restart(r, 9000), (6000, "done"))
        self.assertEqual(tool.after_restart(robots["R2"], 9000), (None, "not back"))
        text, well = tool.report(robots, first, last, 9.0, False)
        self.assertIn("1 of 2 back", text)
        self.assertIn("not back: R2", text)
        self.assertFalse(well)

    def test_half_a_line_and_what_is_out_of_the_window_are_left_out(self):
        r, _, first, last = read(state(1, "o1"), state(5, "o2"), state(9, "o3"), '{"at": 10', start=4, end=8)
        self.assertEqual((list(r.taken), first, last), (["o2"], 5000, 5000))


if __name__ == "__main__":
    unittest.main()
