"""Checks the handover drill's verdicts and its ledger clean-up, offline.

    python deploy/drills/tests/test_handover_drill.py

A robot latched while away passes only standing in its emergency stop once back,
and only when the robot on the link throughout shows the latch was read back at
all. The work of a robot rebooted mid-task passes only on the fleet's word on it:
the order ended or held for a person, and the robot taking work again; an alarm
that says only that the robot stands is no such word. A pause lost on its way
passes only when it was lost, not merely late, and the robot then stands paused
and stays so, clear of the robot it was kept from. A robot put at a node on a
way let on passes only when the robot let on is paused for it and stays so,
resumed by nothing, alarmed once held past its stall timeout, then resumed once
when the way is clear and not paused again. The rows the drill adds to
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
    """The latch ledger as rows of (id, engaged), answering the drill's queries. The
    stops of the ids in `of_one` are each of one robot, the rest the whole fleet's."""

    def __init__(self, rows, of_one=()):
        self.rows = list(rows)
        self.of_one = set(of_one)

    def sql(self, query):
        if query.startswith("SELECT coalesce(max(id), 0)"):
            return [[str(max((i for i, _ in self.rows), default=0))]]
        if query.startswith("SELECT engaged"):
            rows = [r for r in self.rows if "robot_id IS NULL" not in query or r[0] not in self.of_one]
            return [["t" if rows[-1][1] else "f"]] if rows else []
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


class PutAtNodeTest(unittest.TestCase):
    HELD = dict(let_go=0, moved=0, pauses_held=1, resumes_held=0, apart=4.6, alarmed=["robot_drive_stalled"])
    CLEAR = dict(resumes_clear=1, resumed_after=0.8, pauses_after=0, reached=True)

    def judge(self, paused_before=False, stood_after=0.6, **changed):
        return drill.judge_put_at_node(paused_before, stood_after, **{**self.HELD, **self.CLEAR, **changed})

    def test_paused_held_and_resumed_once_passes(self):
        self.assertEqual(self.judge(), [])

    def test_a_robot_paused_before_the_put_shows_nothing(self):
        failed = self.judge(paused_before=True)
        self.assertEqual(len(failed), 1)
        self.assertIn("before", failed[0])

    def test_no_pause_for_the_robot_at_the_node_fails(self):
        failed = self.judge(stood_after=None)
        self.assertEqual(len(failed), 1)
        self.assertIn("did not read the robot at the node", failed[0])

    def test_a_resume_while_the_body_stands_fails_and_says_whose_doing(self):
        by_fleet = self.judge(let_go=1, resumes_held=1)
        self.assertEqual(len(by_fleet), 1)
        self.assertIn("the fleet sending Resume 1 times", by_fleet[0])
        unheeded = self.judge(resumes_held=1)
        self.assertEqual(len(unheeded), 1)
        self.assertIn("sent", unheeded[0])

    def test_pauses_sent_over_and_over_to_a_robot_holding_still_fail(self):
        failed = self.judge(pauses_held=drill.PAUSES_HELD_MAX + 1)
        self.assertEqual(len(failed), 1)
        self.assertIn("holding still", failed[0])

    def test_held_past_the_stall_timeout_with_no_alarm_fails(self):
        failed = self.judge(alarmed=[])
        self.assertEqual(len(failed), 1)
        self.assertIn("no alarm", failed[0])

    def test_not_resumed_once_the_way_is_clear_fails(self):
        failed = self.judge(resumes_clear=0, resumed_after=None, reached=False)
        self.assertEqual(len(failed), 3)

    def test_resumed_then_paused_again_fails(self):
        failed = self.judge(resumes_clear=2, pauses_after=1)
        self.assertEqual(len(failed), 2)
        self.assertIn("not one", failed[0])
        self.assertIn("paused", failed[1])

    def test_standing_too_near_the_robot_put_there_fails(self):
        failed = self.judge(apart=0.6)
        self.assertEqual(len(failed), 1)
        self.assertIn("nearer than", failed[0])


# The scene stands a listener of its own in for the class its listener builds on.
INTERRUPTS = drill.Interrupts


class Scene:
    """Scene (4) run offline: the two robots, their alarms and the interrupts the
    fleet sends CONDUIT-02, on a clock the scene owns.

    CONDUIT-02 stands paused from the moment CONDUIT-01 is heard at SDB1 until
    0.8 s after CONDUIT-01 is heard back at W2, and its order completes
    `arrives` s after that hearing. `resumes` are the times after it at which the
    fleet sends a Resume. A listener not `listening` has left the broker by the
    time the scene counts what was sent.
    """

    def __init__(self, resumes, arrives, listening=True):
        self.now = 1000.0
        self.resumes, self.arrives = resumes, arrives
        self.sends = []
        self.listening = listening
        self.c1_at, self.c1_up = drill.CARRIED_TO[1], False
        self.put = self.cleared = None
        self.moving = False
        self.robot, self.standing = {}, {}
        self.pump()

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds
        self.pump()

    def pump(self):
        under_way = self.moving and (self.put is None or
                                     (self.cleared is not None and self.now >= self.cleared + 0.8))
        self.robot.update({
            drill.C1: {"x": self.c1_at[0], "y": self.c1_at[1], "status": "Ready"},
            drill.C2: {"x": 8.0, "y": 5.0, "status": "Ready", "velocity": 1.0 if under_way else 0.0,
                       "paused": self.moving and self.put is not None and not under_way,
                       "current_task": "task" if self.moving else None},
        })

    def say(self, _text):
        pass

    def robot_id(self, serial):
        return serial

    def start_robot(self, fresh, boot, start=None):
        self.c1_at, self.c1_up = start, True
        if boot == 2:
            self.put = self.now
            self.sends.append((self.now, drill.PAUSE))
        if boot == 3:
            self.cleared = self.now
            self.sends += [(self.now + after, drill.RESUME) for after in self.resumes]
        self.pump()
        scene = self

        class Server:
            pid = boot

            def kill(self):
                scene.c1_up = False

            def wait(self):
                pass

            def poll(self):
                return None if scene.c1_up else 1

        return Server()

    def move(self, _w, _serial, _node):
        self.moving = True
        self.pump()
        return "order"

    def order_status(self, _method, _request):
        done = self.cleared is not None and self.now >= self.cleared + self.arrives
        return {"state": "ORDER_COMPLETED" if done else "ORDER_PROCESSING"}

    def alarms_on(self, _w, serial):
        if serial == drill.C2:
            return ["robot_drive_stalled"]
        return [] if self.c1_up else [drill.COMMS_LOST]

    def listener(self, _robot_id):
        scene = self

        class Listener(INTERRUPTS):
            def __init__(self):
                self.thread = unittest.mock.Mock(is_alive=lambda: scene.listening)

            @property
            def heard(self):
                return [(t, "sent", {2: kind}) for t, kind in scene.sends if t <= scene.now]

            def stop(self, _path):
                pass

        return Listener()

    def run(self):
        stand_ins = dict(
            time=self, run_robot_of_its_own=self.start_robot, Interrupts=self.listener, move=self.move,
            grpc=self.order_status, alarms_on=self.alarms_on, http=lambda *a, **k: {"timeout_s": 30},
            token=lambda: "", world_hash=lambda: "found", draw=lambda _lanes: None, close=lambda _orders: [],
            drive=lambda *a: True, keep_logs=lambda _tag: None)
        with unittest.mock.patch.multiple(drill, **stand_ins):
            return drill.run_put_at_node(self, None)


class PutAtNodeWatchTest(unittest.TestCase):
    def failed_once(self, resumes, arrives):
        failed = Scene(resumes, arrives).run()
        self.assertEqual(len(failed), 1, failed)
        self.assertIn("2 Resumes", failed[0])

    def test_one_resume_passes(self):
        self.assertEqual(Scene(resumes=[0.0], arrives=60).run(), [])

    def test_no_resume_fails(self):
        failed = Scene(resumes=[], arrives=60).run()
        self.assertEqual(len(failed), 1, failed)
        self.assertIn("0 Resumes", failed[0])

    def test_a_listener_that_left_the_broker_passes_nothing(self):
        failed = Scene(resumes=[0.0], arrives=60, listening=False).run()
        self.assertEqual(len(failed), 1, failed)
        self.assertIn("left the broker", failed[0])

    def test_a_resume_sent_again_after_the_robot_moved_fails(self):
        self.failed_once(resumes=[0.0, 2.0], arrives=60)

    def test_a_resume_sent_again_after_the_order_ended_inside_the_window_fails(self):
        self.failed_once(resumes=[0.0, 6.0], arrives=3)

    def test_a_resume_sent_again_late_in_the_drive_fails(self):
        self.failed_once(resumes=[0.0, 30.0], arrives=60)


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

    def test_a_stop_of_one_robot_is_not_the_fleets(self):
        for fleets, engaged in (([], False), ([(1, False)], False), ([(1, True)], True)):
            ledger = Ledger([*fleets, (2, True)], of_one=[2])
            with unittest.mock.patch.object(drill, "sql", ledger.sql):
                self.assertEqual(drill.Latch().engaged_before, engaged, fleets)


if __name__ == "__main__":
    unittest.main()
