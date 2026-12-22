"""Checks the rename drill's verdicts and its reading of the frames, offline.

    python deploy/drills/tests/test_rename_drill.py

A rename passes only when the robot held the fleet's settings before it, holds
the same after it and was sent none, an empty message told apart from a needless
one. An order for a name no robot has passes only refused for that reason. A
robot is followed by its id through a change of its serial, and a frame that
reads a switched-off robot on is counted.
"""

import pathlib
import sys
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import link_loss_drill  # noqa: E402
import rename_drill as drill  # noqa: E402

RID = "a8c8ccc0-0000-4000-8000-000000000001"


class SettingsKept(unittest.TestCase):
    def test_the_same_settings_and_nothing_sent_pass(self):
        self.assertEqual(drill.judge_settings([(1.0, b"x")], [(1.0, "h")], 5.0), [])

    def test_empty_settings_sent_after_the_rename_fail(self):
        f = drill.judge_settings([(6.0, b"")], [(1.0, "h"), (7.0, "e")], 5.0)
        self.assertTrue(any("empty settings 1 time" in what for what in f), f)
        self.assertTrue(any("h -> e" in what for what in f), f)

    def test_settings_sent_again_needlessly_fail(self):
        f = drill.judge_settings([(6.0, b"x")], [(1.0, "h")], 5.0)
        self.assertEqual(len(f), 1)
        self.assertNotIn("empty", f[0])

    def test_a_robot_that_held_none_proves_nothing(self):
        self.assertTrue(drill.judge_settings([], [], 5.0))
        self.assertTrue(drill.judge_settings([], [(1.0, "")], 5.0))

    def test_the_messages_are_read_by_their_fields(self):
        listener = drill.Settings.__new__(drill.Settings)
        listener.heard = [(1.0, "init", {12: b"x"}), (2.0, "state", {23: b"h"}), (3.0, "state", {23: b"h"}),
                          (4.0, "sync", {3: b"layout"}), (5.0, "sync", {6: b""}), (6.0, "state", {})]
        self.assertEqual(listener.sent_settings(), [(1.0, b"x"), (5.0, b"")])
        self.assertEqual(listener.held(), [(2.0, "h"), (6.0, "")])


class OldName(unittest.TestCase):
    def test_only_a_refusal_for_an_unknown_robot_passes(self):
        unknown = "REJECTION_UNKNOWN_ROBOT"
        judge = drill.judge_refused
        self.assertEqual(judge({"success": True}, {"state": "ORDER_REJECTED", "rejectionReason": unknown}), [])
        self.assertEqual(judge({"rejectionReason": unknown}, {}), [])
        self.assertTrue(judge({"success": True}, {"state": "ORDER_REJECTED", "rejectionReason": "REJECTION_OTHER"}))
        self.assertTrue(judge({"success": True}, {"state": "ORDER_COMPLETED"}))
        self.assertTrue(judge({"success": True}, {}))


class Frames(unittest.TestCase):
    def test_a_robot_is_followed_by_its_id_through_a_rename(self):
        with mock.patch.object(link_loss_drill, "Stream"):
            w = drill.RenameWorld(60.0)

        def frame(serial: str, task: str, enabled: bool) -> dict:
            return {"robots": [{"robot_id": RID, "serial_number": serial, "x": 0.0, "y": 0.0,
                                "current_task": task, "enabled": enabled}],
                    "alarms": [{"source": RID, "code": "c"}]}

        w.take(0.0, frame("A", "t1", True))
        w.off.add(RID)
        w.take(1.0, frame("B", "t2", False))
        self.assertEqual((w.named(RID), w.tasks_of[RID], w.alarms_on(RID)), ("B", {"t1", "t2"}, {"c"}))
        self.assertEqual(w.read_on[RID], 0)
        w.take(2.0, frame("B", "t2", True))
        self.assertEqual(w.read_on[RID], 1)


if __name__ == "__main__":
    unittest.main()
