"""Checks the panel reset drill's verdict on what the fleet noted, offline.

    python deploy/drills/tests/test_panel_reset_drill.py

The drill passes on three timeline notes and no other: CONDUIT-02 refusing as idle
in automatic and as moving, each after the press that asked for it, and CONDUIT-01
taking its reset, each once.
"""

import importlib.util
import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
spec = importlib.util.spec_from_file_location("panel_reset_drill", HERE.parent / "panel_reset_drill.py")
drill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drill)

IDS = {"CONDUIT-01": "r1", "CONDUIT-02": "r2"}
AUTOMATIC = "automatic_with_nothing_to_recover"
# When each of CONDUIT-02's presses began, s from the drill's start.
PRESSED = {AUTOMATIC: 4.0, "moving": 14.0}
EXPECTED = [
    (4.3, drill.REFUSED, "r2", AUTOMATIC),
    (14.6, drill.REFUSED, "r2", "moving"),
    (23.7, drill.TAKEN, "r1", None),
]


def verdict(notes):
    return drill.judge_notes(notes, IDS, PRESSED)


class NotesTest(unittest.TestCase):
    def test_the_three_scenes_noted_once_each_pass(self):
        self.assertEqual(verdict(EXPECTED), [])

    def test_the_second_robot_taking_a_reset_fails(self):
        self.assertTrue(verdict([*EXPECTED, (20.0, drill.TAKEN, "r2", None)]))

    def test_a_refusal_for_a_reason_no_scene_asked_fails(self):
        self.assertTrue(verdict([*EXPECTED, (20.0, drill.REFUSED, "r2", "no_agent")]))

    def test_the_first_robot_refusing_fails(self):
        self.assertTrue(verdict([*EXPECTED, (20.0, drill.REFUSED, "r1", "no_agent")]))

    def test_a_refusal_before_its_press_fails(self):
        early = [(13.0, drill.REFUSED, "r2", "moving"), EXPECTED[0], EXPECTED[2]]
        self.assertTrue(verdict(early))

    def test_a_scene_noted_twice_fails(self):
        self.assertTrue(verdict([*EXPECTED, (15.0, drill.REFUSED, "r2", "moving")]))

    def test_a_scene_never_noted_fails(self):
        self.assertTrue(verdict(EXPECTED[:2]))


if __name__ == "__main__":
    unittest.main()
