"""Checks the link switch-off drill's judgements, offline.

    python deploy/drills/tests/test_link_switch_off_drill.py

The drill judges each scene from the fleet's frames: where the robot drove, the
routes it was sent on and the passings the fleet noted. A judgement that reads
them wrong passes a robot that drove over a link switched off, or fails one the
fleet turned off it in time.
"""

import importlib.util
import pathlib
import sys
import unittest
import unittest.mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
spec = importlib.util.spec_from_file_location("link_switch_off_drill", HERE.parent / "link_switch_off_drill.py")
drill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drill)

C1_ID = "11111111-1111-1111-1111-111111111111"
TASK, REPLANNED = "task-1", "task-2"


def setUpModule():
    # The drill's world opens the fleet's event stream; offline there is none.
    stream = unittest.mock.patch.object(sys.modules[drill.World.__module__], "Stream")
    stream.start()
    unittest.addModuleCleanup(stream.stop)


def frame(x: float, y: float, task: str | None = TASK, route=(), events=()) -> dict:
    return {"robots": [{"serial_number": drill.C1, "robot_id": C1_ID, "x": x, "y": y,
                        "current_task": task, "route": list(route), "battery": 0.9}],
            "alarms": [], "events": list(events)}


def passing(frm: str = "N1", to: str = "N3") -> dict:
    return {"kind": "AlarmRaised", "code": drill.PASSED, "robot_id": C1_ID, "severity": "Caution",
            "params": {"from": frm, "to": to}}


class GeometryTest(unittest.TestCase):
    def test_a_route_crosses_a_link_only_where_its_ends_follow_each_other(self):
        self.assertTrue(drill.crosses(["W2", "N1", "N3"], "N1", "N3"))
        self.assertFalse(drill.crosses(["W2", "N1", "CH", "N3"], "N1", "N3"))
        self.assertFalse(drill.crosses(["N3", "N1"], "N1", "N3"), "the way back is another link")
        self.assertFalse(drill.crosses([], "N1", "N3"))

    def test_on_the_link_is_between_its_ends_and_off_its_nodes(self):
        self.assertTrue(drill.on_link((14.1, 20.0), "N1", "N3"))
        self.assertFalse(drill.on_link((14.0, 29.8), "N1", "N3"), "standing at N1 is not on it")
        self.assertFalse(drill.on_link((14.0, 10.2), "N1", "N3"), "nor at N3")
        self.assertFalse(drill.on_link((16.0, 20.0), "N1", "N3"), "beside it is not on it")

    def test_how_far_in_counts_from_the_start(self):
        self.assertAlmostEqual(drill.into((14.0, 26.0), "N1", "N3"), 4.0)
        self.assertAlmostEqual(drill.into((14.0, 32.0), "N1", "N3"), -2.0, msg="short of N1")
        self.assertGreater(drill.into((8.0, 26.0), "N1", "N3"), 0.0,
                           "off the line it reads along, so it is only read on the link")


class WorldTest(unittest.TestCase):
    def setUp(self):
        self.w = drill.SwitchWorld(still_s=60)
        self.w.say = lambda _what: None

    def test_it_notes_each_passing_and_each_route_by_robot(self):
        self.w.take(0.0, frame(3.0, 23.0, route=["W2", "N1", "N3"]))
        self.w.take(0.5, frame(3.0, 23.0, route=["W2", "N1", "N3"]))
        self.w.take(1.0, frame(14.0, 25.0, route=["W2", "N1", "N3"], events=[passing()]))
        self.assertEqual([(s, p) for _, s, p in self.w.passed], [(drill.C1, {"from": "N1", "to": "N3"})])
        self.assertEqual(self.w.routes[drill.C1], [(0.0, TASK, ("W2", "N1", "N3"))], "a route once, as it changes")

    def test_another_code_is_no_passing(self):
        other = dict(passing(), code="robot_charge_handed_over")
        self.w.take(0.0, frame(3.0, 23.0, events=[other]))
        self.assertEqual(self.w.passed, [])


class TurnedOffTest(unittest.TestCase):
    """Scene 1: switched off ahead of a robot far from it, the fleet replans it
    off the link."""

    def setUp(self):
        self.w = drill.SwitchWorld(still_s=60)
        self.w.say = lambda _what: None
        self.w.take(0.0, frame(3.0, 23.0, route=["W2", "N1", "N3"]))
        self.mark = drill.Mark(self.w)

    def test_a_robot_replanned_round_the_link_passes(self):
        self.w.take(1.0, frame(5.0, 24.0, task=REPLANNED, route=["W2", "N1", "CH", "N3"]))
        self.w.take(9.0, frame(14.0, 10.0, task=None))
        self.assertEqual(drill.turned_off(self.w, self.mark, "ORDER_COMPLETED"), [])

    def test_the_same_task_sent_again_round_the_link_passes(self):
        # The fleet sends the cancelled task out again as its next attempt, under
        # the same id: the route is what changes.
        self.w.take(1.0, frame(3.0, 23.0, task=None, route=["W2", "N1", "CH", "N3"]))
        self.w.take(1.2, frame(3.0, 23.0, route=["W2", "N1", "CH", "N3"]))
        self.w.take(9.0, frame(14.0, 10.0, task=None))
        self.assertEqual(drill.turned_off(self.w, self.mark, "ORDER_COMPLETED"), [])

    def test_a_robot_that_drove_the_link_fails(self):
        self.w.take(5.0, frame(14.0, 20.0, route=["W2", "N1", "N3"]))
        f = drill.turned_off(self.w, self.mark, "ORDER_COMPLETED")
        self.assertTrue(any("drove on" in x for x in f), f)

    def test_a_move_completed_short_of_n3_fails(self):
        self.w.take(1.0, frame(5.0, 24.0, route=["W2", "N1", "CH", "N3"]))
        self.w.take(9.0, frame(14.0, 30.0, task=None))
        f = drill.turned_off(self.w, self.mark, "ORDER_COMPLETED")
        self.assertTrue(any("not at N3" in x for x in f), f)

    def test_a_route_sent_over_the_link_after_the_switch_fails(self):
        self.w.take(1.0, frame(5.0, 24.0, task=REPLANNED, route=["W2", "N1", "N3"]))
        f = drill.turned_off(self.w, self.mark, "ORDER_COMPLETED")
        self.assertTrue(any("routed" in x for x in f), f)

    def test_a_robot_left_on_its_route_is_no_replan(self):
        self.w.take(1.0, frame(5.0, 24.0, route=["W2", "N1", "N3"]))
        f = drill.turned_off(self.w, self.mark, "ORDER_COMPLETED")
        self.assertTrue(any("replan" in x for x in f), f)

    def test_a_failed_order_or_a_passing_fails(self):
        self.w.take(1.0, frame(5.0, 24.0, task=REPLANNED, route=["W2", "N1", "CH", "N3"], events=[passing()]))
        f = drill.turned_off(self.w, self.mark, "ORDER_FAILED")
        self.assertTrue(any("ORDER_FAILED" in x for x in f), f)
        self.assertTrue(any(drill.PASSED in x for x in f), f)


class DroveOnTest(unittest.TestCase):
    """Scene 2: switched off under a robot on the link, it drives on and the
    fleet notes the passing once."""

    def setUp(self):
        self.w = drill.SwitchWorld(still_s=60)
        self.w.say = lambda _what: None
        self.w.take(0.0, frame(14.0, 25.0, route=["W2", "N1", "N3"]))
        self.mark = drill.Mark(self.w)

    def test_one_passing_naming_the_link_passes(self):
        self.w.take(0.5, frame(14.0, 24.0, route=["W2", "N1", "N3"], events=[passing()]))
        self.w.take(9.0, frame(14.0, 10.0, task=None))
        self.assertEqual(drill.drove_on(self.w, self.mark, "ORDER_COMPLETED"), [])

    def test_no_passing_or_two_fail(self):
        self.w.take(9.0, frame(14.0, 10.0, task=None))
        self.assertTrue(drill.drove_on(self.w, self.mark, "ORDER_COMPLETED"))
        self.w.take(9.5, frame(14.0, 10.0, task=None, events=[passing(), passing()]))
        self.assertTrue(any("2" in x for x in drill.drove_on(self.w, self.mark, "ORDER_COMPLETED")))

    def test_a_passing_naming_another_link_fails(self):
        self.w.take(0.5, frame(14.0, 24.0, events=[passing("N1", "CH")]))
        self.assertTrue(drill.drove_on(self.w, self.mark, "ORDER_COMPLETED"))

    def test_a_robot_that_left_the_link_fails(self):
        self.w.take(0.5, frame(14.0, 24.0, events=[passing()]))
        self.w.take(9.0, frame(19.0, 20.0, task=None))
        f = drill.drove_on(self.w, self.mark, "ORDER_COMPLETED")
        self.assertTrue(any("N3" in x for x in f), f)


class BackOnTest(unittest.TestCase):
    """Scene 3: the link switched on again is routed over again."""

    def setUp(self):
        self.w = drill.SwitchWorld(still_s=60)
        self.w.say = lambda _what: None
        self.mark = drill.Mark(self.w)

    def test_a_route_and_a_drive_over_the_link_pass(self):
        self.w.take(0.0, frame(3.0, 23.0, route=["W2", "N1", "N3"]))
        self.w.take(5.0, frame(14.0, 20.0, route=["W2", "N1", "N3"]))
        self.assertEqual(drill.back_on(self.w, self.mark, "ORDER_COMPLETED"), [])

    def test_a_route_round_it_fails(self):
        self.w.take(0.0, frame(3.0, 23.0, route=["W2", "N1", "CH", "N3"]))
        self.assertTrue(drill.back_on(self.w, self.mark, "ORDER_COMPLETED"))


if __name__ == "__main__":
    unittest.main()
