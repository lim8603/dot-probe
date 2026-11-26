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
import threading
import time
import unittest
import unittest.mock
from datetime import datetime, timedelta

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


def reserve_line(stamp: str) -> str:
    """The fleet's reservation line as it writes it."""
    return (f"\x1b[2m2026-11-25T{stamp}Z\x1b[0m \x1b[32m INFO\x1b[0m \x1b[2mprobe_fleet_server::serve\x1b[0m"
            f"\x1b[2m:\x1b[0m InitFleet reserved its world: no new work starts, and the swap comes once "
            f"what runs on the current one is done\n")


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
        self.append("fleet.log", reserve_line("10:00:59.900000") + swap_line("10:01:01.400000"))

        lines = self.logs.layouts()
        self.assertEqual([(r, w, h) for _, r, w, h in lines], [
            (C1_ID, "received", NEW), (C2_ID, "received", NEW),
            (C1_ID, "switched", NEW), (C2_ID, "switched", NEW)], "the line before the mark is left")
        self.assertEqual(self.logs.swaps(), [datetime(2026, 11, 25, 10, 1, 1, 400000)])
        self.assertEqual(self.logs.reservations(), [datetime(2026, 11, 25, 10, 0, 59, 900000)])
        self.assertEqual(drill.last_on(lines, C2_ID), NEW)
        self.assertEqual(drill.first(lines, C1_ID, "received", NEW), datetime(2026, 11, 25, 10, 1, 0, 100000))
        self.assertIsNone(drill.first(lines, C1_ID, "received", OLD))

    def test_the_last_layout_a_robot_switched_on_is_its_own(self):
        lines = self.logs.layouts()
        self.assertEqual(drill.last_on(lines, C1_ID), OLD)
        self.assertIsNone(drill.last_on(lines, C2_ID), "another robot's line is not this one's")


class SwitchWaitTest(unittest.TestCase):
    """A robot logs its switch on its state frame after the fleet's swap, a moment
    later: scene 2 reads the logs again until both robots switched a new layout on,
    and judges what it has once the wait runs out."""

    IDS = {drill.C1: C1_ID, drill.C2: C2_ID}
    tearDown = LogsTest.tearDown
    append = LogsTest.append

    def setUp(self):
        LogsTest.setUp(self)
        self.logs.mark()
        self.append("fleet.log", reserve_line("10:01:00.000000") + swap_line("10:01:01.400000"))

    def test_reads_again_until_both_robots_switched_the_new_layout_on(self):
        later = threading.Timer(0.5, lambda: self.append(
            "robot-sim.log", robot_line("10:01:01.500000", C1_ID, "switched", NEW)
            + robot_line("10:01:01.600000", C2_ID, "switched", NEW)))
        later.start()
        try:
            _, swaps, new = drill.switched_after_swap(self.logs, self.IDS, OLD, wait_s=10)
        finally:
            later.cancel()
        self.assertEqual(new, {drill.C1: NEW, drill.C2: NEW})
        self.assertEqual(len(swaps), 1)

    def test_one_robot_still_on_the_old_layout_is_waited_for(self):
        self.append("robot-sim.log", robot_line("10:01:01.500000", C1_ID, "switched", NEW))
        later = threading.Timer(0.5, lambda: self.append(
            "robot-sim.log", robot_line("10:01:01.600000", C2_ID, "switched", NEW)))
        later.start()
        try:
            _, _, new = drill.switched_after_swap(self.logs, self.IDS, OLD, wait_s=10)
        finally:
            later.cancel()
        self.assertEqual(new, {drill.C1: NEW, drill.C2: NEW})

    def test_gives_up_once_the_wait_runs_out(self):
        started = time.monotonic()
        _, _, new = drill.switched_after_swap(self.logs, self.IDS, OLD, wait_s=0.5)
        self.assertEqual(new, {drill.C1: None, drill.C2: None})
        self.assertLess(time.monotonic() - started, 3)
        self.assertFalse(drill.one_new_layout(new, OLD))


class StartTest(unittest.TestCase):
    """The robots the drill starts on: a capability the seed declares and a robot
    does not report fails the start, naming the robot and the capability."""

    def world(self, alarms):
        # The drill's world opens the fleet's event stream; offline there is none.
        with unittest.mock.patch.object(sys.modules[drill.World.__module__], "Stream"):
            w = drill.World(still_s=60)
        w.say = lambda _what: None
        w.take(0.0, {"robots": [{"serial_number": "C1", "robot_id": C1_ID}], "alarms": alarms})
        return w

    def test_a_capability_missing_fails_the_start_and_names_it(self):
        w = self.world([{"source": C1_ID, "code": "robot_capability_missing", "grade": "warning",
                         "params": {"capabilities": "charge_contactor"}}])
        self.assertEqual(drill.missing_capabilities(w), ["C1 does not report charge_contactor"])

    def test_other_alarms_do_not(self):
        w = self.world([{"source": C1_ID, "code": "robot_layout_not_taken", "grade": "warning"}])
        self.assertEqual(drill.missing_capabilities(w), [])


class RolloutOrderTest(unittest.TestCase):
    """The order judged from the lines: reserve, receive, swap, switch on."""

    class Quiet:
        def say(self, _what: str) -> None:
            pass

    @staticmethod
    def at(second: float) -> datetime:
        return datetime(2026, 11, 25, 10, 1, 0) + timedelta(seconds=second)

    def judge(self, lines, reservations=(0.5,), swapped=2.0):
        lines = [(self.at(t), r, w, h) for t, r, w, h in lines]
        return drill.rollout_order(self.Quiet(), lines, [self.at(t) for t in reservations],
                                   self.at(swapped), {"C1": (C1_ID, NEW)})

    def test_received_before_and_switched_after_the_swap_passes(self):
        self.assertEqual(self.judge([(1.0, C1_ID, "received", NEW), (2.0, C1_ID, "switched", NEW)]), [])

    def test_a_layout_held_already_is_switched_on_without_a_fetch(self):
        self.assertEqual(self.judge([(2.1, C1_ID, "switched", NEW)]), [])

    def test_a_layout_switched_on_before_the_swap_fails(self):
        self.assertEqual(len(self.judge([(1.0, C1_ID, "received", NEW), (1.5, C1_ID, "switched", NEW)])), 1)

    def test_a_layout_received_after_the_swap_fails(self):
        self.assertEqual(len(self.judge([(2.5, C1_ID, "received", NEW), (2.6, C1_ID, "switched", NEW)])), 1)

    def test_a_swap_without_a_reservation_before_it_fails(self):
        failures = self.judge([(1.0, C1_ID, "received", NEW), (2.0, C1_ID, "switched", NEW)],
                              reservations=(3.0,))
        self.assertEqual(failures, ["the fleet swapped the world in without reserving it first"])

    def test_another_robots_switch_does_not_count(self):
        self.assertEqual(len(self.judge([(2.0, C2_ID, "switched", NEW)])), 1)


if __name__ == "__main__":
    unittest.main()
