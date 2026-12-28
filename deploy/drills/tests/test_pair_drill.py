"""Checks the pair drill's verdicts and what it may remove, offline.

    python deploy/drills/tests/test_pair_drill.py

Nothing is started: whatever would reach Docker, a process or a database is
stood in for. Both fleets driving fails a scene, and moments nobody could read
are no proof that they did not. A refusal passes only with its code and values.
An order counts only by the answer it got and the ledger it is in. What a step
rests on and was not seen makes it NOT REACHED, not passed and not failed.
Only what bears the drill's name and its label is removed.
"""

import contextlib
import io
import json
import pathlib
import socket
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import pair_drill as drill  # noqa: E402

FOREIGN = ("probe-postgres", "probe-timescale", "probe-redis", "probe-pairdrill-", "probe-pairdrill",
           "my-probe-pairdrill-db-a", "probe-pairdrill-db-a;rm", "probe-pairdrill-db a", "", "*",
           "probe-execution-tier_target", drill.BUILD_TARGET, "PROBE-PAIRDRILL-db-a",
           "probe-pairdrill-db-a\n")
FOREIGN_DB = ("probe_solution", "probe_fleet", "postgres", "probe_pairdrill_", "probe_pairdrill",
              "x_probe_pairdrill_solution", 'probe_pairdrill_a"; DROP DATABASE probe_solution; --')


def samples(*rows, every=0.2):
    """Samples of `(A, B)` stands, with the process counts that go with them."""
    count = {"absent": 0, "unread": None}
    return [drill.Sample(i * every, {"A": a, "B": b}, {"A": count.get(a, 1), "B": count.get(b, 1)})
            for i, (a, b) in enumerate(rows)]


class Removal(unittest.TestCase):
    def test_the_names_the_drill_gives_are_its_own(self):
        for name in [*drill.HOST.values(), *drill.NODE.values(), *drill.SHARED.values(), drill.SITE, drill.LINK, drill.BUILDER]:
            self.assertEqual(drill.owned(name), name)
        self.assertEqual(drill.owned_db(drill.SOLUTION_DB), drill.SOLUTION_DB)

    def test_no_other_name_is_touched(self):
        for name in FOREIGN:
            with self.subTest(name), self.assertRaises(ValueError):
                drill.owned(name)
        for name in FOREIGN_DB:
            with self.subTest(name), self.assertRaises(ValueError):
                drill.owned_db(name)

    def test_the_drills_name_without_its_label_is_not_removed(self):
        self.assertEqual(drill.removable(drill.HOST["A"], "1"), drill.HOST["A"])
        for label in ("", None, "0", "<no value>"):
            with self.subTest(label), self.assertRaises(ValueError):
                drill.removable(drill.HOST["A"], label)
        with self.assertRaises(ValueError):
            drill.removable("probe-postgres", "1")

    def test_a_refused_name_reaches_neither_docker_nor_the_database(self):
        with mock.patch.object(drill, "docker") as docker, mock.patch.object(drill, "admin_sql") as sql:
            for kind in drill.KINDS:
                for name in FOREIGN:
                    with self.assertRaises(ValueError):
                        drill.remove(kind, name)
            for name in FOREIGN_DB:
                with self.assertRaises(ValueError):
                    drill.remove("database", name)
            docker.assert_not_called()
            sql.assert_not_called()

    def test_only_folders_of_the_drill_within_a_run_are_its_own(self):
        with tempfile.TemporaryDirectory() as top:
            root = pathlib.Path(top) / "pair"
            work = root / "20260101-000000" / f"{drill.PREFIX}work"
            work.mkdir(parents=True)
            self.assertEqual(drill.owned_dir(work, root), work.resolve())
            for path in (root, work.parent, root / "bin", pathlib.Path(top), drill.REPO,
                         work / "..", work / ".." / ".." / "..", root / f"{drill.PREFIX}work",
                         work / f"{drill.PREFIX}deeper"):
                with self.subTest(str(path)), self.assertRaises(ValueError):
                    drill.owned_dir(path, root)

    def clean(self, labels):
        """Cleans a made-up host: what failed, and the commands that would have removed something."""
        listed = {"ps": [drill.HOST["A"], "probe-postgres"], "volume": [drill.HOST["A"], drill.BUILD_TARGET],
                  "network": [drill.SITE, "probe-data-tier_default"]}
        removed = []

        def docker(*args, **_):
            if "inspect" in args:
                return labels.get(args[-1], "")
            if "rm" in args:
                removed.append(args)
                return ""
            return "\n".join(listed[args[0]])

        def sql(query):
            if query.startswith("SELECT"):
                return "postgres\nprobe_solution\nprobe_pairdrill_solution"
            removed.append(query)
            return ""
        with mock.patch.object(drill, "docker", docker), mock.patch.object(drill, "admin_sql", sql), \
                contextlib.redirect_stdout(io.StringIO()):
            return drill.clean(), removed

    def test_cleaning_takes_the_drills_own_and_leaves_the_rest(self):
        failed, removed = self.clean({drill.HOST["A"]: "1", drill.SITE: "1"})
        self.assertEqual(failed, [])
        self.assertEqual(removed, [("rm", "-f", "-v", drill.HOST["A"]), ("volume", "rm", "-f", drill.HOST["A"]),
                                   ("network", "rm", drill.SITE),
                                   'DROP DATABASE IF EXISTS "probe_pairdrill_solution" WITH (FORCE)'])

    def test_cleaning_says_what_it_would_not_remove_and_goes_on(self):
        failed, removed = self.clean({drill.SITE: "1"})
        self.assertEqual(len(failed), 2)
        self.assertEqual(removed[0], ("network", "rm", drill.SITE))

    def test_the_guard_cleans_up_only_after_a_drill_that_did_not(self):
        for orders, had_to, ended in ((["solution 7\n", "done\n"], False, []), (["solution 7\n"], True, [7]),
                                      ([], True, []), (["solution x\n"], True, [])):
            pids, swept = [], []
            self.assertIs(drill.guard(orders, pids.append, lambda swept=swept: swept.append(1) or []), had_to)
            self.assertEqual((pids, bool(swept)), (ended, had_to))


class Watching(unittest.TestCase):
    def test_how_a_fleet_stands(self):
        for phase, procs, powered, want in (
                ("serving", 1, True, "active"), ("awaiting_handover", 1, True, "active"),
                ("standby", 1, True, "standby"), ("standby_manual", 1, True, "standby"),
                ("stopping", 1, True, "stopping"), (None, 0, True, "absent"), (None, 1, True, "unread"),
                (None, None, True, "unread"), (None, None, False, "absent")):
            with self.subTest(phase=phase, procs=procs, powered=powered):
                self.assertEqual(drill.stands(phase, procs, powered), want)

    def judged(self, *rows):
        return drill.judge_tally(drill.tally(samples(*rows)))[0]

    def test_one_moment_with_both_driving_fails(self):
        self.assertEqual(self.judged(*[("active", "standby")] * 50), drill.PASS)
        self.assertEqual(self.judged(*[("active", "standby")] * 50, ("active", "active")), drill.FAIL)
        self.assertEqual(self.judged(*[("unread", "unread")] * 50, ("active", "active")), drill.FAIL)

    def test_what_was_not_read_is_no_proof(self):
        self.assertEqual(self.judged(), drill.UNREACHED)
        self.assertEqual(self.judged(*[("active", "unread")] * 6, *[("active", "standby")] * 4), drill.UNREACHED)
        self.assertEqual(self.judged(*[("active", "unread")] * 4, *[("active", "standby")] * 6), drill.PASS)
        self.assertEqual(self.judged(*[("unread", "absent")] * 9), drill.PASS, "one is known not to drive")

    def test_the_longest_unread_stretch_is_told(self):
        rows = [("active", "unread")] * 3 + [("active", "absent")] + [("unread", "unread")] * 6
        counted = drill.tally(samples(*rows))
        self.assertEqual((counted["unread"], counted["proven"], counted["longest_unread_s"]), (9, 1, 1.0))
        self.assertEqual(drill.tally(samples(("stopping", "active")))["leaving"], 1)

    def test_a_fleet_that_ran_once_ran(self):
        def judged(*rows):
            return drill.judge_never_ran(samples(*rows), "B")[0]
        self.assertEqual(judged(*[("active", "absent")] * 9), drill.PASS)
        self.assertEqual(judged(*[("active", "absent")] * 9, ("active", "standby")), drill.FAIL)
        self.assertEqual(judged(), drill.UNREACHED)
        self.assertEqual(judged(*[("active", "unread")] * 9, ("active", "absent")), drill.UNREACHED)
        # A process that does not answer yet is there all the same.
        there = drill.Sample(0, {"A": "active", "B": "unread"}, {"A": 1, "B": 1})
        self.assertEqual(drill.judge_never_ran([*samples(("active", "absent")), there], "B")[0], drill.FAIL)

    def test_the_one_that_ran_last_starts_first(self):
        right = samples(("absent", "absent"), ("active", "absent"), ("active", "standby"))
        self.assertEqual(drill.judge_start_order(right, "A", "B")[0], drill.PASS)
        self.assertEqual(drill.judge_start_order(right, "B", "A")[0], drill.FAIL)
        together = samples(("absent", "absent"), ("active", "standby"))
        self.assertEqual(drill.judge_start_order(together, "A", "B")[0], drill.FAIL)
        self.assertEqual(drill.judge_start_order(right[:2], "A", "B")[0], drill.FAIL)


def pair(settings, main=False, backup=False):
    return {"settings": settings, "main_awaits_install": main, "backup_awaits_install": backup}


class Verdicts(unittest.TestCase):
    def test_a_refusal_passes_only_with_its_code_and_values(self):
        body = {"reason_code": drill.RUNNING, "reason_params": {"by_report": "true", "confirmable": "false"}}

        def judged(status=409, code=drill.RUNNING, said=body, **params):
            return drill.judge_refusal(status, said, code, **params)[0]
        self.assertEqual(judged(by_report="true"), drill.PASS)
        self.assertEqual(judged(status=200), drill.FAIL)
        self.assertEqual(judged(code=drill.UNKNOWN), drill.FAIL)
        self.assertEqual(judged(confirmable="true"), drill.FAIL)
        self.assertEqual(judged(said={"reason_code": drill.RUNNING}, by_report="true"), drill.FAIL)
        self.assertEqual(judged(said={}), drill.FAIL)

    def test_settings_apply_only_where_both_run_on_them(self):
        up, both = {"A": "active", "B": "standby"}, {"A": drill.ON, "B": drill.ON}
        self.assertEqual(drill.judge_applied(pair(drill.ON), up, both)[0], drill.PASS)
        other = drill.ON | {"lease_ttl_secs": 20}
        for row, stand, running in ((pair(None), up, both), (pair(drill.ON, backup=True), up, both),
                                    (pair(drill.ON), up, both | {"B": other}), (pair(drill.ON), up, both | {"B": None}),
                                    (pair(drill.ON), up | {"B": "absent"}, both),
                                    (pair(drill.ON), up | {"B": "active"}, both)):
            self.assertEqual(drill.judge_applied(row, stand, running)[0], drill.FAIL, (row, stand, running))

    def test_turned_off_one_runs_and_the_other_may_wait_for_its_install(self):
        alone, off = {"A": "active", "B": "absent"}, {"ha": "off", "ha_db": None, "lease_ttl_secs": None}
        running = {"A": off, "B": None}
        self.assertEqual(drill.judge_applied(pair(drill.OFF, backup=True), alone, running)[0], drill.PASS)
        for row, stand, runs in ((pair(drill.OFF, main=True), alone, running),
                                 (pair(drill.OFF), alone | {"B": "standby"}, running),
                                 (pair(drill.OFF), alone, running | {"A": drill.ON})):
            self.assertEqual(drill.judge_applied(row, stand, runs)[0], drill.FAIL)

    def test_a_persons_word_is_on_record_once_with_their_name(self):
        row = {"user_id": "u", "detail": {"action": "start", "other_install": "a"}}
        self.assertEqual(drill.judge_word([row], "a")[0], drill.PASS)
        for rows in ([], [row, row], [row | {"user_id": None}],
                     [row | {"detail": {"action": "start", "other_install": "b"}}],
                     [row | {"detail": {"action": "install", "other_install": "a"}}]):
            self.assertEqual(drill.judge_word(rows, "a")[0], drill.FAIL, rows)

    def test_a_pair_made_again_keeps_its_id_and_its_lease(self):
        before = {"id": 1, "generation": 3, "settings": drill.ON, "holder_host": "a", "standby_db": "behind",
                  "main_host": "a"}
        after = before | {"main_host": "b"}
        self.assertEqual(drill.judge_made_again(before, after, "b")[0], drill.PASS)
        self.assertEqual(drill.judge_made_again(before, before, "b")[0], drill.FAIL)
        for change in ({"id": 2}, {"generation": 0}, {"settings": None}, {"holder_host": None},
                       {"standby_db": "unknown"}):
            self.assertEqual(drill.judge_made_again(before, after | change, "b")[0], drill.FAIL, change)

    def test_a_scene_passes_only_with_every_step(self):
        for said, want in (([], drill.UNREACHED), ([drill.PASS], drill.PASS),
                           ([drill.PASS, drill.UNREACHED], drill.UNREACHED),
                           ([drill.UNREACHED, drill.FAIL], drill.FAIL)):
            self.assertEqual(drill.verdict_of([("step", verdict, "") for verdict in said]), want)
        self.assertEqual(drill.exit_code({"1": drill.PASS, "2": drill.PASS}), 0)
        for verdicts in ({}, {"1": drill.PASS, "2": drill.UNREACHED}, {"1": drill.FAIL}):
            self.assertEqual(drill.exit_code(verdicts), 1)


class Orders(unittest.TestCase):
    def test_every_order_answered_is_on_the_backup(self):
        def judged(answered, held, unanswered=0, last=0.5):
            return drill.judge_on_backup(answered, unanswered, held, last)[0]
        self.assertEqual(judged({"a", "b"}, {"a", "b", "c"}, unanswered=1), drill.PASS)
        self.assertEqual(judged({"a", "b"}, {"a"}), drill.FAIL)
        self.assertEqual(judged({"a", "b"}, {"a"}, last=9), drill.FAIL, "lost all the same")
        self.assertEqual(judged({"a"}, set()), drill.FAIL)
        self.assertEqual(judged(set(), {"a"}, unanswered=5, last=None), drill.UNREACHED)
        self.assertEqual(judged({"a"}, None), drill.UNREACHED, "a ledger not read is no loss")
        self.assertEqual(judged({"a"}, {"a"}, last=9), drill.UNREACHED, "not right before the cut")

    def test_the_longest_commit_counts_the_one_that_hangs(self):
        ended = [(0, 9), (10, 10.1), (10.2, 16.4), (16.5, 16.6)]
        self.assertAlmostEqual(drill.longest_commit(ended, None, 10, 20), 6.2)
        self.assertEqual(drill.longest_commit(ended, 17, 10, 77), 60)
        self.assertEqual(drill.longest_commit([(0, 9)], 9.5, 10, 70), 60.5, "begun just before")
        self.assertIsNone(drill.longest_commit([(0, 9)], None, 10, 20), "none since")

    def test_commits_may_stand_as_long_as_the_database_misses_its_standby(self):
        self.assertEqual(drill.allowed_stall(5000), 8)
        self.assertEqual(drill.allowed_stall(60000), 63)
        for unknown in (0, None):
            self.assertIsNone(drill.allowed_stall(unknown))
        self.assertEqual(drill.judge_stall(7.9, 8)[0], drill.PASS)
        self.assertEqual(drill.judge_stall(8.1, 8)[0], drill.FAIL)
        self.assertEqual(drill.judge_stall(8.1, 63)[0], drill.PASS)
        self.assertEqual(drill.judge_stall(None, 8)[0], drill.UNREACHED)
        self.assertEqual(drill.judge_stall(1, None)[0], drill.UNREACHED)
        said = drill.judge_stall(7.9, 8)[1]
        self.assertIn("7.9 s", said)
        self.assertIn("wal_sender_timeout 5 s", said)

    def test_new_orders_have_to_complete(self):
        self.assertEqual(drill.judge_ended({"a": "ORDER_COMPLETED", "b": "ORDER_COMPLETED"})[0], drill.PASS)
        for state in ("ORDER_IN_PROGRESS", "ORDER_FAILED", "unknown", None):
            self.assertEqual(drill.judge_ended({"a": "ORDER_COMPLETED", "b": state})[0], drill.FAIL, state)
        self.assertEqual(drill.judge_ended({})[0], drill.UNREACHED)

    def test_the_backup_caught_up_only_with_what_was_written_meanwhile(self):
        def judged(written, held, streams=True):
            return drill.judge_caught_up(written, held, streams)[0]
        self.assertEqual(judged({"a", "b"}, {"a", "b", "c"}), drill.PASS)
        self.assertEqual(judged({"a", "b"}, {"a"}), drill.FAIL, "connected, and behind")
        self.assertEqual(judged({"a"}, {"a"}, streams=False), drill.FAIL)
        self.assertEqual(judged({"a"}, None), drill.FAIL)
        self.assertEqual(judged(set(), {"a"}), drill.UNREACHED)

    def test_an_alarm_stands_by_its_own_code(self):
        self.assertEqual(drill.judge_says("code", None)[0], drill.UNREACHED)
        self.assertEqual(drill.judge_says("code", {"code", "other"})[0], drill.PASS)
        self.assertEqual(drill.judge_says("code", {"other"})[0], drill.FAIL)
        self.assertEqual(drill.judge_says("code", set())[0], drill.FAIL)

    def test_the_console_sockets_first_message_is_put_together(self):
        def text(raw):
            return drill.ws_text(io.BytesIO(raw).read)
        self.assertEqual(text(b"\x81\x02{}"), "{}")
        long = b"x" * 300
        self.assertEqual(text(b"\x89\x01p" + b"\x81\x7e\x01\x2c" + long), long.decode(), "after a ping")
        self.assertEqual(text(b"\x81\x7f" + (300).to_bytes(8, "big") + long), long.decode())
        self.assertEqual(text(b"\x01\x01a\x89\x00\x80\x01b"), "ab", "in two frames")
        with self.assertRaises(OSError):
            text(b"\x88\x00")

    def made(self, answers):
        made = drill.Drill(True, "127.0.0.1")
        made.h = mock.Mock()
        made.order_service = mock.Mock(side_effect=answers)
        return made

    def test_an_order_is_sent_again_under_its_own_name_until_it_is_taken(self):
        made = self.made([None, {"success": False}, {"success": True}])
        with mock.patch.object(drill.time, "sleep"):
            name = made.place("A", "N", 5)
        sent = [call.args[2]["envelope"]["correlation_id"] for call in made.order_service.call_args_list]
        self.assertEqual(sent, [name] * 3)

    def test_an_order_never_taken_ends_the_wait(self):
        clock = iter(range(1000))
        made = self.made(lambda *_: None)
        with mock.patch.object(drill.time, "sleep"), \
                mock.patch.object(drill.time, "monotonic", lambda: next(clock)):
            self.assertIsNone(made.place("A", "N", 20))
        self.assertLess(made.order_service.call_count, 20)

    def test_a_commit_that_hangs_is_counted_without_being_waited_for(self):
        released = threading.Event()
        session = mock.Mock()
        lines = iter(["done\n", "done\n"])

        def readline():
            line = next(lines, None)
            if line is None:
                released.wait(5)
            return line or ""
        session.stdout.readline = readline
        with mock.patch.object(drill.subprocess, "Popen", return_value=session):
            commits = drill.Commits("node")
            began = time.monotonic()
            while len(commits.ended) < 2 or commits.under_way is None:
                self.assertLess(time.monotonic() - began, 3)
                time.sleep(0.01)
            time.sleep(0.2)
            self.assertGreaterEqual(commits.longest(began), 0.19)
            commits.stop()
        released.set()
        session.kill.assert_called_once()

    def test_the_places_orders_go_to_are_neighbours_in_the_world(self):
        world = json.loads(drill.WORLD.read_text(encoding="utf-8"))["navigation"]
        self.assertEqual(world["route_nodes"][0]["id"], drill.PLACES[1], "where the stand-in starts")
        links = {frozenset((link["from"], link["to"])) for link in world["route_links"]}
        self.assertIn(frozenset(drill.PLACES), links)


class TakenOver(unittest.TestCase):
    def test_the_database_is_promoted_before_the_fleet_drives(self):
        promoted, active = f"fleet: {drill.PRINTS_PROMOTED}\n", f"{drill.PRINTS_ACTIVE} - holds\n"
        self.assertEqual(drill.judge_promoted("boot\n" + promoted + active)[0], drill.PASS)
        for printed in ("", promoted, active, active + promoted):
            self.assertEqual(drill.judge_promoted(printed)[0], drill.FAIL, printed)

    def test_the_fleet_tells_of_this_move_and_no_other(self):
        def row(code=drill.SAYS_PROMOTED, at=100, there="a", here="b"):
            return {"code": code, "wall_ms": at, "params": {"from": there, "to": here}}

        def judged(*rows):
            return drill.judge_moved(list(rows), 100, "b", "a")[0]
        self.assertEqual(judged(row(code="other"), row()), drill.PASS)
        for rows in ((), (row(at=99),), (row(code="other"),), (row(there="b", here="a"),),
                     ({"code": drill.SAYS_PROMOTED, "wall_ms": 100},)):
            self.assertEqual(judged(*rows), drill.FAIL, rows)
        self.assertEqual(drill.judge_moved(None, 100, "b", "a")[0], drill.UNREACHED)

    def test_a_killed_fleet_drives_again_only_as_another_run(self):
        self.assertEqual(drill.judge_again("1", "2", "active")[0], drill.PASS)
        self.assertEqual(drill.judge_again("1", "2", "standby")[0], drill.FAIL)
        self.assertEqual(drill.judge_again("1", None, "absent")[0], drill.FAIL)
        self.assertEqual(drill.judge_again("1", "1", "active")[0], drill.UNREACHED)
        self.assertEqual(drill.judge_again(None, "2", "active")[0], drill.UNREACHED)

    def test_a_start_that_found_no_wait_to_end_shows_nothing(self):
        up, down = (drill.PASS, ""), (drill.FAIL, "")
        self.assertEqual(drill.judge_boot_past_list(up, True)[0], drill.PASS)
        self.assertEqual(drill.judge_boot_past_list(up, False)[0], drill.UNREACHED)
        for released in (True, False):
            self.assertEqual(drill.judge_boot_past_list(down, released)[0], drill.FAIL)

    def test_the_backup_drives_all_along_as_one_run(self):
        def judged(*rows, after="1", before="1"):
            return drill.judge_kept_driving(samples(*rows), "B", before, after)[0]
        steady = [("standby", "active")] * 9
        self.assertEqual(judged(*steady, ("standby", "unread")), drill.PASS)
        for stand in ("absent", "standby", "stopping"):
            self.assertEqual(judged(*steady, ("standby", stand)), drill.FAIL, stand)
        self.assertEqual(judged(*steady, after="2"), drill.FAIL)
        self.assertEqual(judged(*steady, after=None), drill.UNREACHED)
        self.assertEqual(judged(), drill.UNREACHED)
        self.assertEqual(judged(*steady, *[("standby", "unread")] * 10), drill.UNREACHED)

    def test_an_order_answered_is_in_both_ledgers(self):
        def judged(answered, b, a):
            return drill.judge_nothing_lost(answered, {"B": b, "A": a})[0]
        self.assertEqual(judged({"x", "y"}, {"x", "y"}, {"x", "y", "z"}), drill.PASS)
        for b, a in (({"x"}, {"x", "y"}), ({"x", "y"}, {"x"}), ({"x", "y"}, None)):
            self.assertEqual(judged({"x", "y"}, b, a), drill.FAIL, (b, a))
        self.assertEqual(judged(set(), {"x"}, {"x"}), drill.UNREACHED)

    def test_commits_wait_again_for_the_standby_they_waited_for(self):
        self.assertEqual(drill.judge_waits_again("*", "*")[0], drill.PASS)
        for now in ("", None, "other"):
            self.assertEqual(drill.judge_waits_again("*", now)[0], drill.FAIL, now)
        for before in ("", None):
            self.assertEqual(drill.judge_waits_again(before, "")[0], drill.UNREACHED)

    def test_an_alarm_is_lowered_only_when_it_was_up(self):
        self.assertEqual(drill.judge_lowered("c", True, set())[0], drill.PASS)
        self.assertEqual(drill.judge_lowered("c", True, {"c"})[0], drill.FAIL)
        self.assertEqual(drill.judge_lowered("c", False, set())[0], drill.UNREACHED)
        self.assertEqual(drill.judge_lowered("c", True, None)[0], drill.UNREACHED)

    def test_an_alarm_that_was_up_once_was_said(self):
        def judged(*reads):
            return drill.judge_never_said("c", list(reads))[0]
        self.assertEqual(judged(set(), {"d"}, None), drill.PASS)
        self.assertEqual(judged(set(), {"c"}, set(), set()), drill.FAIL)
        self.assertEqual(judged(None, None, {"c"}), drill.FAIL)
        self.assertEqual(judged(), drill.UNREACHED)
        self.assertEqual(judged(None, None, set()), drill.UNREACHED)

    def test_what_hangs_on_a_failed_step_is_not_reached(self):
        s = drill.Scene("x", lambda _: None)
        s.expect("one", False, "")
        s.skip("why", "two", "three")
        self.assertEqual([(step, verdict) for step, verdict, _ in s.steps],
                         [("one", drill.FAIL), ("two", drill.UNREACHED), ("three", drill.UNREACHED)])
        self.assertEqual(drill.verdict_of(s.steps), drill.FAIL)

    def test_the_relay_takes_a_connection_only_while_the_fleet_drives(self):
        with socket.create_server(("127.0.0.1", 0)) as fleet, socket.create_server(("127.0.0.1", 0)) as spare:
            to, at = fleet.getsockname()[1], spare.getsockname()[1]
            spare.close()
            up = threading.Event()
            relay = drill.Relay(at, to, up.is_set)
            relay.start()
            try:
                with self.assertRaises(OSError):
                    socket.create_connection(("127.0.0.1", at), 0.5).close()
                up.set()
                time.sleep(0.4)
                with socket.create_connection(("127.0.0.1", at), 2) as near:
                    far, _ = fleet.accept()
                    with far:
                        near.sendall(b"asked")
                        self.assertEqual(far.recv(16), b"asked")
                        far.sendall(b"said")
                        self.assertEqual(near.recv(16), b"said")
                up.clear()
                time.sleep(0.4)
                with self.assertRaises(OSError):
                    socket.create_connection(("127.0.0.1", at), 0.5).close()
            finally:
                relay.ended.set()


OFF_NOW = {"ha": "off", "ha_db": None, "lease_ttl_secs": None}
# What is seen as a person follows the screen: the pair, A, B, and what each says it runs on.
BY_THE_SCREEN = [
    (pair(None), "active", "absent", OFF_NOW, None),
    (pair(drill.ON, True, True), "active", "absent", OFF_NOW, None),
    (pair(drill.ON, True, True), "absent", "absent", None, None),
    (pair(drill.ON, False, True), "standby", "absent", drill.ON, None),
    (pair(drill.ON), "active", "standby", drill.ON, drill.ON),
    (pair(drill.OFF, True, True), "active", "standby", drill.ON, drill.ON),
    (pair(drill.OFF, True, True), "active", "absent", drill.ON, None),
    (pair(drill.OFF, False, True), "active", "absent", OFF_NOW, None),
]


class ByHand(unittest.TestCase):
    def watched(self, steps):
        seen = {}
        for at, (row, a, b, on_a, on_b) in enumerate(steps):
            for name in drill.milestones(row, {"A": a, "B": b}, {"A": on_a, "B": on_b}, seen):
                seen.setdefault(name, at)
        return drill.judge_order(seen)[0]

    def test_the_order_of_the_screen_passes(self):
        self.assertEqual(self.watched(BY_THE_SCREEN), drill.PASS)

    def test_an_order_not_seen_through_is_not_reached(self):
        for end in range(len(BY_THE_SCREEN)):
            self.assertEqual(self.watched(BY_THE_SCREEN[:end]), drill.UNREACHED, end)
        self.assertEqual(self.watched(BY_THE_SCREEN[5:]), drill.UNREACHED, "off without having been on")

    def test_the_backup_installed_before_the_main_is_another_order(self):
        steps = list(BY_THE_SCREEN)
        steps[3] = (pair(drill.ON, True, False), "absent", "standby", None, drill.ON)
        self.assertEqual(self.watched(steps), drill.FAIL)


class Tool(unittest.TestCase):
    def test_a_plan_touches_nothing(self):
        def refuse(*_, **__):
            raise AssertionError("a plan reached for something")
        out = io.TextIOWrapper(io.BytesIO(), encoding="utf-8")
        with mock.patch.object(drill.subprocess, "run", refuse), mock.patch.object(drill.subprocess, "Popen", refuse), \
                mock.patch.object(drill.Path, "mkdir", refuse), mock.patch.object(drill.socket, "socket", refuse), \
                mock.patch.object(sys, "argv", ["pair_drill.py", "--plan"]), contextlib.redirect_stdout(out):
            self.assertEqual(drill.main(), 0)
        out.seek(0)
        said = out.read()
        for name in (*drill.SCENES, *drill.HOST.values(), drill.SOLUTION_DB):
            self.assertIn(name, said)

    def test_scenes_are_chosen_by_name_once(self):
        self.assertEqual(drill.chosen(None, False), list(drill.SCENES))
        self.assertEqual(drill.chosen("3a,1", True), ["3a", "1"])
        for text in ("9", "1,1", "1, 2", "2b"):
            with self.assertRaises(SystemExit):
                drill.chosen(text, False)
        for names in (drill.REHEARSED, *([n] for n in drill.SCENES)):
            minutes = drill.SETUP_MINUTES + sum(drill.SCENES[n].minutes for n in names)
            self.assertLessEqual(minutes * 60, drill.REHEARSAL_SECS, names)

    def drill(self):
        made = drill.Drill(True, "127.0.0.1")
        made.h = mock.Mock()
        return made

    def test_a_scene_that_breaks_off_is_no_pass(self):
        for raised in (None, drill.NotReached("x"), RuntimeError("x")):
            made = self.drill()
            made.watch.since = lambda _: samples(*[("active", "standby")] * 5)

            def play(_, s, raised=raised):
                s.expect("one thing", True, "")
                if raised:
                    raise raised
            with mock.patch.dict(drill.SCENES, {"x": drill.Play("x", play, 1)}):
                self.assertEqual(made.scene("x"), drill.UNREACHED if raised else drill.PASS)

    def test_a_fleet_is_left_to_solution_before_its_agent_prints_it(self):
        for waits, printed, left in ((True, "", True), (False, "agent: left to Solution to start", True),
                                     (False, "agent: starting programs on its own", False)):
            made = self.drill()
            made.awaits, made.host_log = lambda _, w=waits: w, lambda _, p=printed: "before" + p
            made.wait = lambda cond, *_: cond()
            with self.subTest(waits=waits, printed=printed):
                if left:
                    made.left_to_solution("B", len("before"))
                else:
                    with self.assertRaises(drill.NotReached):
                        made.left_to_solution("B", len("before"))

    def test_both_may_drive_only_while_the_scene_has_them(self):
        rows = [("active", "absent")] * 5 + [("active", "active")] * 3 + [("absent", "active")] * 5
        got = samples(*rows)
        for first, last, want in ((5, 7, drill.PASS), (6, 7, drill.FAIL), (5, 6, drill.FAIL), (None, None, drill.FAIL)):
            made = self.drill()
            made.watch.since = lambda _: got

            def play(_, s, first=first, last=last):
                s.expect("one thing", True, "")
                if first is not None:
                    s.both_from, s.both_to = got[first].at, got[last].at
            with self.subTest(first=first, last=last), \
                    mock.patch.dict(drill.SCENES, {"x": drill.Play("x", play, 1)}):
                self.assertEqual(made.scene("x"), want)
                self.assertEqual(made.scenes[-1].ends_the_run(), [drill.APART] if want == drill.FAIL else [])

    def test_both_may_drive_no_longer_than_the_scene_however_it_ends(self):
        for broken, stops in ((False, True), (True, True), (True, False)):
            made = self.drill()
            made.ready = made.answers = lambda *_: None
            made.watch = mock.Mock()
            made.watch.now.return_value = {"A": "active", "B": "standby"}
            made.watch.since = lambda _: samples(*[("active", "standby")] * 5)
            made.control = lambda *_: (409, {})
            made.wait = lambda *_: True
            made.alarms = lambda _: {}
            made.both_drive = mock.Mock(side_effect=RuntimeError("x") if broken else None, return_value=None)
            made.stop_fleet = mock.Mock(side_effect=None if stops else RuntimeError("it runs"))
            with self.subTest(broken=broken, stops=stops), mock.patch.object(drill.time, "sleep"), \
                    mock.patch.dict(drill.SCENES, {"x": drill.Play("x", drill.Drill.driven_by_both, 1)}):
                made.scene("x")
                made.stop_fleet.assert_called_once_with("A")
                self.assertLess(made.scenes[-1].both_to, float("inf"))
                self.assertEqual(made.scenes[-1].ends_the_run(), [] if stops else [drill.APART])

    def test_only_two_that_drive_or_a_lost_order_end_the_run(self):
        for step, verdict, ends in ((drill.KEPT, drill.FAIL, True), (drill.NONE_LOST, drill.FAIL, True),
                                    (drill.KEPT, drill.UNREACHED, False), ("another", drill.FAIL, False)):
            s = drill.Scene("x", lambda _: None)
            s.judge(step, (verdict, ""))
            self.assertEqual(bool(s.ends_the_run()), ends, (step, verdict))

    def test_no_secret_is_noted_or_passed_on_a_command_line(self):
        made = self.drill()
        made.owner["A"] = "held-by-a"
        made.hidden.append("held-by-a")
        made.note(f"{made.key} and held-by-a")
        self.assertEqual(made.h.note.call_args.args[0], "[redacted] and [redacted]")
        answer = mock.Mock(returncode=0, stdout='{"a": 1}\n{"b": {"c": 2}}\n')
        with mock.patch.object(drill.subprocess, "run", return_value=answer) as run:
            frames = made.agent("A", "Install", {"instance_config": made.fleet_values("A")})
        self.assertEqual(frames, [{"a": 1}, {"b": {"c": 2}}])
        self.assertNotIn(made.key, json.dumps(run.call_args.args))
        self.assertNotIn("held-by-a", json.dumps(run.call_args.args))
        self.assertIn(made.key, run.call_args.kwargs["input"])

    def test_the_drill_shares_no_port_or_database_with_the_development_stack(self):
        ports = [drill.SOLUTION_HTTP, drill.SOLUTION_AGENTS, drill.SOLUTION_FLEETS, *drill.RELAYED.values(),
                 *(p for side in drill.PORTS.values() for p in side.values())]
        self.assertEqual(len(set(ports)), len(ports))
        self.assertFalse(set(ports) & {5432, 5433, 6379, 1883, 8080, 8081, 21061, 27411, 27412, 27420, 27421})
        self.assertNotIn(drill.SOLUTION_DB, ("probe_solution", "probe_fleet"))


if __name__ == "__main__":
    unittest.main()
