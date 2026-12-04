"""Checks the boot-check drill's handling of its orders and its verdicts, offline.

    python deploy/drills/tests/test_boot_check_drill.py

An order the drill took and left open holds a robot into the next run, so every
order it took is cancelled and seen ended however the run ends, and one that does
not end fails the drill. A scanner's failed self test passes only on what says
so: its start-up step failed and its own alarm raised at Critical, not on any
fault.
"""

import importlib.util
import pathlib
import sys
import unittest
import unittest.mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
spec = importlib.util.spec_from_file_location("boot_check_drill", HERE.parent / "boot_check_drill.py")
drill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drill)


class Fleet:
    """The fleet's order service in memory: each submit answered by the next of
    `answers`, and a cancelled order ended when `ends`."""

    def __init__(self, answers: list[dict], ends: bool = True):
        self.answers = list(answers)
        self.ends = ends
        self.cancelled: set[str] = set()
        self.calls: list[tuple[str, ...]] = []

    def __call__(self, method: str, body: dict) -> dict:
        if method == "SubmitOrder":
            self.calls.append((method,))
            return self.answers.pop(0)
        order = body.get("external_id") or body.get("order_id")
        self.calls.append((method, order))
        if method == "CancelOrder":
            self.cancelled.add(order)
            return {}
        ended = self.ends and order in self.cancelled
        return {"state": "ORDER_CANCELLED" if ended else "ORDER_PROCESSING"}


class Clock:
    """Wall and monotonic time that move a second at each read, and a sleep that
    does not wait."""

    def __init__(self):
        self.now = 1_000.0

    def monotonic(self) -> float:
        self.now += 1.0
        return self.now

    def time(self) -> float:
        return self.monotonic()

    def sleep(self, _s: float) -> None:
        pass


def run(fleet: Fleet, *argv: str) -> tuple[int, unittest.mock.MagicMock]:
    """The drill's `main` on `fleet`, with no frames and no held mission; its exit
    code and its stream."""
    stream = unittest.mock.MagicMock()
    stream.return_value.frames.return_value = []
    with unittest.mock.patch.object(drill, "grpc", fleet), \
            unittest.mock.patch.object(drill, "http", return_value=[]), \
            unittest.mock.patch.object(drill, "token", return_value="token"), \
            unittest.mock.patch.object(drill, "Stream", stream), \
            unittest.mock.patch.object(drill, "time", Clock()), \
            unittest.mock.patch.object(sys, "argv", ["boot_check_drill.py", *argv]), \
            unittest.mock.patch("builtins.print"):
        try:
            code = drill.main()
        except SystemExit as stop:
            code = stop.code
    return code, stream


class OrdersTest(unittest.TestCase):
    def test_an_order_refused_midway_cancels_the_ones_taken_and_fails(self):
        fleet = Fleet([{"success": True, "orderId": "A"}, {"success": False}])
        code, stream = run(fleet, "--run", "1")
        self.assertNotEqual(code, 0)
        self.assertEqual(fleet.calls[:3], [("SubmitOrder",), ("SubmitOrder",), ("CancelOrder", "A")])
        self.assertIn(("GetOrderStatus", "A"), fleet.calls)
        self.assertFalse(stream.return_value.frames.called, "no robot is watched")

    def test_an_order_that_does_not_end_after_its_cancel_fails_the_drill(self):
        fleet = Fleet([{"success": True, "orderId": "A"}], ends=False)
        with unittest.mock.patch.object(drill, "judge", return_value=[]), \
                unittest.mock.patch.object(drill, "settled", return_value=True):
            code, _ = run(fleet, "--run", "3")
        self.assertNotEqual(code, 0)
        self.assertIn(("CancelOrder", "A"), fleet.calls)

    def test_orders_that_end_after_their_cancel_leave_the_verdict_to_the_robots(self):
        fleet = Fleet([{"success": True, "orderId": "A"}])
        with unittest.mock.patch.object(drill, "judge", return_value=[]), \
                unittest.mock.patch.object(drill, "settled", return_value=True):
            code, _ = run(fleet, "--run", "3")
        self.assertEqual(code, 0)
        self.assertEqual(fleet.calls[:2], [("SubmitOrder",), ("CancelOrder", "A")])


class States:
    """An order service whose status reads give `states` in turn, the last one
    from then on."""

    def __init__(self, *states: str):
        self.states = list(states)
        self.reads = 0

    def __call__(self, method: str, body: dict) -> dict:
        if method != "GetOrderStatus":
            return {}
        self.reads += 1
        return {"state": self.states.pop(0) if len(self.states) > 1 else self.states[0]}


class CloseTest(unittest.TestCase):
    def close(self, service: States) -> dict:
        with unittest.mock.patch.object(drill, "grpc", service), \
                unittest.mock.patch.object(drill, "time", Clock()), \
                unittest.mock.patch("builtins.print"):
            return drill.close(["A"])

    def test_an_order_in_exception_is_read_on_until_it_ends(self):
        service = States("ORDER_EXCEPTION", "ORDER_EXCEPTION", "ORDER_CANCELLED")
        self.assertEqual(self.close(service), {})
        self.assertEqual(service.reads, 3)

    def test_an_order_left_in_exception_stays_open(self):
        self.assertEqual(self.close(States("ORDER_EXCEPTION")), {"A": "ORDER_EXCEPTION"})

    def test_a_state_the_drill_does_not_know_stays_open(self):
        self.assertEqual(self.close(States("ORDER_SOMETHING_NEW")), {"A": "ORDER_SOMETHING_NEW"})


def frame(alarms: list[tuple[str, str]], steps: list[dict] | None = None) -> dict:
    """A fleet frame of CONDUIT-02 faulted after its start-up check, its alarms by
    code and grade, each raised in this frame."""
    robot = {"serial_number": "CONDUIT-02", "robot_id": "r2", "status": "Fault", "run_state": "Idle"}
    if steps is not None:
        robot["self_check"] = {"occasion": "Boot", "finished": True, "steps": steps}
    return {
        "robots": [robot],
        "alarms": [{"source": "r2", "code": code, "grade": grade} for code, grade in alarms],
        "events": [{"kind": "AlarmRaised", "robot_id": "r2", "code": code} for code, _ in alarms],
    }


def verdict(*frames: dict) -> list[str]:
    """What the drill finds failed for a scanner whose self test fails, over `frames`."""
    robot = drill.Robot("CONDUIT-02", "self_test_fails")
    for at, each in enumerate(frames):
        robot.take(each, float(at))
    return drill.judge(robot)


class SelfTestFailsTest(unittest.TestCase):
    FAILED_STEP = [{"item": "SafetySelfTest", "state": "Failed", "code": "SAFETY_SELF_TEST_FAILED"}]

    def test_a_fault_on_another_alarm_does_not_pass(self):
        self.assertTrue(verdict(frame([("DEVICE_NO_ANSWER_AT_BOOT", "Critical")])))

    def test_the_scanner_failing_its_self_test_passes(self):
        self.assertEqual(verdict(frame([("SAFETY_SELF_TEST_FAILED", "Critical"), ("CRITICAL_FAULT", "Critical")],
                                       self.FAILED_STEP)), [])

    def test_the_alarm_without_the_failed_step_does_not_pass(self):
        self.assertTrue(verdict(frame([("SAFETY_SELF_TEST_FAILED", "Critical")])))

    def test_the_alarm_below_critical_does_not_pass(self):
        self.assertTrue(verdict(frame([("SAFETY_SELF_TEST_FAILED", "Warning")], self.FAILED_STEP)))

    def test_the_alarm_below_critical_before_it_turns_critical_does_not_pass(self):
        self.assertTrue(verdict(frame([("SAFETY_SELF_TEST_FAILED", "Warning")], self.FAILED_STEP),
                                frame([("SAFETY_SELF_TEST_FAILED", "Critical"), ("CRITICAL_FAULT", "Critical")],
                                      self.FAILED_STEP)))


UNCONFIRMED_STEP = [{"item": "BrakeReleaseTest", "state": "Unconfirmed", "code": "BRAKE_REENGAGE_UNCONFIRMED"}]


def drive(warning_until: int, grade: str = "Warning") -> list[dict]:
    """CONDUIT-01's frames from start: two standing with the release test
    unconfirmed, driving away from 3 to 5, standing at 6 and 7, then driving again
    at 8. Its warning stands at `grade` in the frames before `warning_until`."""
    frames = []
    for at in range(9):
        moving = 3 <= at <= 5 or at == 8
        x = {0: 0.0, 1: 0.0, 2: 0.0, 3: 0.4, 4: 1.0, 5: 1.6, 6: 1.8, 7: 1.8, 8: 2.2}[at]
        robot = {"serial_number": "CONDUIT-01", "robot_id": "r1", "status": "Ready",
                 "run_state": "Navigating" if moving else "Idle", "x": x, "y": 0.0,
                 "velocity": 0.5 if moving else 0.0, "current_task": "t" if at >= 2 else None,
                 "self_check": {"occasion": "Boot", "finished": True, "steps": UNCONFIRMED_STEP
                                if at < 6 else [{**UNCONFIRMED_STEP[0], "state": "Passed"}]}}
        alarms = [{"source": "r1", "code": "BRAKE_REENGAGE_UNCONFIRMED", "grade": grade}] if at < warning_until else []
        frames.append({"robots": [robot], "alarms": alarms, "events": []})
    return frames


def brake_verdict(frames: list[dict]) -> list[str]:
    """What the drill finds failed for the robot whose release test did not run,
    every frame read in one go."""
    robot = drill.Robot("CONDUIT-01", "brake_unconfirmed")
    for each in frames:
        robot.take(each, 1.0)
    return drill.judge(robot)


class BrakeUnconfirmedTest(unittest.TestCase):
    def test_the_warning_going_at_the_first_stop_passes(self):
        self.assertEqual(brake_verdict(drive(warning_until=6)), [])

    def test_the_warning_going_a_frame_after_the_first_stop_passes(self):
        self.assertEqual(brake_verdict(drive(warning_until=7)), [])

    def test_the_warning_going_while_it_drives_fails(self):
        self.assertTrue(brake_verdict(drive(warning_until=5)))

    def test_the_warning_going_only_once_it_drives_again_fails(self):
        self.assertTrue(brake_verdict(drive(warning_until=8)))

    def test_the_warning_at_another_grade_fails(self):
        self.assertTrue(brake_verdict(drive(warning_until=6, grade="Caution")))

    def test_the_warning_at_another_grade_when_it_drives_away_fails(self):
        frames = drive(warning_until=6, grade="Caution")
        frames[5]["alarms"][0]["grade"] = "Warning"
        self.assertTrue(brake_verdict(frames))


if __name__ == "__main__":
    unittest.main()
