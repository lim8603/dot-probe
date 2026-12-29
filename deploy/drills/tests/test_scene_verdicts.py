"""Checks, offline, the verdicts of the drills of work given again, of leaving a dock, of the signal
map, of job templates and of orders with a NUL.

    python deploy/drills/tests/test_scene_verdicts.py

Each verdict passes what the scene is to show and fails each thing that may go wrong by itself.
"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import given_again_drill as given  # noqa: E402
import job_template_drill as template  # noqa: E402
import leave_dock_drill as dock  # noqa: E402
import payload_identity_drill as payload  # noqa: E402
import signal_map_drill as signal  # noqa: E402

DEAD, WEAK = signal.shades(signal.FIELD.read_text(encoding="utf-8"))
CENTRE = {"x": (DEAD["min_x"] + DEAD["max_x"]) / 2, "y": (DEAD["min_y"] + DEAD["max_y"]) / 2}


class GivenAgain(unittest.TestCase):
    def test_once_for_the_stop_of_the_robot_it_broke_off_at(self):
        said = {"times": 1, "reason": "emergency_stop", "robot_id": "r1"}
        self.assertEqual(given.judge_given_again(said, "r1"), [])
        for wrong in ({"times": 2}, {"reason": "task_failed"}, {"robot_id": "r2"}):
            self.assertEqual(len(given.judge_given_again(said | wrong, "r1")), 1, wrong)
        self.assertEqual(len(given.judge_given_again(None, "r1")), 3)

    def test_the_upstream_hears_of_one_end_and_no_failure(self):
        going = [{}, {"state": "ORDER_PROCESSING"}]
        done, failed = {"state": "ORDER_COMPLETED"}, {"state": "ORDER_FAILED"}
        self.assertEqual(given.judge_told([*going, done]), [])
        for told, wrong in ((going, 1), ([*going, failed], 2), ([failed, done], 1), ([done, done], 1)):
            self.assertEqual(len(given.judge_told(told)), wrong, told)


    def test_a_robot_let_go_waits_for_the_one_at_the_end_of_its_link(self):
        waits, clear = [(0.0, 0.1)] * 5, given.KEPT_OFF_M + 1
        self.assertEqual(given.judge_set_off([*waits, (0.0, clear), (0.5, clear)]), [])
        for seen in (waits, [*waits, (0.5, 0.1)], [(0.0, clear), (0.5, clear)], [(0.5, clear)]):
            self.assertEqual(len(given.judge_set_off(seen)), 1, seen)
        self.assertEqual(len(given.judge_set_off([(0.5, 0.1)])), 2)


class Nul(unittest.TestCase):
    def test_a_refusal_carries_its_code_and_says_why(self):
        for code, said in (("InvalidArgument", "Code: InvalidArgument Message: the order holds a NUL character"),
                           ("400", '400 {"error":"the order holds a NUL character, which is no text"}')):
            self.assertEqual(payload.judge_refused(said, code), [])
            for wrong in ("", f"{code} unknown place", said.replace(code, "Unavailable")):
                self.assertEqual(len(payload.judge_refused(wrong, code)), 1, wrong)


class LeaveDock(unittest.TestCase):
    def test_a_robot_kept_in_the_dock_stands_says_why_and_waits(self):
        says = dock.LIFT
        self.assertEqual(dock.judge_stays(0.01, {says, "x"}, says, True), [])
        for wrong in ((0.5, {says}, says, True), (0.0, {"x"}, says, True), (0.0, {says}, says, False)):
            self.assertEqual(len(dock.judge_stays(*wrong)), 1, wrong)


class SignalMap(unittest.TestCase):
    def test_the_field_has_the_shade_that_drops_a_link_first(self):
        self.assertGreater(DEAD["loss_db"], WEAK["loss_db"])
        for x, y in signal.base.WAIT_NODES.values():
            self.assertFalse(signal.within(DEAD, x, y, 1) or signal.within(WEAK, x, y, 1), (x, y))

    def test_drops_count_only_at_the_shade(self):
        at = {"from_x": 14, "from_y": DEAD["max_y"] + 1, "to_x": 14, "to_y": DEAD["min_y"] - 1}
        self.assertEqual(signal.judge_drops([at] * 2, DEAD, 2), [])
        self.assertEqual(len(signal.judge_drops([at], DEAD, 2)), 1)
        self.assertEqual(len(signal.judge_drops([at, at | {"to_y": 0}], DEAD, 2)), 1)

    def test_the_shade_alone_is_a_dead_zone(self):
        zone = CENTRE | {"drops": 3}
        self.assertEqual(signal.judge_zones([zone], DEAD), [])
        for zones in ([], [CENTRE | {"drops": 0}], [zone, {"x": 3, "y": 20, "drops": 1}]):
            self.assertEqual(len(signal.judge_zones(zones, DEAD)), 1, zones)

    def test_the_weak_stretch_is_weak_and_the_clear_place_good(self):
        weak = {"x": (WEAK["min_x"] + WEAK["max_x"]) / 2, "y": (WEAK["min_y"] + WEAK["max_y"]) / 2, "grade": "weak"}
        good = {"x": 3.0, "y": 19.0, "grade": "good"}

        def failed(*cells):
            return signal.judge_cells(list(cells), DEAD, WEAK, [(3.0, 20.0)])
        self.assertEqual(failed(weak, good), [])
        self.assertEqual(failed(weak | {"grade": "bad"}, good), [])
        self.assertEqual(len(failed(good)), 1)
        self.assertEqual(len(failed(weak)), 1)
        self.assertEqual(len(failed(weak | {"grade": "good"}, good)), 1)
        self.assertEqual(len(failed(weak, weak | {"grade": "dead"}, good)), 1)
        self.assertEqual(len(failed(weak, good, good | {"grade": "weak"})), 1)


class Template(unittest.TestCase):
    def test_a_solution_has_the_drills_template_once_or_not_at_all(self):
        self.assertEqual(template.with_template(["a", "t"], "t", True), ["a", "t"])
        self.assertEqual(template.with_template(["a"], "t", True), ["a", "t"])
        self.assertEqual(template.with_template(["t", "a"], "t", False), ["a"])


if __name__ == "__main__":
    unittest.main()
