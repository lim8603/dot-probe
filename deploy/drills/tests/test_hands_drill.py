"""Checks the hands drill's verdicts, offline.

    python deploy/drills/tests/test_hands_drill.py

An order passes only completed by the robot that had it, its payload picked up
once. A robot off the net passes only keeping its task, still and under an alarm.
Nobody may move between a release and the resume, and a robot kept back by a
cause of its own passes only standing with that cause named. A withdrawal of a
laden order passes only refused for the payload aboard, the order alive. A lost
robot told a wrong place passes only still lost, still and alarmed, and one told
a right one only found where it stood. The
settings pass only with each value where it belongs: run by, refused or waiting, and
a side changed with a payload aboard only waiting until it is down.
"""

import copy
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import hands_drill as drill  # noqa: E402

LOG = """\
2026-12-26T01:00:00.0Z INFO fleet link: took task p1 (pick) of mission m1
2026-12-26T01:00:09.0Z INFO fleet link: task p1 done
2026-12-26T01:00:10.0Z INFO fleet link: took task d1 (drop) of mission m1
2026-12-26T01:00:11.0Z INFO fleet link: took task p2 (pick) of mission m2
2026-12-26T01:00:19.0Z INFO fleet link: task p2 done
2026-12-26T01:00:20.0Z INFO fleet link: took task p3 (pick) of mission m1
"""

SAID = {
    "in_force": {
        "alarms": {"codes": [{"code": drill.GRADED, "grade": drill.GRADE}]},
        "battery_temperature": dict(drill.SETTINGS["battery_temperature"]),
    },
    "refused": [{"path": drill.REFUSES, "reason": "not_fitted"}],
    "waiting": [{"path": drill.WAITS, "until": "next_start"}],
}


class Verdicts(unittest.TestCase):
    def test_a_moved_robot_keeps_its_order_and_picks_once(self):
        self.assertEqual(drill.judge_kept("ORDER_COMPLETED", [], 1, True), [])
        for state, others, picks in (("ORDER_FAILED", [], 1), (None, [], 1),
                                     ("ORDER_COMPLETED", ["t"], 1), ("ORDER_COMPLETED", [], 2),
                                     ("ORDER_COMPLETED", [], 0)):
            self.assertEqual(len(drill.judge_kept(state, others, picks, True)), 1, (state, others, picks))

    def test_only_the_picks_done_of_the_orders_own_missions_count(self):
        self.assertEqual(drill.picks_done(LOG, {"m1"}), 1)
        self.assertEqual(drill.picks_done(LOG, {"m1", "m2"}), 2)
        self.assertEqual(drill.picks_done(LOG + "2026-12-26T01:00:30.0Z INFO fleet link: task p3 done\n", {"m1"}), 2)
        self.assertEqual(drill.picks_done("", {"m1"}), 0)

    def test_off_the_net_it_stands_with_its_task_under_an_alarm(self):
        self.assertEqual(drill.judge_off_net(True, 0.0, ["off_graph"]), [])
        self.assertEqual(len(drill.judge_off_net(False, 1.0, [])), 3)

    def test_nobody_moves_between_the_release_and_the_resume(self):
        self.assertEqual(drill.judge_released({"A": 0.0, "B": 0.01}), [])
        self.assertEqual(len(drill.judge_released({"A": 0.0, "B": 0.3})), 1)

    def test_a_robot_held_back_stands_for_its_own_cause(self):
        why = {"not_automatic"}
        self.assertEqual(drill.judge_held_back("A", 0.0, "not_automatic", why), [])
        self.assertEqual(len(drill.judge_held_back("A", 0.0, None, why)), 1)
        self.assertEqual(len(drill.judge_held_back("A", 0.0, "traffic", why)), 1)
        self.assertEqual(len(drill.judge_held_back("A", 1.0, "not_automatic", why)), 1)

    def test_a_wrong_place_leaves_the_robot_lost_and_says_so(self):
        self.assertEqual(drill.judge_told_wrong("taken", False, True, False, True), [])
        self.assertEqual(len(drill.judge_told_wrong("refused", False, True, False, True)), 1)
        self.assertEqual(len(drill.judge_told_wrong(None, True, False, True, False)), 5)

    def test_a_right_place_finds_the_robot_where_it_stood(self):
        self.assertEqual(drill.judge_told_right(0.02), [])
        self.assertEqual(len(drill.judge_told_right(None)), 1)
        self.assertEqual(len(drill.judge_told_right(drill.RIGHT_BY)), 1, "where it was pointed at")

    def test_a_laden_order_is_not_withdrawn(self):
        aboard = "CANCEL_REFUSAL_PAYLOAD_ABOARD"
        self.assertEqual(drill.judge_refused_cancel(aboard, "ORDER_IN_PROGRESS"), [])
        self.assertEqual(len(drill.judge_refused_cancel(None, "ORDER_CANCELLED")), 2)
        self.assertEqual(len(drill.judge_refused_cancel(aboard, "ORDER_FAILED")), 1)

    def test_each_setting_is_where_it_belongs(self):
        self.assertEqual(drill.judge_settings(SAID), [])
        self.assertEqual(len(drill.judge_settings({})), 4)
        for spoil in (lambda s: s["in_force"]["alarms"]["codes"].clear(),
                      lambda s: s["in_force"]["battery_temperature"].update(warning_c=50),
                      lambda s: s["refused"].clear(),
                      lambda s: s["waiting"].append({"path": "fork.under_mm"})):
            said = copy.deepcopy(SAID)
            spoil(said)
            self.assertEqual(len(drill.judge_settings(said)), 1)

    def test_a_side_changed_laden_waits_until_the_payload_is_down(self):
        def says(side, *waiting):
            return {"in_force": {"faces": {"transfer_mrad": side}},
                    "waiting": [{"path": path, "until": "standing"} for path in waiting]}

        before, laden, down = says([0]), says([0], drill.SIDE), says(drill.OTHER_SIDE)
        self.assertEqual(drill.judge_side(before, laden, down), [])
        self.assertEqual(len(drill.judge_side(before, says([0]), down)), 1, "it never reached the robot")
        self.assertEqual(len(drill.judge_side(before, says(drill.OTHER_SIDE), down)), 2, "taken at once")
        self.assertEqual(len(drill.judge_side(before, laden, laden)), 1, "never taken")
        self.assertEqual(len(drill.judge_side(before, {}, {})), 3, "no answer")


class World(unittest.TestCase):
    """Why a robot stands is read off the newest frame that lists robots."""

    def test_the_reason_is_the_robots_own(self):
        w = drill.HandsWorld.__new__(drill.HandsWorld)
        w.robot = {"A": {"robot_id": "1"}, "B": {"robot_id": "2"}}
        w.estop = {"standing": [{"robot_id": "2", "reason": "traffic"}]}
        self.assertEqual((w.standing_for("A"), w.standing_for("B")), (None, "traffic"))


if __name__ == "__main__":
    unittest.main()
