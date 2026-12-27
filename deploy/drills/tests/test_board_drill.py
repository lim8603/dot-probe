"""Checks the board drill's choices and verdicts, offline.

    python deploy/drills/tests/test_board_drill.py

A pair is offered only where the robot behind has a way round. Sent round before the
robot in front counts as stopped shows nothing, and is no pass. A robot that names
another map passes only alarmed, waited for by name and driven into by nobody.
"""

import pathlib
import sys
import tomllib
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import board_drill as drill  # noqa: E402

# a - b - c - d in a line, 20 m apart, and a way round b and c by e; then d - f, the only way to f.
PLACES = {"a": (0, 0), "b": (20, 0), "c": (40, 0), "d": (60, 0), "e": (30, 20), "f": (80, 0)}
LINKS = [("a", "b"), ("b", "c"), ("c", "d"), ("a", "e"), ("e", "d"), ("d", "f")]
WAYS = drill.Ways({"nodes": [{"id": n, "position": {"x": x, "y": y}} for n, (x, y) in PLACES.items()],
                   "links": [{"from": a, "to": b} for a, b in LINKS]})

ROSTER = """\
# plain
[[robots]]
serial_number = "V-1"
start = { x = 1.0, y = 2.0, theta = 0.0, map = "floor" }
maps = [{ id = "floor", version = "1" }]
start_charge = 43.3

[[robots]]
serial_number = "V-2"
start = { x = 5.0, y = 2.0, theta = 0.0, map = "floor" }
maps = [{ id = "floor", version = "1" }]
start_charge = 50.0
"""


def robot(route, x, y=0.0, v=0.6):
    return {"robot_id": f"id{x}", "current_task": "t", "route": list(route), "x": x, "y": y, "velocity": v}


class Choices(unittest.TestCase):
    def test_a_pair_needs_a_way_round(self):
        robots = {"R1": robot("bc", 21.0), "R2": robot("abcd", 1.0)}
        self.assertEqual(drill.behind(WAYS, robots, set()), [("R1", "R2")])
        self.assertEqual(drill.behind(WAYS, robots, {"id21.0"}), [], "alarmed already")
        for spoiled in ({"R1": robot("bcd", 21.0)}, {"R2": robot("abc", 1.0)}, {"R1": robot("bc", 21.0, v=0.0)},
                        {"R2": robot("aed", 1.0)}):
            self.assertEqual(drill.behind(WAYS, robots | spoiled, set()), [], spoiled)
        vda = {"V-1": robot("bc", 21.0), "R2": robot("abcd", 1.0)}
        self.assertEqual(drill.behind(WAYS, vda, set()), [], "a VDA robot has no field to breach")

    def test_only_one_with_no_way_round_is_held_up(self):
        robots = {"R1": robot("abc", 1.0), "R2": robot("cdf", 41.0)}
        self.assertEqual(drill.in_the_way(WAYS, robots, (60.2, 0.1)), ["R2"])
        self.assertEqual(drill.in_the_way(WAYS, {"R1": robot("abcd", 1.0)}, (60.2, 0.1)), ["R1"], "it goes there")
        self.assertEqual(drill.in_the_way(WAYS, {"R1": robot("abcd", 1.0)}, (20.0, 0.0)), [], "by e")


class Verdicts(unittest.TestCase):
    def test_sent_round_on_time_and_gone_on(self):
        self.assertEqual(drill.judge_round(100.0, 111.0, True), ([], None))
        self.assertEqual(len(drill.judge_round(100.0, 111.0, False)[0]), 1)
        self.assertEqual(len(drill.judge_round(100.0, 150.0, True)[0]), 1)
        self.assertEqual(len(drill.judge_round(None, None, False)[0]), 1)
        for sent in (None, 103.0):
            failed, gap = drill.judge_round(100.0, sent, True)
            self.assertTrue(not failed and gap, sent)

    def test_a_robot_elsewhere_is_alarmed_waited_for_and_kept_off(self):
        alarm = {"variant": "elsewhere", "stands_on": drill.OTHER_MAP}
        waits = [{"stuck": "V-1 (not_localized)"}]
        self.assertEqual(drill.judge_elsewhere("V-1", alarm, waits, []), ([], None))
        self.assertEqual(len(drill.judge_elsewhere("V-1", None, waits, [])[0]), 1)
        self.assertEqual(len(drill.judge_elsewhere("V-1", {**alarm, "variant": "x"}, waits, [])[0]), 1)
        self.assertEqual(len(drill.judge_elsewhere("V-1", alarm, waits, ["R1", "R1"])[0]), 1)
        self.assertTrue(drill.judge_elsewhere("V-1", alarm, [{"stuck": "V-2 (not_localized)"}], [])[1])

    def test_bodies_share_ground_or_not(self):
        body = (2.0, 1.0)
        here = drill.corners(0, 0, 0, body)
        self.assertTrue(drill.overlap(here, drill.corners(1.9, 0, 0, body)))
        self.assertFalse(drill.overlap(here, drill.corners(2.1, 0, 0, body)))
        self.assertTrue(drill.overlap(here, drill.corners(0, 1.4, 1.5708, body)), "turned across")
        self.assertFalse(drill.overlap(here, drill.corners(0, 1.4, 0, body)))


class Rosters(unittest.TestCase):
    STATE = {"mobileRobotPosition": {"x": 7.5, "y": 8.0, "theta": 1.0, "mapId": "floor"},
             "powerSupply": {"stateOfCharge": 61.0}, "loads": [{}]}

    def test_each_comes_back_where_it_stood_and_one_names_another_map(self):
        out = tomllib.loads(drill.where_they_stood(ROSTER, {"V-1": self.STATE}, "V-1"))["robots"]
        self.assertEqual(out[0]["start"], {"x": 7.5, "y": 8.0, "theta": 1.0, "map": drill.OTHER_MAP})
        self.assertEqual(out[0]["maps"], [{"id": drill.OTHER_MAP, "version": "1"}])
        self.assertEqual((out[0]["start_charge"], out[0]["start_loaded"]), (61.0, True))
        hidden = {**self.STATE, "powerSupply": {}}
        out = tomllib.loads(drill.where_they_stood(ROSTER, {"V-1": hidden}, None))["robots"]
        self.assertEqual((out[0]["start"]["x"], out[0]["start_charge"]), (7.5, 43.3), "it says no charge")
        self.assertEqual((out[1]["start"]["map"], out[1]["start"]["x"]), ("floor", 5.0), "never heard: as it was")

    def test_one_taken_away_is_left_out(self):
        out = tomllib.loads(drill.where_they_stood(ROSTER, {}, None, gone="V-1"))["robots"]
        self.assertEqual([r["serial_number"] for r in out], ["V-2"])

    def test_only_the_robot_named_leaves_the_solution(self):
        found = [{"model_id": "m", "instances": ["a", "b"]}, {"model_id": "n", "instances": ["c"]}]
        self.assertEqual(drill.without(found, "a"), [{"model_id": "m", "instances": ["b"]}, found[1]])
        self.assertEqual(found[0]["instances"], ["a", "b"], "what was found is put back later")


if __name__ == "__main__":
    unittest.main()
