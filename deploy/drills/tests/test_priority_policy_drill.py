"""Checks the priority policy drill's reading of levels and of the fleet's log, offline.

    python deploy/drills/tests/test_priority_policy_drill.py
"""

import pathlib
import sys
import unittest
import unittest.mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))
import priority_policy_drill as drill  # noqa: E402


class RaisesTest(unittest.TestCase):
    def test_one_level_each_time_up_to_urgent_passes(self):
        seen = [(0.0, 0, "order"), (10.0, 1, "waiting"), (20.2, 2, "waiting"), (30.2, 3, "waiting")]
        self.assertEqual(drill.raises_verdict("low", seen, 10), [])

    def test_the_wait_starts_again_at_a_change_by_a_person(self):
        self.assertEqual(drill.raises_verdict(
            "changed", [(0.0, 1, "order"), (6.0, 2, "person"), (16.1, 3, "waiting")], 10), [])
        self.assertEqual(len(drill.raises_verdict(
            "changed", [(0.0, 1, "order"), (6.0, 2, "person"), (10.0, 3, "waiting")], 10)), 1)

    def test_two_levels_at_once_or_an_end_short_of_urgent_fails(self):
        self.assertEqual(len(drill.raises_verdict("x", [(0.0, 1, "order"), (10.0, 3, "waiting")], 10)), 1)
        self.assertEqual(len(drill.raises_verdict("x", [(0.0, 1, "order"), (10.0, 2, "waiting")], 10)), 1)
        self.assertEqual(len(drill.raises_verdict("x", [], 10)), 1)


class WorldTest(unittest.TestCase):
    def test_a_level_is_noted_once_with_when_it_was_first_seen(self):
        with unittest.mock.patch.object(sys.modules[drill.RestartWorld.__mro__[1].__module__], "Stream"):
            w = drill.LevelWorld(still_s=60.0)
        for wall_ms, level, by in ((1000, 1, "order"), (2000, 1, "order"), (3000, 2, "waiting")):
            w.take(0.0, {"wall_time_ms": wall_ms, "robots": [], "alarms": [], "missions": [],
                         "orders": [{"order_id": "own", "external_id": "o", "mission_ids": [],
                                     "priority": level, "priority_by": by}]})
        self.assertEqual(w.levels["o"], [(1.0, 1, "order"), (3.0, 2, "waiting")])


class LetGoTest(unittest.TestCase):
    def test_reads_the_robot_and_its_charge(self):
        line = ("INFO probe_fleet_server::fleet_core::allocation: a charging robot is let go for work no other robot "
                "can take robot=87c7213f soc=0.3611812889575958 task=8a4aa752 charger=pl-7")
        self.assertEqual(drill.LET_GO.search(line).groups(), ("87c7213f", "0.3611812889575958", "8a4aa752"))


if __name__ == "__main__":
    unittest.main()
