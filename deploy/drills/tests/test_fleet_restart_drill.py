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
import unittest.mock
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


class FleetLinesTest(unittest.TestCase):
    """The lines the drill restarts on, as the fleet logs them: message first, fields after."""

    def test_an_unanswered_dispatch_names_its_task_and_robot(self):
        line = (f"2026-11-21T11:09:00.000001Z  WARN probe_fleet_server::fleet_core: no answer to a dispatch: "
                f"held for the robot until it is heard task={TASK} robot={C1_ID}")
        self.assertEqual(drill.NO_ANSWER.search(line).groups(), (TASK, C1_ID))

    def test_a_door_left_open(self):
        line = (f"2026-11-21T11:09:00.000001Z  WARN probe_fleet_server::fleet_core: a robot drove through a door "
                f"and could not get it closed robot={C1_ID} door=pl-8 stage=2")
        self.assertIsNotNone(drill.NOT_CLOSED.search(line))


class ChargeFramesTest(unittest.TestCase):
    def robot(self, x: float, y: float, battery: float, status: str = "Charging", velocity: float = 0.0,
              task: str | None = TASK, route: list | None = None) -> dict:
        return {"x": x, "y": y, "battery": battery, "status": status, "velocity": velocity,
                "current_task": task, "route": route or []}

    def test_charging_reads_a_rise_standing_at_the_charger(self):
        charging = drill.Charging("CONDUIT-01")
        self.assertFalse(charging(self.robot(12.5, 31.5, 0.300)))
        self.assertFalse(charging(self.robot(12.5, 31.5, 0.302)))
        self.assertTrue(charging(self.robot(12.5, 31.5, 0.306)))

    def test_on_the_way_is_not_charging(self):
        charging = drill.Charging("CONDUIT-01")
        self.assertFalse(charging(self.robot(13.0, 30.0, 0.300, velocity=0.5)))
        self.assertFalse(charging(self.robot(12.5, 31.5, 0.300)))
        self.assertFalse(charging(self.robot(12.5, 31.5, 0.304)))

    def test_on_its_way_to_charge_needs_a_route_to_its_charger_and_distance(self):
        far = self.robot(3.0, 20.0, 0.29, route=["W1", "N3", "N1", "K1"])
        self.assertTrue(drill.on_its_way_to_charge(far, "CONDUIT-01"))
        self.assertFalse(drill.on_its_way_to_charge({**far, "x": 13.0, "y": 29.0}, "CONDUIT-01"))
        self.assertFalse(drill.on_its_way_to_charge({**far, "route": ["W1", "N3"]}, "CONDUIT-01"))
        self.assertFalse(drill.on_its_way_to_charge({**far, "current_task": None}, "CONDUIT-01"))


class TookAfterTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.log = drill.RobotLog.__new__(drill.RobotLog)
        self.log.path = pathlib.Path(self.dir.name) / "robot-sim.log"
        self.log.at = 0

    def tearDown(self):
        self.dir.cleanup()

    def test_only_a_take_after_the_link_came_back_counts(self):
        self.log.path.write_text(
            f"2026-11-21T11:09:01.000000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: took task {TASK} (navigate)\n")
        self.assertTrue(drill.took_after(self.log, TASK, datetime(2026, 11, 21, 11, 9, 0)))
        self.assertFalse(drill.took_after(self.log, TASK, datetime(2026, 11, 21, 11, 9, 2)))
        self.assertFalse(drill.took_after(self.log, "other", datetime(2026, 11, 21, 11, 9, 0)))


class NamedGapTest(unittest.TestCase):
    """Scene 1 is reached only with the first order under way at the kill and the second not begun."""

    FIRST, SECOND = "m-first", "m-second"
    TAKE, NEXT = "t-take", "t-next"
    KILLED = datetime(2026, 11, 22, 10, 0, 0)

    def gap(self, took, doing):
        return drill.named_gap(took, doing, self.KILLED, {self.FIRST}, {self.SECOND})

    def test_the_first_under_way_and_the_second_not_begun_is_reached(self):
        took = [(datetime(2026, 11, 22, 9, 59, 30), self.TAKE, self.FIRST)]
        self.assertEqual(self.gap(took, self.TAKE), [])

    def test_the_second_begun_before_the_kill_is_not_reached(self):
        took = [(datetime(2026, 11, 22, 9, 59, 30), self.TAKE, self.FIRST),
                (datetime(2026, 11, 22, 9, 59, 58), self.NEXT, self.SECOND)]
        gap = self.gap(took, self.NEXT)
        self.assertTrue(any("not its first order's" in g for g in gap), gap)
        self.assertTrue(any("taken before the kill" in g for g in gap), gap)

    def test_the_second_begun_after_the_kill_is_reached(self):
        took = [(datetime(2026, 11, 22, 9, 59, 30), self.TAKE, self.FIRST),
                (datetime(2026, 11, 22, 10, 0, 20), self.NEXT, self.SECOND)]
        self.assertEqual(self.gap(took, self.TAKE), [])

    def test_no_task_at_the_kill_is_not_reached(self):
        took = [(datetime(2026, 11, 22, 9, 59, 30), self.TAKE, self.FIRST)]
        self.assertTrue(self.gap(took, None))

    def test_a_take_with_no_mission_is_not_reached(self):
        self.assertTrue(self.gap([(datetime(2026, 11, 22, 9, 59, 30), self.TAKE, None)], self.TAKE))


class SceneVerdictTest(unittest.TestCase):
    def test_a_failure_outside_the_gap_still_fails(self):
        self.assertEqual(drill.scene_verdict(["to N3 ORDER_FAILED"], ["the robot cancelled before the kill"]),
                         "FAIL")

    def test_a_missed_gap_with_nothing_wrong_is_not_reached(self):
        self.assertEqual(drill.scene_verdict([], ["the robot cancelled before the kill"]), "NOT REACHED")

    def test_nothing_wrong_in_the_gap_passes(self):
        self.assertEqual(drill.scene_verdict([], []), "PASS")


class WayRoundTest(unittest.TestCase):
    """The way round the door goes off and back on through the live layer, and is on again after a failed run."""

    def setUp(self):
        import door_drill
        self.door_drill = door_drill
        self.calls = []
        self.pending = [True, False]

        def http(method, url, _bearer=None, body=None):
            self.calls.append((method, url.rsplit("/api/v1", 1)[-1], body))
            if url.endswith("/auth/login"):
                return {"access_token": "t"}
            if url.endswith("/solutions?page_size=100"):
                return {"items": [{"id": "s1", "name": "dev-robot-cells", "lifecycle": "live"}]}
            if url.endswith("/delivery"):
                return {"pending": self.pending.pop(0) if self.pending else False}
            return {}

        self.patch = unittest.mock.patch.object(door_drill, "http", http)
        self.patch.start()
        unittest.mock.patch.object(door_drill.time, "sleep", lambda _s: None).start()

    def tearDown(self):
        unittest.mock.patch.stopall()

    def writes(self):
        return [(m, u) for m, u, _ in self.calls if m in ("PUT", "DELETE")]

    def test_off_waits_for_the_fleet_and_on_clears_the_override(self):
        way = self.door_drill.WayRound()
        way.off()
        self.assertEqual(self.writes(), [("PUT", "/solutions/s1/overrides/link/L-R1-R2"),
                                         ("PUT", "/solutions/s1/overrides/link/L-R2-R1")])
        self.assertEqual(sum(1 for m, u, _ in self.calls if u.endswith("/delivery")), 2)
        way.on()
        self.assertEqual(self.writes()[2:], [("DELETE", "/solutions/s1/overrides/link/L-R1-R2"),
                                             ("DELETE", "/solutions/s1/overrides/link/L-R2-R1")])

    def test_a_failed_door_run_turns_the_way_on_again(self):
        def scene(_d):
            raise SystemExit("FAIL: a scene")

        with unittest.mock.patch.object(drill, "run_door_scene", scene), unittest.mock.patch.object(
                drill, "WayRound", self.door_drill.WayRound):
            with self.assertRaises(SystemExit):
                drill.run_door(None)
        self.assertEqual([m for m, _ in self.writes()], ["PUT", "PUT", "DELETE", "DELETE"])


class TookTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.log = drill.RobotLog.__new__(drill.RobotLog)
        self.log.path = pathlib.Path(self.dir.name) / "robot-sim.log"
        self.log.at = 0

    def tearDown(self):
        self.dir.cleanup()

    def test_a_take_names_its_mission_and_an_older_line_none(self):
        mission = "0b5c2c4e-6c1e-4f7a-9d55-0a1d1c7e2b11"
        self.log.path.write_text(
            f"2026-11-22T10:00:01.000000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: "
            f"took task {TASK} (navigate) of mission {mission}\n"
            f"2026-11-22T10:00:02.000000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: "
            f"took task other (pick)\n"
            f"2026-11-22T10:00:03.000000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: task {TASK} done\n")
        self.assertEqual([(t, m) for _, t, m in self.log.took()], [(TASK, mission), ("other", None)])
        self.assertEqual([(t, what) for _, t, what in self.log.lines()],
                         [(TASK, "took"), ("other", "took"), (TASK, "done")])

    def test_a_cancel_reads_as_cancelled(self):
        self.log.path.write_text(
            f"2026-11-22T10:00:03.000000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: task {TASK} cancelled\n"
            f"2026-11-22T10:00:04.000000Z  WARN probe_robot_server::fleet_link::mqtt: fleet link: task other "
            f"failed: handshake\n")
        self.assertEqual([(t, what) for _, t, what in self.log.lines()],
                         [(TASK, "cancelled"), ("other", "failed: handshake")])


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

    def watched(self) -> tuple:
        w = drill.RestartWorld(60.0)
        after = drill.AfterRestart(w, killed_ms=1_000)
        w.after = after
        return w, after

    def test_the_killed_runs_last_frames_count_for_nothing(self):
        w, after = self.watched()
        w.stream = self.Frames([self.frame(900, True, TASK, ["N1", "W1"])])
        w.pump()
        self.assertEqual((after.paused, after.first_task), (set(), {}))
        w.stream = self.Frames([self.frame(1_200, True, TASK, [])])
        w.pump()
        self.assertEqual(after.paused, {"CONDUIT-01"})
        self.assertEqual(after.first_task, {"CONDUIT-01": (TASK, [])})

    def test_every_frame_of_one_read_is_watched(self):
        new_run = [self.frame(1_200, True, TASK, []), self.frame(1_300, False, TASK, ["A", "W"])]
        killed_run = [self.frame(900, True, "other", ["N1", "W1"])]
        for frames in (new_run, killed_run + new_run):
            w, after = self.watched()
            w.stream = self.Frames(frames)
            w.pump()
            self.assertEqual(after.paused, {"CONDUIT-01"})
            self.assertEqual(after.first_task, {"CONDUIT-01": (TASK, [])})


if __name__ == "__main__":
    unittest.main()
