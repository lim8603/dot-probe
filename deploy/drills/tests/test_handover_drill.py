"""Checks the handover drill's verdicts and its ledger clean-up, offline.

    python deploy/drills/tests/test_handover_drill.py

A robot latched while away passes only standing in its emergency stop once back,
and only when the robot on the link throughout shows the latch was read back at
all. The work of a robot rebooted mid-task passes only on the fleet's word on it:
the order ended or held for a person, and the robot taking work again; an alarm
that says only that the robot stands is no such word. The rows the drill adds to
the latch ledger go again, the rows it found stay.
"""

import importlib.util
import pathlib
import sys
import unittest
import unittest.mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
spec = importlib.util.spec_from_file_location("handover_drill", HERE.parent / "handover_drill.py")
drill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drill)


class Ledger:
    """The latch ledger as rows of (id, engaged), answering the drill's queries."""

    def __init__(self, rows):
        self.rows = list(rows)

    def sql(self, query):
        if query.startswith("SELECT coalesce(max(id), 0)"):
            return [[str(max((i for i, _ in self.rows), default=0))]]
        if query.startswith("SELECT engaged"):
            return [["t" if self.rows[-1][1] else "f"]] if self.rows else []
        if query.startswith("INSERT"):
            self.rows.append((max((i for i, _ in self.rows), default=0) + 1, True))
            return []
        base = int(query.split("id > ")[1].split()[0])
        if query.startswith("DELETE"):
            self.rows = [(i, e) for i, e in self.rows if i <= base]
            return []
        return [[str(i), "t" if e else "f"] for i, e in self.rows if i > base]


class LatchedTest(unittest.TestCase):
    def test_the_robot_back_in_its_stop_passes(self):
        self.assertEqual(drill.judge_latched(["ESTOP_REQUESTED"], True, ["ESTOP_REQUESTED"]), [])

    def test_the_robot_back_with_no_emergency_alarm_fails(self):
        failed = drill.judge_latched([], True, ["ESTOP_REQUESTED"])
        self.assertEqual(len(failed), 1)
        self.assertIn("no Emergency alarm", failed[0])

    def test_the_robot_in_its_stop_but_moving_fails(self):
        failed = drill.judge_latched(["ESTOP_REQUESTED"], False, ["ESTOP_REQUESTED"])
        self.assertEqual(len(failed), 1)
        self.assertIn("still moving", failed[0])

    def test_a_latch_never_read_back_fails_whatever_the_cut_robot_shows(self):
        failed = drill.judge_latched(["ESTOP_REQUESTED"], True, [])
        self.assertEqual(len(failed), 1)
        self.assertIn("not read back", failed[0])


class RebootedTest(unittest.TestCase):
    def test_work_ended_by_the_fleet_and_the_robot_free_passes(self):
        self.assertEqual(drill.judge_reboot("ORDER_FAILED", False, True), [])
        self.assertEqual(drill.judge_reboot("ORDER_COMPLETED", False, True), [])

    def test_work_held_for_a_person_passes_with_the_robot_held(self):
        self.assertEqual(drill.judge_reboot("ORDER_PROCESSING", True, False), [])

    def test_an_order_left_open_fails_though_an_alarm_stands(self):
        failed = drill.judge_reboot("ORDER_PROCESSING", False, False)
        self.assertEqual(len(failed), 2)
        self.assertIn("neither ended", failed[0])

    def test_a_cancelled_order_fails(self):
        failed = drill.judge_reboot("ORDER_CANCELLED", False, True)
        self.assertEqual(len(failed), 1)

    def test_a_robot_left_on_ended_work_fails(self):
        failed = drill.judge_reboot("ORDER_FAILED", False, False)
        self.assertEqual(len(failed), 1)
        self.assertIn("does not take work again", failed[0])


class LatchLedgerTest(unittest.TestCase):
    def test_the_rows_added_go_and_the_rows_found_stay(self):
        ledger = Ledger([(1, True), (2, False)])
        with unittest.mock.patch.object(drill, "sql", ledger.sql):
            latch = drill.Latch()
            self.assertFalse(latch.engaged_before)
            latch.engage()
            self.assertEqual(latch.added(), [["3", "t"]])
            self.assertEqual(latch.take_back(), [])
        self.assertEqual(ledger.rows, [(1, True), (2, False)])

    def test_a_latch_engaged_already_is_seen(self):
        ledger = Ledger([(1, True)])
        with unittest.mock.patch.object(drill, "sql", ledger.sql):
            self.assertTrue(drill.Latch().engaged_before)


if __name__ == "__main__":
    unittest.main()
