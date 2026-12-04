"""Checks the panel reset drill's verdict on what the fleet noted, offline.

    python deploy/drills/tests/test_panel_reset_drill.py

The drill passes on three timeline notes and no other: CONDUIT-02 refusing as idle
in automatic and as moving, each after the press that asked for it, and CONDUIT-01
taking its reset, each once. A refusal counts by where the fleet's stream put
it, however late the drill read it.
"""

import importlib.util
import pathlib
import sys
import unittest
import unittest.mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
spec = importlib.util.spec_from_file_location("panel_reset_drill", HERE.parent / "panel_reset_drill.py")
drill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drill)

IDS = {"CONDUIT-01": "r1", "CONDUIT-02": "r2"}
AUTOMATIC = "automatic_with_nothing_to_recover"
# The stream's newest entry as each of CONDUIT-02's presses began.
PRESSED = {AUTOMATIC: "1004-0", "moving": "1014-0"}
EXPECTED = [
    (4.3, drill.REFUSED, "r2", AUTOMATIC, "1005-0"),
    (14.6, drill.REFUSED, "r2", "moving", "1014-1"),
    (23.7, drill.TAKEN, "r1", None, "1024-0"),
]


def verdict(notes):
    return drill.judge_notes(notes, IDS, PRESSED)


class NotesTest(unittest.TestCase):
    def test_the_three_scenes_noted_once_each_pass(self):
        self.assertEqual(verdict(EXPECTED), [])

    def test_the_second_robot_taking_a_reset_fails(self):
        self.assertTrue(verdict([*EXPECTED, (20.0, drill.TAKEN, "r2", None, "1020-0")]))

    def test_a_refusal_for_a_reason_no_scene_asked_fails(self):
        self.assertTrue(verdict([*EXPECTED, (20.0, drill.REFUSED, "r2", "no_agent", "1020-0")]))

    def test_the_first_robot_refusing_fails(self):
        self.assertTrue(verdict([*EXPECTED, (20.0, drill.REFUSED, "r1", "no_agent", "1020-0")]))

    def test_a_refusal_before_its_press_fails(self):
        early = [(15.0, drill.REFUSED, "r2", "moving", "1013-0"), EXPECTED[0], EXPECTED[2]]
        self.assertTrue(verdict(early))

    def test_a_scene_noted_twice_fails(self):
        self.assertTrue(verdict([*EXPECTED, (15.0, drill.REFUSED, "r2", "moving", "1016-0")]))

    def test_a_scene_never_noted_fails(self):
        self.assertTrue(verdict(EXPECTED[:2]))


class Records:
    """The fleet's stream in memory: records added in turn, each with the entry
    number the stream gave it, and read from where the last read stopped."""

    def __init__(self):
        self.added: list[tuple[str, dict]] = []
        self.read_to = 0

    def add(self, record: dict) -> None:
        self.added.append((f"{1_000 + len(self.added)}-0", record))

    def newest(self) -> str:
        return self.added[-1][0] if self.added else "0-0"

    def records(self) -> list[tuple[str, dict]]:
        out = self.added[self.read_to:]
        self.read_to = len(self.added)
        return out

    def frames(self) -> list[dict]:
        return [record for _, record in self.records()]


def note(code: str, source: str, variant: str | None = None) -> dict:
    return {"type": "AlarmRaised", "alarm_code": code, "source": source,
            "params": {"variant": variant} if variant else {}}


class ReadTest(unittest.TestCase):
    """The drill's own reading of the stream, presses and all: a note counts by
    where the stream put it, not by when the drill read it."""

    def run_scenes(self, refusal_before_its_press: bool) -> list[str]:
        records = Records()
        with unittest.mock.patch.object(drill, "Stream", return_value=records), \
                unittest.mock.patch.object(drill, "http"), \
                unittest.mock.patch.object(drill, "token", return_value="token"), \
                unittest.mock.patch("builtins.print"):
            fleet = drill.Fleet()
            records.add({"robots": [{"serial_number": serial, "robot_id": robot} for serial, robot in IDS.items()],
                         "alarms": []})
            fleet.read()
            pressed: dict = {}
            if refusal_before_its_press:
                # Noted before the press, read only after it.
                records.add(note(drill.REFUSED, "r2", AUTOMATIC))
                drill.hold_reset(fleet, "CONDUIT-02", AUTOMATIC, pressed)
            else:
                drill.hold_reset(fleet, "CONDUIT-02", AUTOMATIC, pressed)
                records.add(note(drill.REFUSED, "r2", AUTOMATIC))
            fleet.read()
            drill.hold_reset(fleet, "CONDUIT-02", "moving", pressed)
            records.add(note(drill.REFUSED, "r2", "moving"))
            records.add(note(drill.TAKEN, "r1"))
            fleet.read()
            return drill.judge_notes(fleet.notes, fleet.ids, pressed)

    def test_each_refusal_noted_after_its_press_passes(self):
        self.assertEqual(self.run_scenes(refusal_before_its_press=False), [])

    def test_a_refusal_noted_before_its_press_and_read_after_it_fails(self):
        self.assertTrue(self.run_scenes(refusal_before_its_press=True))


if __name__ == "__main__":
    unittest.main()
