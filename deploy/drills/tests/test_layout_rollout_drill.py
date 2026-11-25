"""Checks the layout rollout drill's reading of the stack's logs, offline.

    python deploy/drills/tests/test_layout_rollout_drill.py

The drill judges the order of scene 2 (fetch, swap, switch on) from robot-sim's
and the fleet's log lines alone; a line it fails to read fails a rollout that
went right, and one it reads as another robot's passes one that went wrong.
"""

import importlib.util
import pathlib
import sys
import tempfile
import unittest
import unittest.mock
from datetime import datetime

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
spec = importlib.util.spec_from_file_location("layout_rollout_drill", HERE.parent / "layout_rollout_drill.py")
drill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drill)

C1_ID = "11111111-1111-1111-1111-111111111111"
C2_ID = "22222222-2222-2222-2222-222222222222"
OLD, NEW = "a" * 64, "b" * 64
MAP = "cab24a13-93f3-49ba-98ce-a7f06176aadf"


def robot_line(stamp: str, robot: str, what: str, layout: str) -> str:
    """A layout line as robot-sim writes it: plain, the map after the hash."""
    tail = f"{what} layout {layout} ({MAP})" + (" on" if what == "switched" else "")
    return f"2026-11-25T{stamp}Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: robot {robot} {tail}\n"


def swap_line(stamp: str) -> str:
    """The fleet's swap line as it writes it: coloured stamp, level and target, fields after."""
    return (f"\x1b[2m2026-11-25T{stamp}Z\x1b[0m \x1b[32m INFO\x1b[0m \x1b[2mprobe_fleet_server::runtime\x1b[0m"
            f"\x1b[2m:\x1b[0m reserved world swapped in \x1b[3mworld\x1b[0m\x1b[2m=\x1b[0mSome(\"w2\")\n")


class LogsTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        stack = pathlib.Path(self.dir.name)
        (stack / "robot-sim.log").write_text(robot_line("10:00:00.000000", C1_ID, "switched", OLD))
        (stack / "fleet.log").write_text("")
        with unittest.mock.patch.object(drill, "STACK", stack):
            self.logs = drill.Logs()
        self.stack = stack

    def tearDown(self):
        self.dir.cleanup()

    def append(self, name: str, text: str) -> None:
        with (self.stack / name).open("a") as f:
            f.write(text)

    def test_reads_each_robots_lines_and_the_swap_after_the_mark(self):
        self.logs.mark()
        self.append("robot-sim.log", robot_line("10:01:00.100000", C1_ID, "received", NEW)
                    + "2026-11-25T10:01:00.2Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: took task t\n"
                    + robot_line("10:01:00.300000", C2_ID, "received", NEW)
                    + robot_line("10:01:01.500000", C1_ID, "switched", NEW)
                    + robot_line("10:01:01.600000", C2_ID, "switched", NEW))
        self.append("fleet.log", swap_line("10:01:01.400000"))

        lines = self.logs.layouts()
        self.assertEqual([(r, w, h) for _, r, w, h in lines], [
            (C1_ID, "received", NEW), (C2_ID, "received", NEW),
            (C1_ID, "switched", NEW), (C2_ID, "switched", NEW)], "the line before the mark is left")
        self.assertEqual(self.logs.swaps(), [datetime(2026, 11, 25, 10, 1, 1, 400000)])
        self.assertEqual(drill.last_on(lines, C2_ID), NEW)
        self.assertEqual(drill.first(lines, C1_ID, "received", NEW), datetime(2026, 11, 25, 10, 1, 0, 100000))
        self.assertIsNone(drill.first(lines, C1_ID, "received", OLD))

    def test_the_last_layout_a_robot_switched_on_is_its_own(self):
        lines = self.logs.layouts()
        self.assertEqual(drill.last_on(lines, C1_ID), OLD)
        self.assertIsNone(drill.last_on(lines, C2_ID), "another robot's line is not this one's")


if __name__ == "__main__":
    unittest.main()
