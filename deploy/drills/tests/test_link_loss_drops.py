"""Checks that the link loss drill sets the fleet's link drops against its fades.

    python deploy/drills/tests/test_link_loss_drops.py

The ledger is replaced by rows given here, so no stack is needed. Each fade of
4 s or more must be one row with its length and the access point the robot
last reported; a shorter fade may leave a row or none; any other row is wrong.
"""

import pathlib
import sys
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import link_loss_drill as drill  # noqa: E402

C1_ID, C2_ID = "11111111-1111-1111-1111-111111111111", "22222222-2222-2222-2222-222222222222"
START = 1_800_000_000.0


class World:
    """The parts of the drill's world `drops_recorded` reads."""

    def robot_id(self, serial: str) -> str:
        return C1_ID if serial == drill.C1 else C2_ID

    def say(self, _line: str) -> None:
        pass


class Link:
    def __init__(self, fades):
        self.fades = fades


def recorded(fades, c1_rows, c2_rows=()):
    rows = {C1_ID: list(c1_rows), C2_ID: list(c2_rows)}
    with mock.patch.object(drill, "link_drops", lambda robot, _since: rows[robot]):
        return drill.drops_recorded(World(), Link(fades), START - 60)


WEST_FADE = (START, 8.0, drill.AP_WEST)
RIGHT_ROW = (START + 0.5, 8.2, "wifi", drill.AP_WEST)


class DropsRecorded(unittest.TestCase):
    def test_a_fade_recorded_once_with_its_access_point_passes(self):
        self.assertEqual(recorded([WEST_FADE], [RIGHT_ROW]), [])

    def test_a_drop_recorded_on_another_access_point_fails(self):
        wrong = (START + 0.5, 8.2, "wifi", drill.AP_EAST)
        failures = recorded([WEST_FADE], [wrong])
        self.assertTrue(any(drill.AP_EAST in f for f in failures), failures)

    def test_a_row_that_matches_no_fade_fails(self):
        unrelated = (START + 50, 6.0, "wifi", drill.AP_WEST)
        failures = recorded([WEST_FADE], [RIGHT_ROW, unrelated])
        self.assertTrue(any("matches no fade" in f for f in failures), failures)

    def test_two_rows_for_one_fade_fail(self):
        twin = (START + 1.0, 8.0, "wifi", drill.AP_WEST)
        self.assertTrue(recorded([WEST_FADE], [RIGHT_ROW, twin]))

    def test_a_short_fade_may_leave_a_row_or_none(self):
        short = (START + 20, 2.8, drill.AP_WEST)
        its_row = (START + 20.3, 3.4, "wifi", drill.AP_WEST)
        self.assertEqual(recorded([WEST_FADE, short], [RIGHT_ROW, its_row]), [])
        self.assertEqual(recorded([WEST_FADE, short], [RIGHT_ROW]), [])

    def test_a_short_fades_row_on_another_access_point_fails(self):
        short = (START, 2.8, drill.AP_WEST)
        wrong = (START + 0.3, 3.4, "wifi", drill.AP_EAST)
        failures = recorded([short], [wrong])
        self.assertTrue(any(drill.AP_EAST in f for f in failures), failures)

    def test_a_short_fades_row_on_another_medium_fails(self):
        short = (START, 2.8, drill.AP_WEST)
        wired = (START + 0.3, 3.4, "ethernet", drill.AP_WEST)
        self.assertTrue(recorded([short], [wired]))

    def test_a_fade_never_recorded_fails(self):
        self.assertTrue(recorded([WEST_FADE], []))

    def test_any_drop_on_the_robot_never_faded_fails(self):
        self.assertTrue(recorded([WEST_FADE], [RIGHT_ROW], [RIGHT_ROW]))


if __name__ == "__main__":
    unittest.main()
