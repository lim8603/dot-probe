"""Checks the fleet restart drill's reading of the stack's logs, offline.

    python deploy/drills/tests/test_fleet_restart_drill.py

The drill decides when to kill the fleet from a line in its log and whether a
scene reached its gap from robot-sim's; a line it fails to read leaves a scene
NOT REACHED or, worse, passed on work the robot took before the kill.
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


def setUpModule():
    # The drill's world opens the fleet's event stream; offline there is none.
    stream = unittest.mock.patch.object(sys.modules[drill.World.__module__], "Stream")
    stream.start()
    unittest.addModuleCleanup(stream.stop)


C1_ID ="11111111-1111-1111-1111-111111111111"
TASK = "6d90f51d-04c1-4663-b134-674c5c4216b2"
# As the fleet writes them to its log: coloured level and target, fields after the message.
MOVED = (f"2026-11-21T11:10:39.898722Z \x1b[32m INFO\x1b[0m \x1b[2mprobe_fleet_server::fleet_core\x1b[0m\x1b[2m:\x1b[0m "
         f"moving an idle robot out of the way \x1b[3mrobot\x1b[0m\x1b[2m=\x1b[0m{C1_ID} "
         f"\x1b[3mwaiting\x1b[0m\x1b[2m=\x1b[0m[22222222-2222-2222-2222-222222222222] \x1b[3mnode\x1b[0m\x1b[2m=\x1b[0mW1\n")


class OrdersTest(unittest.TestCase):
    ORDER, MISSION = "0f0e8a4c-0000-4000-8000-000000000001", "0f0e8a4c-0000-4000-8000-000000000002"

    def frame(self, wall_ms: int, waits: bool, level: int = 1) -> dict:
        return {"wall_time_ms": wall_ms, "robots": [], "alarms": [],
                "missions": [{"mission_id": self.MISSION, "waiting_for_robot": waits}],
                "orders": [{"order_id": C1_ID, "external_id": self.ORDER, "mission_ids": [self.MISSION], "priority": level,
                            "priority_by": "order"}]}

    def test_an_order_goes_when_its_mission_first_waits_for_no_robot(self):
        w = drill.RestartWorld(still_s=60.0)
        w.take(0.0, self.frame(1000, True))
        self.assertNotIn(self.ORDER, w.went)
        w.take(0.0, self.frame(2000, False))
        w.take(0.0, self.frame(3000, False))
        self.assertEqual(w.went[self.ORDER], 2.0)

    def test_the_new_run_is_read_at_its_first_listing(self):
        w = drill.RestartWorld(still_s=60.0)
        w.after = after = drill.AfterRestart(w, killed_ms=1500)
        w.take(0.0, self.frame(1000, True, 3))
        self.assertEqual(after.orders, {})
        w.take(0.0, self.frame(2000, True, 2))
        w.take(0.0, self.frame(3000, False, 1))
        self.assertEqual(after.orders[self.ORDER], (2, "order", True))

    def test_the_order_they_went_in(self):
        self.assertEqual(drill.order_verdict({"b": 1.0, "a": 2.0}, ["b", "a"]), [])
        self.assertEqual(drill.order_verdict({"b": 1.0, "a": 1.0}, ["b", "a"]), [])
        self.assertEqual(len(drill.order_verdict({"b": 3.0, "a": 2.0}, ["b", "a"])), 1)
        self.assertEqual(len(drill.order_verdict({"a": 2.0}, ["b", "a"])), 1)


class AskAfterRestartTest(unittest.TestCase):
    """The requests of the new run, by which orders a robot had by then."""

    def ask(self, went: set[str], refuse: set[str] = frozenset()) -> tuple[list[tuple], list[str], list[str]]:
        w = drill.RestartWorld(still_s=60.0)
        w.went = dict.fromkeys(went, 1.0)
        asked = []

        def answer(order, level, message=None):
            asked.append((order, level, message))
            return {"refusal": "PRIORITY_REFUSAL_ASSIGNED"} if order in refuse else {"accepted": True}

        with unittest.mock.patch.object(drill, "ask_priority", answer):
            return asked, *drill.ask_after_restart(w, "second", "third", "m-1")

    def test_both_are_sent_while_the_orders_wait(self):
        asked, refused, unsent = self.ask(set())
        self.assertEqual(asked, [("third", drill.URGENT, None), ("second", drill.HIGH, "m-1")])
        self.assertEqual((refused, unsent), ([], []))

    def test_the_level_asked_anew_is_sent_of_an_order_a_robot_has_too(self):
        asked, refused, unsent = self.ask({"third"})
        self.assertIn(("third", drill.URGENT, None), asked)
        self.assertEqual((refused, unsent), ([], []))
        _, refused, _ = self.ask({"third"}, refuse={"third"})
        self.assertEqual(len(refused), 1)

    def test_a_message_not_sent_again_is_said(self):
        asked, refused, unsent = self.ask({"second", "third"})
        self.assertEqual([order for order, _, _ in asked], ["third"])
        self.assertEqual((refused, len(unsent)), ([], 1))


class UnfitTest(unittest.TestCase):
    def test_low_and_uncharged_with_no_alarm_passes(self):
        self.assertEqual(drill.unfit_verdict([0.297, 0.296], 0.3, []), ([], []))

    def test_an_alarm_fails_and_a_gap_does_not_pass(self):
        self.assertEqual(drill.unfit_verdict([0.297], 0.3, ["raised"]), (["raised"], []))
        self.assertEqual(len(drill.unfit_verdict([0.31, 0.29], 0.3, [])[1]), 1)
        self.assertEqual(len(drill.unfit_verdict([], 0.3, [])[1]), 1)

    def test_a_battery_not_said_reads_as_no_level(self):
        self.assertFalse(drill.soc({"battery": None}) <= 0.3)
        self.assertFalse(drill.soc({}) > 0.3)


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
        self.path.write_text(MOVED)
        log.restarted()
        self.assertEqual(log.find(drill.MOVED_ASIDE).group(1), C1_ID)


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


class RouteLinesTest(unittest.TestCase):
    """The lines the route run counts, as robot-sim and the fleet log them."""

    def test_an_answer_about_the_route_names_its_task_and_nodes(self):
        line = (f"2026-12-20T07:00:01.000000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: "
                f"said the route held for task {TASK} (4 nodes)")
        self.assertEqual(drill.SAID_ROUTE.search(line).groups(), (TASK, "4"))

    def test_an_answer_that_holds_no_route_names_no_task(self):
        line = ("2026-12-20T07:00:01.000000Z  INFO probe_robot_server::fleet_link::mqtt: fleet link: "
                "said the route held for task  (0 nodes)")
        self.assertEqual(drill.SAID_ROUTE.search(line).groups(), ("", "0"))

    def test_a_dropped_release_names_its_task(self):
        line = (f"2026-12-20T07:00:01.000000Z  INFO probe_robot_server::fleet_link: fleet link: "
                f'dropped a release of task {TASK} for route "", not the one held')
        self.assertEqual(drill.DROPPED_RELEASE.search(line).group(1), TASK)

    def test_a_release_sent_again_names_its_robot_once_coloured_fields_are_out(self):
        line = (f"2026-12-20T07:00:01.000000Z \x1b[33m WARN\x1b[0m probe_fleet_server::fleet_core::traffic: "
                f"a robot holds less of its route than released: sent again "
                f"\x1b[3mrobot\x1b[0m\x1b[2m=\x1b[0m{C1_ID} \x1b[3muntil\x1b[0m\x1b[2m=\x1b[0m3")
        self.assertEqual(drill.SENT_AGAIN.search(drill.ANSI.sub("", line)).group(1), C1_ID)

    def test_a_route_taken_back_names_its_robot_and_task(self):
        line = (f"2026-12-20T07:00:01.000000Z  INFO probe_fleet_server::fleet_core::route_word: "
                f"route taken back from the robot that drives it robot={C1_ID} task={TASK} nodes=4")
        self.assertEqual(drill.TAKEN_BACK.search(line).groups(), (C1_ID, TASK))

    def test_both_dropped_answers_name_their_robot(self):
        unfit = (f"2026-12-20T07:00:01.000000Z  WARN probe_fleet_server::fleet_core::route_word: "
                 f"a route answer does not fit the name the robot gives, the try the fleet holds or "
                 f"the layout: dropped, asked again robot={C1_ID} task={TASK} nodes=4")
        other = (f"2026-12-20T07:00:01.000000Z DEBUG probe_fleet_server::fleet_core::route_word: "
                 f"a route answer about other work than the robot reports now is dropped "
                 f"robot={C1_ID} task={TASK}")
        for line in (unfit, other):
            self.assertEqual(drill.ANSWER_DROPPED.search(line).group(1), C1_ID)

    def test_the_route_is_taken_out_of_one_task_only(self):
        query = drill.STRIP_ROUTE.format(task=drill.uuid.UUID(TASK))
        self.assertIn("'{dag,tasks}'", query)
        self.assertEqual(query.count(f"'{TASK}'"), 2)

    def test_a_task_that_is_no_uuid_is_refused_before_any_query(self):
        with self.assertRaises(ValueError):
            drill.strip_route("x'; DROP TABLE ledger.orders; --")


class RouteVerdictTest(unittest.TestCase):
    ROUTE = ["N1", "N3", "P1"]

    def verdict(self, strip=True, stripped=1, after=ROUTE, said=1, taken_back=1, answers_dropped=0,
                dropped=0, sent_again=0, alarms=frozenset(), cancelled=False):
        return drill.route_verdict(strip, stripped, self.ROUTE, after, said, taken_back,
                                   answers_dropped, dropped, sent_again, set(alarms), cancelled)

    def test_asked_but_never_taken_back_fails(self):
        self.assertIn("never took the route back", self.verdict(taken_back=0)[0][0])

    def test_a_dropped_answer_fails(self):
        self.assertIn("dropped 1 answer", self.verdict(answers_dropped=1)[0][0])

    def test_taken_back_with_the_route_in_the_ledger_fails(self):
        failures, _ = self.verdict(strip=False, stripped=0, said=0, taken_back=1)
        self.assertEqual(len(failures), 1)
        self.assertIn("its ledger held", failures[0])

    def test_asked_and_held_the_route_sent_passes(self):
        self.assertEqual(self.verdict(), ([], []))

    def test_a_route_planned_anew_fails(self):
        failures, _ = self.verdict(after=["N3", "P1"])
        self.assertEqual(len(failures), 1)
        self.assertIn("not the route sent", failures[0])

    def test_never_asked_with_the_route_out_of_the_ledger_fails(self):
        self.assertIn("never asked", self.verdict(said=0)[0][0])

    def test_asked_for_a_route_the_ledger_held_fails(self):
        self.assertIn("ledger held", self.verdict(strip=False, stripped=0, said=1, taken_back=0)[0][0])

    def test_with_the_route_in_the_ledger_and_not_asked_passes(self):
        self.assertEqual(self.verdict(strip=False, stripped=0, said=0, taken_back=0), ([], []))

    def test_nothing_to_take_out_is_not_reached(self):
        self.assertEqual(self.verdict(stripped=0)[1], ["the ledger held no route for the task to take out"])

    def test_releases_lost_an_unconfirmed_alarm_or_a_cancel_each_fail(self):
        failures, _ = self.verdict(dropped=1, sent_again=drill.SENT_AGAIN_MAX + 1,
                                   alarms={drill.ROUTE_UNCONFIRMED}, cancelled=True)
        self.assertEqual(len(failures), 4)

    def test_a_release_sent_again_once_or_twice_passes(self):
        self.assertEqual(self.verdict(sent_again=drill.SENT_AGAIN_MAX), ([], []))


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
    """The way round the door goes off and back on through the live layer: on again by every way
    out of a run, a switch that failed half way included, and never over an operator's override."""

    LINKS = "/solutions/s1/overrides/link/"

    def setUp(self):
        import door_drill
        self.door_drill = door_drill
        self.calls = []
        self.pending = [True, False]
        self.standing = []
        self.failing = set()

        def http(method, url, _bearer=None, body=None):
            path = url.rsplit("/api/v1", 1)[-1]
            self.calls.append((method, path, body))
            if (method, path.rsplit("/", 1)[-1]) in self.failing:
                raise TimeoutError("timed out")
            if url.endswith("/auth/login"):
                return {"access_token": "t"}
            if url.endswith("/solutions?page_size=100&filter[lifecycle]=live"):
                return {"items": [{"id": "s1", "name": "dev-robot-cells", "lifecycle": "live"}]}
            if url.endswith("/delivery"):
                return {"pending": self.pending.pop(0) if self.pending else False}
            if method == "GET" and url.endswith("/overrides"):
                return self.standing
            return {}

        unittest.mock.patch.object(door_drill, "http", http).start()
        unittest.mock.patch.object(door_drill.time, "sleep", lambda _s: None).start()
        unittest.mock.patch("builtins.print").start()

    def tearDown(self):
        unittest.mock.patch.stopall()

    def writes(self):
        return [(m, u.removeprefix(self.LINKS)) for m, u, _ in self.calls if m in ("PUT", "DELETE")]

    def never_delivered(self):
        self.pending = [True] * 100
        unittest.mock.patch.object(self.door_drill.WayRound, "DELIVERY_S", 0.0).start()

    def test_off_waits_for_the_fleet_and_on_clears_the_override(self):
        way = self.door_drill.WayRound()
        way.off()
        self.assertEqual(self.writes(), [("PUT", "L-R1-R2"), ("PUT", "L-R2-R1")])
        self.assertEqual(sum(1 for m, u, _ in self.calls if u.endswith("/delivery")), 2)
        way.on()
        self.assertEqual(self.writes()[2:], [("DELETE", "L-R1-R2"), ("DELETE", "L-R2-R1")])

    def test_a_failed_door_run_turns_the_way_on_again(self):
        def scene(_d):
            raise SystemExit("FAIL: a scene")

        with unittest.mock.patch.object(drill, "run_door_scene", scene), unittest.mock.patch.object(
                drill, "WayRound", self.door_drill.WayRound):
            with self.assertRaises(SystemExit):
                drill.run_door(None)
        self.assertEqual([m for m, _ in self.writes()], ["PUT", "PUT", "DELETE", "DELETE"])

    def test_a_second_switch_that_fails_leaves_the_first_on_again(self):
        self.failing = {("PUT", "L-R2-R1")}
        with self.assertRaises(TimeoutError):
            with self.door_drill.WayRound():
                self.fail("the run went on with the way half off")
        self.assertEqual(self.writes(), [("PUT", "L-R1-R2"), ("PUT", "L-R2-R1"),
                                         ("DELETE", "L-R1-R2"), ("DELETE", "L-R2-R1")])

    def test_a_switch_the_fleet_never_takes_is_cleared(self):
        self.never_delivered()
        with self.assertRaises(SystemExit):
            with self.door_drill.WayRound():
                self.fail("the run went on before the fleet took the way off")
        self.assertEqual([m for m, _ in self.writes()], ["PUT", "PUT", "DELETE", "DELETE"])

    def test_one_clear_that_fails_still_clears_the_other_and_fails_the_run(self):
        self.failing = {("DELETE", "L-R1-R2")}
        with self.assertRaises(SystemExit) as ended:
            with self.door_drill.WayRound():
                pass
        self.assertIn("L-R1-R2 not cleared", str(ended.exception))
        self.assertEqual(self.writes()[2:], [("DELETE", "L-R1-R2"), ("DELETE", "L-R2-R1")])

    def test_a_clear_that_fails_does_not_hide_the_run_s_own_failure(self):
        self.failing = {("DELETE", "L-R2-R1")}
        with self.assertRaises(ValueError):
            with self.door_drill.WayRound():
                raise ValueError("a scene")
        self.assertEqual(self.writes()[2:], [("DELETE", "L-R1-R2"), ("DELETE", "L-R2-R1")])

    def test_an_operator_s_override_is_refused_before_anything_is_set(self):
        self.standing = [{"kind": "link", "object_id": "L-R2-R1", "enabled": False, "reason": "floor repair"}]
        with self.assertRaises(SystemExit) as ended:
            with self.door_drill.WayRound():
                self.fail("the run went on over the operator's override")
        self.assertIn("operator's override", str(ended.exception))
        self.assertIn("floor repair", str(ended.exception))
        self.assertEqual(self.writes(), [])

    def test_an_override_on_another_link_is_left_alone(self):
        self.standing = [{"kind": "link", "object_id": "L-N1-N3", "enabled": False, "reason": "floor repair"}]
        with self.door_drill.WayRound():
            pass
        self.assertEqual([u for _, u in self.writes()], ["L-R1-R2", "L-R2-R1", "L-R1-R2", "L-R2-R1"])

    def test_an_override_a_killed_run_left_is_taken_as_the_drill_s_own(self):
        self.standing = [{"kind": "link", "object_id": "L-R1-R2", "enabled": False,
                          "reason": "door drill: the way round the door off, for the door to be the way"}]
        with self.door_drill.WayRound():
            pass
        self.assertEqual(self.writes()[2:], [("DELETE", "L-R1-R2"), ("DELETE", "L-R2-R1")])

    def test_the_scene_s_way_back_on_and_off_again_is_cleared_once_at_the_end(self):
        with self.door_drill.WayRound() as way:
            way.on()
            way.off()
        self.assertEqual([m for m, _ in self.writes()], ["PUT", "PUT", "DELETE", "DELETE", "PUT", "PUT",
                                                         "DELETE", "DELETE"])


class TookTwiceTest(unittest.TestCase):
    """A task taken twice is two robots on it or work done twice, not the fleet sending it again."""

    T0 = datetime(2026, 11, 22, 6, 26)

    def judge(self, *events):
        log = unittest.mock.Mock()
        log.lines.return_value = [(self.T0, task, what) for task, what in events]
        return drill.took_twice(log)

    def test_a_task_sent_again_after_a_give_way_cancel_is_not_taken_twice(self):
        self.assertEqual(self.judge((TASK, "took"), (TASK, "cancelled"), (TASK, "took"), (TASK, "done")), [])

    def test_a_task_sent_again_after_it_failed_is_not_taken_twice(self):
        self.assertEqual(self.judge((TASK, "took"), (TASK, "failed: blocked"), (TASK, "took")), [])

    def test_a_task_taken_while_held_is_taken_twice(self):
        self.assertEqual(self.judge((TASK, "took"), (TASK, "took")),
                         [f"task {TASK[:8]} taken again while held"])

    def test_a_task_taken_after_it_was_done_is_taken_twice(self):
        self.assertEqual(self.judge((TASK, "took"), (TASK, "done"), (TASK, "took")),
                         [f"task {TASK[:8]} taken again after it was done"])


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


class ChargeMemoryTest(unittest.TestCase):
    """The memory run's verdicts on the wait the ledger kept and the charger after it."""

    def test_the_wait_left_is_rounded_up_to_10_s(self):
        self.assertEqual(drill.wait_left_s(300, 21.5), 280)
        self.assertEqual(drill.wait_left_s(300, 20.0), 280)
        self.assertEqual(drill.wait_left_s(300, 400.0), 0)

    def test_a_charge_task_is_read_by_its_routes_last_node(self):
        robot = {"current_task": TASK, "route": ["K2", "N3", "N1", "K1"]}
        self.assertEqual(drill.charge_charger(robot), "pl-6")
        self.assertIsNone(drill.charge_charger({**robot, "route": ["K2", "N3", "W1"]}))
        self.assertIsNone(drill.charge_charger({**robot, "current_task": None}))

    def test_sent_early_is_the_wait_lost(self):
        f, gap = drill.sent_verdict(sent_at=100.0, end=200.0, soc_low=True)
        self.assertEqual(gap, [])
        self.assertIn("100 s before", f[0])

    def test_sent_around_the_end_passes(self):
        for at in (171.0, 200.0, 259.0):
            self.assertEqual(drill.sent_verdict(at, 200.0, True), ([], []))

    def test_never_sent_fails_only_with_the_soc_low(self):
        self.assertEqual(len(drill.sent_verdict(None, 200.0, True)[0]), 1)
        f, gap = drill.sent_verdict(None, 200.0, False)
        self.assertEqual(f, [])
        self.assertEqual(len(gap), 1)

    def test_another_charger_first_when_one_is_free(self):
        self.assertEqual(drill.charger_verdict("pl-6", "pl-7", True), ([], []))
        self.assertEqual(len(drill.charger_verdict("pl-7", "pl-7", True)[0]), 1)
        f, gap = drill.charger_verdict("pl-7", "pl-7", False)
        self.assertEqual((f, len(gap)), ([], 1), "a taken charger leaves it unjudged")

    def test_an_alarm_gone_before_the_charge_is_full_is_no_clearing(self):
        full = drill.FullCharge("pl-6", 0.9)
        on_the_way = {"x": 9.57, "y": 14.03, "battery": 0.08}
        self.assertFalse(drill.cleared_after_full_charge(full, on_the_way, standing=False))
        at_k1_charging = {"x": 12.5, "y": 31.5, "battery": 0.6}
        self.assertFalse(drill.cleared_after_full_charge(full, at_k1_charging, standing=False))

    def test_a_full_charge_at_the_charger_sent_to_clears_it_once_the_alarm_is_down(self):
        full = drill.FullCharge("pl-6", 0.9)
        charged = {"x": 12.5, "y": 31.5, "battery": 0.898}
        self.assertFalse(drill.cleared_after_full_charge(full, charged, standing=True))
        driving_off = {"x": 13.8, "y": 30.2, "battery": 0.897}
        self.assertTrue(drill.cleared_after_full_charge(full, driving_off, standing=False),
                        "the charge seen full stays seen as the robot leaves")

    def test_a_full_charge_at_another_charger_is_not_the_one_sent_to(self):
        full = drill.FullCharge("pl-6", 0.9)
        at_k2 = {"x": 14.0, "y": 8.0, "battery": 0.9}
        self.assertFalse(drill.cleared_after_full_charge(full, at_k2, standing=False))


class InTheWayTest(unittest.TestCase):
    """Only a robot standing in the work area other than to charge holds it."""

    def world(self, c2: dict) -> object:
        w = drill.RestartWorld(60.0)
        w.robot = {"CONDUIT-01": {"x": 3.0, "y": 20.0, "status": "Ready"},
                   "CONDUIT-02": {"x": 14.0, "y": 8.0, **c2}}
        return w

    def test_a_robot_faulted_on_its_charger_is_in_the_way(self):
        self.assertEqual(drill.in_the_way(self.world({"status": "Fault"}), "CONDUIT-01"), ["CONDUIT-02"])

    def test_a_robot_charging_at_its_dock_is_not(self):
        self.assertEqual(drill.in_the_way(self.world({"status": "Charging"}), "CONDUIT-01"), [])

    def test_a_robot_outside_the_work_area_is_not(self):
        w = self.world({"status": "Ready"})
        w.robot["CONDUIT-02"].update(x=3.0, y=20.0)
        self.assertEqual(drill.in_the_way(w, "CONDUIT-01"), [])


class StillWatchTest(unittest.TestCase):
    """A robot holding a task that stands with no alarm is noted, unless it is charging."""

    def stands(self, batteries: list[float], status: str = "Charging") -> list:
        w = drill.RestartWorld(60.0)
        w.say = lambda _: None
        for i, battery in enumerate(batteries):
            w.take(i * 10.0, {"robots": [{
                "robot_id": C1_ID, "serial_number": "CONDUIT-01", "x": 12.5, "y": 31.5,
                "current_task": TASK, "status": status, "battery": battery}], "alarms": []})
        return w.unexplained

    def test_a_robot_charging_at_its_charger_is_at_work(self):
        self.assertEqual(self.stands([0.30 + 0.01 * i for i in range(10)]), [])

    def test_a_robot_standing_with_its_battery_flat_is_noted(self):
        self.assertEqual(len(self.stands([0.30] * 10, status="Working")), 1)

    def test_a_robot_stopped_on_its_way_to_charge_is_noted(self):
        self.assertEqual(len(self.stands([0.08 - 0.001 * i for i in range(10)])), 1,
                         "a falling battery is no charge")


class RestingTest(unittest.TestCase):
    """A charge or memory run refuses to start its robot that never charges in the work area."""

    def world(self, c1: tuple[float, float], c2: tuple[float, float]) -> object:
        w = drill.RestartWorld(60.0)
        w.robot = {"CONDUIT-01": {"x": c1[0], "y": c1[1]}, "CONDUIT-02": {"x": c2[0], "y": c2[1]}}
        return w

    def test_the_memory_run_wants_conduit_01_at_w2(self):
        why = drill.resting_out_of_the_way(self.world((14.0, 30.0), (14.0, 10.0)), "memory")
        self.assertIn("CONDUIT-01", why)
        self.assertIn('-RobotStarts "3:23"', why)
        self.assertIsNone(drill.resting_out_of_the_way(self.world((3.0, 23.0), (14.0, 10.0)), "memory"))

    def test_the_charge_run_wants_conduit_02_at_w1(self):
        why = drill.resting_out_of_the_way(self.world((14.0, 30.0), (14.0, 10.0)), "charge")
        self.assertIn("CONDUIT-02", why)
        self.assertIsNone(drill.resting_out_of_the_way(self.world((14.0, 30.0), (3.0, 20.0)), "charge"))

    def test_the_other_runs_place_no_resting_robot(self):
        for run in ("e", "door"):
            self.assertIsNone(drill.resting_out_of_the_way(self.world((14.0, 30.0), (14.0, 10.0)), run))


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
        self.assertEqual((after.paused, after.first_task, after.routed), (set(), {}, {}))
        w.stream = self.Frames([self.frame(1_200, True, TASK, [])])
        w.pump()
        self.assertEqual(after.paused, {"CONDUIT-01"})
        self.assertEqual(after.first_task, {"CONDUIT-01": TASK})
        self.assertFalse(after.held_route("CONDUIT-01", TASK))

    def test_every_frame_of_one_read_is_watched(self):
        new_run = [self.frame(1_200, True, TASK, []), self.frame(1_300, False, TASK, ["A", "W"])]
        killed_run = [self.frame(900, True, "other", ["N1", "W1"])]
        for frames in (new_run, killed_run + new_run):
            w, after = self.watched()
            w.stream = self.Frames(frames)
            w.pump()
            self.assertEqual(after.paused, {"CONDUIT-01"})
            self.assertEqual(after.first_task, {"CONDUIT-01": TASK})

    def test_a_route_taken_up_after_the_first_frame_is_held(self):
        # The new run's first frames come before it takes the world in.
        w, after = self.watched()
        w.stream = self.Frames([self.frame(1_200, False, TASK, [])])
        w.pump()
        w.stream = self.Frames([self.frame(1_600, False, TASK, ["N1", "W2"])])
        w.pump()
        self.assertTrue(after.held_route("CONDUIT-01", TASK))

    def test_the_robots_traffic_held_it_for_are_read_from_its_stall_alarm(self):
        w, after = self.watched()
        stalled = self.frame(1_200, False, TASK, ["W1", "N3"])
        stalled["alarms"] = [
            {"source": C1_ID, "code": "robot_drive_stalled", "grade": "Warning",
             "params": {"holders": "CONDUIT-02, CONDUIT-03", "variant": "traffic", "zones": "z1"}},
            {"source": C1_ID, "code": "robot_drive_stalled", "grade": "Warning",
             "params": {"variant": "stuck"}},
        ]
        killed_run = self.frame(900, False, TASK, ["W1", "N3"])
        killed_run["alarms"] = [{"source": C1_ID, "code": "robot_drive_stalled",
                                 "params": {"holders": "CONDUIT-04", "variant": "traffic"}}]
        w.stream = self.Frames([killed_run, stalled])
        w.pump()
        self.assertEqual(after.held_by, {"CONDUIT-01": {"CONDUIT-02", "CONDUIT-03"}})

    def test_the_new_runs_alarms_are_kept_with_their_first_parameters(self):
        w, after = self.watched()
        frames = []
        for wall_ms, charger in ((900, "pl-6"), (1_200, "pl-7"), (1_400, "pl-6")):
            frame = self.frame(wall_ms, False, None, [])
            frame["alarms"] = [{"source": C1_ID, "code": "robot_charge_stopped",
                                "params": {"charger": charger, "wait_s": "300"}}]
            frames.append(frame)
        w.stream = self.Frames(frames)
        w.pump()
        self.assertEqual(after.alarms_seen[("CONDUIT-01", "robot_charge_stopped")]["charger"], "pl-7")
        self.assertEqual(w.alarm_params[(C1_ID, "robot_charge_stopped")]["charger"], "pl-6",
                         "the world keeps the newest frame's")

    def test_a_route_seen_only_on_a_later_task_is_not_held_for_the_first(self):
        w, after = self.watched()
        w.stream = self.Frames([self.frame(1_200, False, TASK, []),
                                self.frame(1_600, False, None, []),
                                self.frame(2_000, False, "next", ["N1", "W2"])])
        w.pump()
        self.assertEqual(after.first_task, {"CONDUIT-01": TASK})
        self.assertFalse(after.held_route("CONDUIT-01", TASK))
        self.assertTrue(after.held_route("CONDUIT-01", "next"))


if __name__ == "__main__":
    unittest.main()
