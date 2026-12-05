"""Checks the handover drill's verdicts and its ledger clean-up, offline.

    python deploy/drills/tests/test_handover_drill.py

A robot latched while away passes only standing in its emergency stop once back,
and only when the robot on the link throughout shows the latch was read back at
all. The work of a robot rebooted mid-task passes only on the fleet's word on it:
the order ended or held for a person, and the robot taking work again; an alarm
that says only that the robot stands is no such word. A pause lost on its way
passes only when it was lost, not merely late, and the robot then stands paused
and stays so, clear of the robot it was kept from. The rows the drill adds to
the latch ledger go again, the rows it found stay.
"""

import importlib.util
import pathlib
import sys
import unittest
import unittest.mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
spec = importlib.util.spec_from_file_location("handover_drill", HERE.parent / "handover_drill.py")
drill = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drill)


class Ledger:
    """The latch ledger as rows of (id, engaged), answering the drill's queries."""

    def __init__(self, rows):
        self.rows = list(rows)

    def sql(self, query):
        if query.startswith("SELECT coalesce(max(id), 0)"):
            return [[str(max((i for i, _ in self.rows), default=0))]]
        if query.startswith("SELECT engaged"):
            return [["t" if self.rows[-1][1] else "f"]] if self.rows else []
        if query.startswith("INSERT"):
            self.rows.append((max((i for i, _ in self.rows), default=0) + 1, True))
            return []
        base = int(query.split("id > ")[1].split()[0])
        if query.startswith("DELETE"):
            self.rows = [(i, e) for i, e in self.rows if i <= base]
            return []
        return [[str(i), "t" if e else "f"] for i, e in self.rows if i > base]


class LatchedTest(unittest.TestCase):
    def test_the_robot_back_in_its_stop_passes(self):
        self.assertEqual(drill.judge_latched(["ESTOP_REQUESTED"], True, ["ESTOP_REQUESTED"]), [])

    def test_the_robot_back_with_no_emergency_alarm_fails(self):
        failed = drill.judge_latched([], True, ["ESTOP_REQUESTED"])
        self.assertEqual(len(failed), 1)
        self.assertIn("no Emergency alarm", failed[0])

    def test_the_robot_in_its_stop_but_moving_fails(self):
        failed = drill.judge_latched(["ESTOP_REQUESTED"], False, ["ESTOP_REQUESTED"])
        self.assertEqual(len(failed), 1)
        self.assertIn("still moving", failed[0])

    def test_a_latch_never_read_back_fails_whatever_the_cut_robot_shows(self):
        failed = drill.judge_latched(["ESTOP_REQUESTED"], True, [])
        self.assertEqual(len(failed), 1)
        self.assertIn("not read back", failed[0])


class RebootedTest(unittest.TestCase):
    def test_work_ended_by_the_fleet_and_the_robot_free_passes(self):
        self.assertEqual(drill.judge_reboot("ORDER_FAILED", False, True, True), [])
        self.assertEqual(drill.judge_reboot("ORDER_COMPLETED", False, True, True), [])

    def test_work_held_for_a_person_passes_with_the_robot_held(self):
        self.assertEqual(drill.judge_reboot("ORDER_PROCESSING", True, False, None), [])

    def test_an_order_left_open_fails_though_an_alarm_stands(self):
        failed = drill.judge_reboot("ORDER_PROCESSING", False, False, None)
        self.assertEqual(len(failed), 2)
        self.assertIn("neither ended", failed[0])

    def test_a_cancelled_order_fails(self):
        failed = drill.judge_reboot("ORDER_CANCELLED", False, True, True)
        self.assertEqual(len(failed), 1)

    def test_a_robot_left_on_ended_work_fails(self):
        failed = drill.judge_reboot("ORDER_FAILED", False, False, None)
        self.assertEqual(len(failed), 1)
        self.assertIn("does not take work again", failed[0])

    def test_a_robot_standing_ready_that_refuses_new_work_fails(self):
        failed = drill.judge_reboot("ORDER_FAILED", False, True, False)
        self.assertEqual(len(failed), 1)
        self.assertIn("did not carry out a new order", failed[0])


class LostPauseTest(unittest.TestCase):
    # dropped, paused while deaf, pauses sent while deaf, stood after, let go, resumes, apart
    LOST = dict(dropped=True, paused_deaf=False, pauses_deaf=4)
    # pauses sent once heard again, frames moved while to stand paused
    HELD = dict(resent=1, moved=0)

    def test_a_lost_pause_sent_again_and_held_passes(self):
        self.assertEqual(drill.judge_lost_pause(**self.LOST, stood_after=1.8, let_go=0, resumes=0, apart=2.0,
                                                **self.HELD), [])

    def test_a_lost_pause_not_sent_again_fails(self):
        failed = drill.judge_lost_pause(**self.LOST, stood_after=1.8, let_go=0, resumes=0, apart=2.0,
                                        resent=0, moved=0)
        self.assertEqual(len(failed), 1)
        self.assertIn("not sent again", failed[0])

    def test_a_robot_paused_by_its_flag_alone_moving_on_fails(self):
        failed = drill.judge_lost_pause(**self.LOST, stood_after=1.8, let_go=0, resumes=0, apart=2.0,
                                        resent=1, moved=120)
        self.assertEqual(len(failed), 1)
        self.assertIn("moved in 120 frames", failed[0])

    def test_a_pause_heard_late_on_a_link_that_stayed_up_fails(self):
        failed = drill.judge_lost_pause(False, False, 4, 1.8, 0, 0, 2.0, **self.HELD)
        self.assertEqual(len(failed), 1)
        self.assertIn("came late, not lost", failed[0])

    def test_a_robot_that_stood_while_deaf_lost_nothing(self):
        failed = drill.judge_lost_pause(True, True, 4, 0.1, 0, 0, 2.0, **self.HELD)
        self.assertEqual(len(failed), 1)
        self.assertIn("no pause was lost", failed[0])

    def test_no_pause_sent_while_deaf_fails(self):
        failed = drill.judge_lost_pause(True, False, 0, 1.8, 0, 0, 2.0, **self.HELD)
        self.assertEqual(len(failed), 1)
        self.assertIn("shadow never reached", failed[0])

    def test_no_pause_after_hearing_again_fails(self):
        failed = drill.judge_lost_pause(**self.LOST, stood_after=None, let_go=0, resumes=0, apart=None,
                                        **self.HELD)
        self.assertEqual(len(failed), 1)
        self.assertIn("not standing paused", failed[0])

    def test_a_pause_let_go_fails_and_says_whose_doing(self):
        by_fleet = drill.judge_lost_pause(**self.LOST, stood_after=1.8, let_go=1, resumes=1, apart=2.0,
                                          **self.HELD)
        self.assertEqual(len(by_fleet), 1)
        self.assertIn("the fleet sending Resume 1 times", by_fleet[0])
        by_robot = drill.judge_lost_pause(**self.LOST, stood_after=1.8, let_go=1, resumes=0, apart=2.0,
                                          **self.HELD)
        self.assertIn("with no Resume from the fleet", by_robot[0])

    def test_standing_too_near_the_stopped_robot_fails(self):
        failed = drill.judge_lost_pause(**self.LOST, stood_after=1.8, let_go=0, resumes=0, apart=0.6,
                                        **self.HELD)
        self.assertEqual(len(failed), 1)
        self.assertIn("nearer than", failed[0])


class WireTest(unittest.TestCase):
    def test_an_interrupt_reads_its_kind_and_request(self):
        # request_id = "r1" (field 1, length-delimited), kind = PAUSE (field 2, varint)
        fields = drill.fields_of(b"\x0a\x02r1\x10\x03")
        self.assertEqual(fields, {1: b"r1", 2: drill.PAUSE})

    def test_a_varint_over_one_byte_and_a_fixed_field_are_read(self):
        fields = drill.fields_of(b"\x08\xac\x02\x1d\x01\x02\x03\x04\x10\x04")
        self.assertEqual(fields, {1: 300, 3: b"\x01\x02\x03\x04", 2: drill.RESUME})

    def test_a_packet_carries_its_remaining_length(self):
        self.assertEqual(drill.mqtt_packet(0xC0, b""), b"\xc0\x00")
        self.assertEqual(drill.mqtt_packet(0x30, b"x" * 200)[:3], b"\x30\xc8\x01")


class LatchLedgerTest(unittest.TestCase):
    def test_the_rows_added_go_and_the_rows_found_stay(self):
        ledger = Ledger([(1, True), (2, False)])
        with unittest.mock.patch.object(drill, "sql", ledger.sql):
            latch = drill.Latch()
            self.assertFalse(latch.engaged_before)
            latch.engage()
            self.assertEqual(latch.added(), [["3", "t"]])
            self.assertEqual(latch.take_back(), [])
        self.assertEqual(ledger.rows, [(1, True), (2, False)])

    def test_a_latch_engaged_already_is_seen(self):
        ledger = Ledger([(1, True)])
        with unittest.mock.patch.object(drill, "sql", ledger.sql):
            self.assertTrue(drill.Latch().engaged_before)


if __name__ == "__main__":
    unittest.main()
