"""Checks the speed cap drill's reading of stands and its verdicts, offline.

    python deploy/drills/tests/test_speed_cap_drill.py

A stand is read off the pose: a robot under 0.05 m/s for a second or more that
sets off again. Standing before it first moves is its departure, and standing
at the end is where its task ended; neither is a stand. A stand over which the
heading turned is a turn on the spot. The verdict fails an unheeded alarm on a
robot that heeds its cap, and wants the alarm's variant to match the fault.
"""

import importlib.util
import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
spec = importlib.util.spec_from_file_location("speed_cap_drill", HERE.parent / "speed_cap_drill.py")
drill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drill)

TASK = "t"


def path(legs: list[tuple[float, float, float, float]], every: float = 0.2) -> list[tuple]:
    """Samples along `legs`, each (seconds, speed m/s, heading rad, turn rad/s) along x."""
    out, t, x, theta = [], 0.0, 0.0, 0.0
    for seconds, speed, heading, turn in legs:
        theta = heading if turn == 0 else theta
        for _ in range(round(seconds / every)):
            out.append((t, x, 0.0, theta, TASK, False, None))
            t += every
            x += speed * every
            theta += turn * every
    out.append((t, x, 0.0, theta, TASK, False, None))
    return out


class Stands(unittest.TestCase):
    def test_a_held_stand_between_drives_is_one_restart(self):
        departure, found = drill.stands(path([(2, 0, 0, 0), (5, 1, 0, 0), (4, 0, 0, 0), (5, 1, 0, 0)]), None)
        self.assertAlmostEqual(departure, 2.0, delta=0.3)
        self.assertEqual([s["kind"] for s in found], ["held"])
        self.assertAlmostEqual(found[0]["s"], 4.0, delta=1.1)

    def test_standing_at_the_end_is_no_restart(self):
        _, found = drill.stands(path([(5, 1, 0, 0), (6, 0, 0, 0)]), None)
        self.assertEqual(found, [])

    def test_a_turn_on_the_spot_is_read_as_one(self):
        _, found = drill.stands(path([(3, 1, 0, 0), (3, 0, 0, 0.5), (3, 1, 0, 0)]), None)
        self.assertEqual([s["kind"] for s in found], ["turn"])

    def test_a_short_pause_in_the_pose_is_no_stand(self):
        _, found = drill.stands(path([(3, 1, 0, 0), (0.4, 0, 0, 0), (3, 1, 0, 0)]), None)
        self.assertEqual(found, [])


def track(*unheeded) -> "drill.Track":
    w = drill.Track.__new__(drill.Track)
    w.unheeded = list(unheeded)
    return w


CAPPED = [(0.0, 0, 0, 0, TASK, False, 0.4)]
UNCAPPED = [(0.0, 0, 0, 0, TASK, False, None)]


class Verdict(unittest.TestCase):
    def test_on_passes_capped_by_traffic_with_no_alarm(self):
        limits = drill.Counter({("fleet_traffic", 0.4): 3})
        self.assertEqual(drill.verdict("on", track(), limits, CAPPED), [])

    def test_on_fails_an_alarm_on_a_robot_that_heeds_its_cap(self):
        limits = drill.Counter({("fleet_traffic", 0.4): 3})
        alarm = (0.0, drill.FOLLOWER, {"variant": "over_speed"}, 0.9, 0.4)
        self.assertEqual(len(drill.verdict("on", track(alarm), limits, CAPPED)), 1)

    def test_on_fails_a_follower_never_capped(self):
        f = drill.verdict("on", track(), drill.Counter(), UNCAPPED)
        self.assertEqual(len(f), 2)

    def test_off_fails_a_cap_echoed(self):
        self.assertEqual(len(drill.verdict("off", track(), drill.Counter(), CAPPED)), 1)

    def test_the_alarm_variant_must_match_the_fault(self):
        over = (0.0, drill.FOLLOWER, {"variant": "over_speed"}, 0.9, 0.4)
        unsaid = (0.0, drill.FOLLOWER, {}, 0.9, None)
        self.assertEqual(drill.verdict("echoed", track(over), drill.Counter(), CAPPED), [])
        self.assertEqual(drill.verdict("silent", track(unsaid), drill.Counter(), UNCAPPED), [])
        self.assertEqual(len(drill.verdict("echoed", track(unsaid), drill.Counter(), CAPPED)), 1)
        self.assertEqual(len(drill.verdict("silent", track(), drill.Counter(), UNCAPPED)), 1)

    def test_an_alarm_on_the_robot_ahead_fails(self):
        alarm = (0.0, drill.FRONT, {}, 0.9, None)
        self.assertEqual(len(drill.verdict("silent", track(alarm), drill.Counter(), UNCAPPED)), 2)


if __name__ == "__main__":
    unittest.main()
