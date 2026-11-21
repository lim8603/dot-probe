"""Checks the fleet restart drill's reading of the stack's logs, offline.

    python deploy/drills/tests/test_fleet_restart_drill.py

The drill decides when to kill the fleet from a line in its log and whether a
scene reached its gap from robot-sim's; a line it fails to read leaves a scene
NOT REACHED or, worse, passed on a cancel answered before the kill.
"""

import importlib.util
import pathlib
import sys
import tempfile
import unittest
from datetime import datetime

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
spec = importlib.util.spec_from_file_location("fleet_restart_drill", HERE.parent / "fleet_restart_drill.py")
drill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drill)

C1_ID = "11111111-1111-1111-1111-111111111111"
TASK = "6d90f51d-04c1-4663-b134-674c5c4216b2"
# As the fleet writes them to its log: coloured level and target, fields after the message.
MOVED = (f"2026-11-21T11:10:39.898722Z \x1b[32m INFO\x1b[0m \x1b[2mprobe_fleet_server::fleet_core\x1b[0m\x1b[2m:\x1b[0m "
         f"moving an idle robot out of the way \x1b[3mrobot\x1b[0m\x1b[2m=\x1b[0m{C1_ID} "
         f"\x1b[3mwaiting\x1b[0m\x1b[2m=\x1b[0m[22222222-2222-2222-2222-222222222222] \x1b[3mnode\x1b[0m\x1b[2m=\x1b[0mW1\n")
GIVES = (f"2026-11-21T11:12:00.000001Z  WARN probe_fleet_server::fleet_core: robots face each other with no way "
         f"round: one gives way off the others' ways robot={C1_ID} task={TASK} node=C1A ring=[]\n")


class FleetLogTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        drill.STACK = pathlib.Path(self.dir.name)
        self.path = drill.STACK / "fleet.log"
        self.path.write_text("boot\n")

    def tearDown(self):
        self.dir.cleanup()

    def test_reads_a_coloured_line_after_the_mark(self):
        log = drill.FleetLog()
        self.assertIsNone(log.find(drill.MOVED_ASIDE))
        with self.path.open("a") as f:
            f.write(MOVED)
        self.assertEqual(log.find(drill.MOVED_ASIDE).group(1), C1_ID)

    def test_a_line_before_the_mark_is_not_read(self):
        self.path.write_text(MOVED)
        log = drill.FleetLog()
        self.assertIsNone(log.find(drill.MOVED_ASIDE))

    def test_a_new_run_is_read_from_its_start(self):
        with self.path.open("a") as f:
            f.write("x" * 4096 + "\n")
        log = drill.FleetLog()
        self.path.write_text(GIVES)
        log.restarted()
        m = log.find(drill.GIVES_WAY)
        self.assertEqual((m.group(1), m.group(2)), (C1_ID, TASK))


class CancelledAtTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        drill.STACK = pathlib.Path(self.dir.name)

    def tearDown(self):
        self.dir.cleanup()

    def test_finds_the_robots_cancel_of_the_task(self):
        (drill.STACK / "robot-sim.log").write_text(
            f"2026-11-21T11:12:00.400000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: task "
            f"aaaaaaaa-0000-0000-0000-000000000000 cancelled\n"
            f"2026-11-21T11:12:01.250000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: task {TASK} cancelled\n")
        self.assertEqual(drill.cancelled_at(TASK), datetime(2026, 11, 21, 11, 12, 1, 250000))

    def test_no_cancel_is_none(self):
        (drill.STACK / "robot-sim.log").write_text(
            f"2026-11-21T11:12:01.250000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: task {TASK} done\n")
        self.assertIsNone(drill.cancelled_at(TASK))


class AfterRestartTest(unittest.TestCase):
    """Only frames stamped after the kill are the new run's."""

    class Frames:
        def __init__(self, frames):
            self.queue = frames

        def frames(self):
            got, self.queue = self.queue, []
            return got

    def frame(self, wall_ms: int, paused: bool, task: str | None, route: list) -> dict:
        return {"wall_time_ms": wall_ms, "alarms": [], "robots": [{
            "serial_number": "CONDUIT-01", "robot_id": C1_ID, "x": 3.0, "y": 20.0,
            "paused": paused, "current_task": task, "route": route}]}

    def test_the_killed_runs_last_frames_count_for_nothing(self):
        w = drill.RestartWorld(60.0)
        after = drill.AfterRestart(w, killed_ms=1_000)
        w.stream = self.Frames([self.frame(900, True, TASK, ["N1", "W1"])])
        w.pump()
        after.watch()
        self.assertEqual((after.paused, after.first_task), (set(), {}))
        w.stream = self.Frames([self.frame(1_200, True, TASK, [])])
        w.pump()
        after.watch()
        self.assertEqual(after.paused, {"CONDUIT-01"})
        self.assertEqual(after.first_task, {"CONDUIT-01": (TASK, [])})


if __name__ == "__main__":
    unittest.main()
