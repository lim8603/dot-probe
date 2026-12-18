"""Checks the lifetime counters drill's verdicts and its store checker, offline.

    python deploy/drills/tests/test_counters_drill.py

The store checker passes a chain only when every row's body hashes to its hash,
reads, names its own row and robot, and names the row before it, the first one
naming none unless it is a restored row; it reads the values a body carries.
A restart passes only when the drive server counted one more start and no
counter went down; a reboot only with one more host boot and the time on going
on. A write passes only as its scene expects: a replacement retiring the old
part and counting the new one from zero, a baseline only by a developer, a
retry writing nothing, a restore going on from the copy with the copy added, a
restore onto a cloned disk refused. A refusal passes only with its reason. On
the stack the robot runs under the robot instance id its serial names, and a
fleet restart connects it by that id again. A started robot's store is read
only once it holds the row its link coming up commits, past the stop's row.
A call the Solution refuses for its token logs in again and is sent once more;
a second refusal fails the run. A restore sent again to a controller it is not
meant for passes only refused as for another controller, with no command of it
and no restored row in that controller's store, and its request left unsettled.
Each controller runs with the hardware value the drill names, and a hung one
can be held and let go.
"""

import hashlib
import pathlib
import sqlite3
import struct
import sys
import tempfile
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import counters_drill as drill  # noqa: E402
import counters_store as store  # noqa: E402

ROBOT = "11111111-1111-1111-1111-111111111111"


def varint(n):
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        out.append(b | (0x80 if n else 0))
        if not n:
            return bytes(out)


def field(number, wire, payload):
    key = varint(number << 3 | wire)
    if wire == 0:
        return key + varint(payload)
    if wire == 1:
        return key + payload
    return key + varint(len(payload)) + payload


def counter(item, value):
    return field(1, 2, item.encode()) + field(2, 1, struct.pack("<d", value))


def body(seq, prev, robot=ROBOT, values=(("server_starts", 1.0),), parts=(), request_id="",
         chain_id="", host_id=""):
    raw = field(1, 0, seq) + field(2, 2, prev) + field(3, 2, robot.encode()) + field(4, 0, 1)
    for item, value in values:
        raw += field(5, 2, counter(item, value))
    for name, serial, item, value in parts:
        part = field(1, 2, name.encode())
        if serial is not None:
            part += field(2, 2, serial.encode())
        part += field(3, 2, counter(item, value))
        raw += field(6, 2, part)
    if request_id:
        raw += field(7, 2, request_id.encode())
    if chain_id:
        raw += field(8, 2, chain_id.encode())
    if host_id:
        raw += field(9, 2, host_id.encode())
    return raw


def chain(n, first_prev=bytes(32), first_kind="report", ids=None):
    rows, prev = [], first_prev
    for seq in range(1, n + 1):
        raw = body(seq, prev, values=(("server_starts", float(seq)),),
                   chain_id=(ids or [""] * n)[seq - 1])
        h = hashlib.sha256(raw).digest()
        rows.append(store.Row(seq, first_kind if seq == 1 else "report", prev, h, raw, seq))
        prev = h
    return rows


class StoreChecker(unittest.TestCase):
    def test_a_sound_chain_checks(self):
        self.assertEqual(store.chain_problems(chain(3), ROBOT), [])

    def test_a_restored_first_row_may_name_a_row_before_it(self):
        self.assertEqual(store.chain_problems(chain(2, bytes([7]) * 32, "restored"), ROBOT), [])
        self.assertTrue(store.chain_problems(chain(2, bytes([7]) * 32, "report"), ROBOT))

    def test_a_tampered_body_a_broken_link_and_another_robot_are_problems(self):
        rows = chain(3)
        rows[1].body = rows[1].body[:-1] + b"\x02"
        self.assertTrue(any("hash" in p for p in store.chain_problems(rows, ROBOT)))
        rows = chain(3)
        rows[2].prev_hash = bytes(32)
        self.assertTrue(any("does not name row 2" in p for p in store.chain_problems(rows, ROBOT)))
        self.assertTrue(any("robot" in p for p in store.chain_problems(chain(1), "someone else")))

    def test_a_chain_holds_one_identity_and_rows_without_one(self):
        a, b = "0b5e6f7a-1c2d-4e3f-8a9b-0c1d2e3f4a5b", "1c2d3e4f-0000-4000-8000-000000000001"
        self.assertEqual(store.chain_problems(chain(3, ids=["", a, a]), ROBOT), [])
        self.assertEqual(store.chain_problems(chain(3, ids=[a, "", a]), ROBOT), [])
        self.assertTrue(any("of chain" in p for p in store.chain_problems(chain(2, ids=[a, b]), ROBOT)))
        self.assertEqual(store.body_of(body(1, bytes(32), chain_id=a)).chain_id, a)

    def test_a_body_reads_the_hardware_value_of_the_computer_that_wrote_it(self):
        h = "d11a0000-0000-4000-8000-0000000000a1"
        self.assertEqual(store.body_of(body(1, bytes(32), host_id=h)).host_id, h)
        self.assertEqual(store.body_of(body(1, bytes(32))).host_id, "")

    def test_a_body_reads_its_values_parts_and_request_id(self):
        b = store.body_of(body(4, bytes(32), parts=(("brake", "B2", "engagements", 3.0),),
                               request_id="r-1"))
        self.assertEqual((b.seq, b.robot_id, b.request_id), (4, ROBOT, "r-1"))
        self.assertEqual(b.robot, {"server_starts": 1.0})
        self.assertEqual(b.parts, {"brake": ("B2", {"engagements": 3.0})})

    def test_a_store_reads_whole(self):
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "robot.sqlite"
            conn = sqlite3.connect(path)
            conn.executescript(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value INTEGER);"
                "INSERT INTO meta VALUES ('schema_version', 6);"
                "CREATE TABLE chain (seq INTEGER PRIMARY KEY, kind TEXT, prev_hash BLOB, hash BLOB,"
                " body BLOB, at_ms INTEGER);"
                "CREATE TABLE part (id INTEGER PRIMARY KEY, name TEXT, serial TEXT, installed_ms"
                " INTEGER, retired_ms INTEGER, retired_seq INTEGER);"
                "CREATE TABLE baseline_value (seq INTEGER, part_id INTEGER, item TEXT, value REAL);")
            for r in chain(2):
                conn.execute("INSERT INTO chain VALUES (?, ?, ?, ?, ?, ?)",
                             (r.seq, r.kind, r.prev_hash, r.hash, r.body, r.at_ms))
            conn.commit()
            conn.close()
            s = store.summary(store.read(str(path)), ROBOT)
        self.assertEqual((s["schema"], len(s["chain"]), s["head"]["seq"], s["problems"]), (6, 2, 2, []))
        self.assertEqual((s["set_aside"], s["commands"]), ([], []))


class Verdicts(unittest.TestCase):
    def test_a_restart_counts_one_more_start_and_nothing_goes_down(self):
        before = {"server_starts": 3.0, "os_boots": 1.0, "pc_on_s": 100.0}
        self.assertEqual(drill.judge_counted_on(before, {**before, "server_starts": 5.0}, 2), [])
        self.assertTrue(drill.judge_counted_on(before, {**before, "server_starts": 4.0}, 2))
        self.assertTrue(drill.judge_counted_on(before, {**before, "server_starts": 5.0, "pc_on_s": 90.0}, 2))
        self.assertTrue(drill.judge_counted_on(before, {**before, "server_starts": 5.0, "os_boots": 2.0}, 2))

    def test_a_reboot_counts_one_more_boot_and_the_time_on_goes_on(self):
        before = {"server_starts": 3.0, "os_boots": 1.0, "pc_on_s": 100.0}
        after = {"server_starts": 4.0, "os_boots": 2.0, "pc_on_s": 130.0, "pc_on_boot_base_s": 100.0}
        self.assertEqual(drill.judge_rebooted(before, after), [])
        self.assertTrue(drill.judge_rebooted(before, {**after, "os_boots": 1.0}))
        self.assertTrue(drill.judge_rebooted(before, {**after, "pc_on_boot_base_s": 0.0, "pc_on_s": 30.0}))

    def test_a_refusal_passes_only_with_its_reason(self):
        self.assertEqual(drill.judge_refused(422, {"error": "used for another"}, "x"), [])
        self.assertEqual(drill.judge_refused(409, {"code": "robot_counters_failed"}, "x"), [])
        self.assertTrue(drill.judge_refused(200, {}, "x"))
        self.assertTrue(drill.judge_refused(500, "boom", "x"))
        self.assertTrue(drill.judge_refused(409, "", "x"))

    def test_the_solution_is_read_once_it_holds_the_row_and_has_filled_below_it(self):
        settled = drill.settled_at(27)
        self.assertFalse(settled({"chain": "verified", "reported": {"seq": 26}}), "not yet the row")
        self.assertFalse(settled({"chain": "unverified", "reported": {"seq": 27}}),
                         "the row in, the gap below it not yet filled")
        self.assertTrue(settled({"chain": "verified", "reported": {"seq": 27}}))
        self.assertTrue(settled({"chain": "mismatch", "reported": {"seq": 27}}),
                        "a mismatch is the Solution's word, for the judge")

    def test_the_chain_is_judged_by_the_store_and_the_solution(self):
        s = {"head": {"seq": 4}, "problems": []}
        self.assertEqual(drill.judge_chain(s, {"chain": "verified", "reported": {"seq": 4}}), [])
        self.assertTrue(drill.judge_chain(s, {"chain": "verified", "reported": {"seq": 3}}))
        self.assertTrue(drill.judge_chain(s, {"chain": "unverified", "reported": {"seq": 4}}))
        self.assertTrue(drill.judge_chain({**s, "problems": ["x"]}, None))

    def test_a_replacement_retires_the_old_part_and_counts_the_new_one_from_zero(self):
        store_after = {"parts": [{"name": "brake", "serial": None, "retired_seq": 5},
                                 {"name": "brake", "serial": "B2", "retired_seq": None}]}
        head = {"parts": {"brake": {"serial": "B2", "values": {"engagements": 1.0}}}}
        def judge(counted_before=7.0, engagements=1.0, starts=1, store_=store_after, audit_rows=1):
            reported = {"parts": {"brake": {"serial": "B2", "values": {"engagements": engagements}}}}
            return drill.judge_replaced(200, store_, "brake", "B2", counted_before, reported,
                                        audit_rows, starts)

        self.assertEqual(judge(), [])
        self.assertTrue(judge(engagements=8.0))
        self.assertTrue(judge(store_={"parts": store_after["parts"][1:]}))
        self.assertTrue(judge(audit_rows=2))
        # Each start engages the brake once and the stop commits it: a new part
        # counts one for each start since it was fitted, whatever the old one had.
        self.assertTrue(judge(engagements=0.0), "a new part stuck at zero")
        self.assertTrue(judge(counted_before=0.0, engagements=99.0), "no check switched off by a zero")
        self.assertEqual(judge(counted_before=0.0, engagements=1.0), [])
        self.assertEqual(judge(counted_before=1.0, engagements=1.0), [])
        self.assertTrue(judge(counted_before=1.0, engagements=2.0), "counted twice in one start")
        self.assertEqual(judge(counted_before=1.0, engagements=2.0, starts=2), [])
        self.assertTrue(judge(engagements=1.0, starts=2), "a start not counted")
        self.assertTrue(judge(engagements=3.0, starts=2))

    def test_the_oldest_build_released_writes_and_counts_on_and_each_build_is_verified(self):
        def built(seq, starts, serial, engagements):
            head = {"seq": seq, "robot": {"server_starts": starts, "os_boots": 1.0},
                    "parts": {"brake": {"serial": serial, "values": {"engagements": engagements}}}}
            parts = [{"name": "brake", "serial": None, "retired_seq": 5},
                     {"name": "brake", "serial": serial, "retired_seq": None}]
            return {"head": head, "parts": parts, "problems": []}

        def view(seq, chain="verified", reason=None):
            return {"chain": chain, "mismatch_reason": reason, "reported": {"seq": seq}}

        before = {"head": {"seq": 4, "robot": {"server_starts": 3.0, "os_boots": 1.0}}, "problems": []}
        # The row its link commits as the older build comes up lands before that
        # start's release test; the stop's row counts it.
        older = built(7, 5.0, "OLD-BUILD", 0.0)
        stopped = built(8, 5.0, "OLD-BUILD", 1.0)
        after = built(10, 7.0, "OLD-BUILD", 2.0)

        def judge(status=200, older_=older, older_view=view(7), stopped_=stopped, after_=after,
                  after_view=view(10), audit_rows=1):
            return drill.judge_versions(status, before, older_, older_view, stopped_, after_,
                                        after_view, 5.0, audit_rows)

        self.assertEqual(judge(), [])
        # A build older than chain identities: its write refused, its rows refused.
        self.assertTrue(judge(status=409))
        self.assertTrue(judge(older_view=view(7, "mismatch", "identity_missing")))
        self.assertTrue(judge(after_view=view(10, "mismatch", "identity_missing")))
        self.assertTrue(judge(older_view=view(6)))
        self.assertTrue(judge(audit_rows=0))
        self.assertTrue(judge(audit_rows=2))
        started_once = {**older["head"], "robot": {"server_starts": 4.0, "os_boots": 1.0}}
        self.assertTrue(judge(older_={**older, "head": started_once}))
        self.assertTrue(judge(stopped_=built(8, 5.0, "OLD-BUILD", 6.0)), "the old count carried over")
        self.assertTrue(judge(stopped_=built(8, 5.0, "OLD-BUILD", 0.0)), "the start not counted")
        self.assertTrue(judge(after_=built(10, 8.0, "OLD-BUILD", 2.0)))
        # This build again keeps the part the older build fitted and counts it on.
        self.assertTrue(judge(after_=built(10, 7.0, None, 2.0)), "the serial lost")
        self.assertTrue(judge(after_=built(10, 7.0, "OTHER", 2.0)), "another serial")
        self.assertTrue(judge(after_=built(10, 7.0, "OLD-BUILD", 0.0)), "the part's count reset")
        self.assertTrue(judge(after_=built(10, 7.0, "OLD-BUILD", 1.0)), "the part's count not on")
        no_retired = {**after, "parts": after["parts"][1:]}
        self.assertTrue(judge(after_=no_retired), "the retired row gone")
        still_fitted = {**after, "parts": [{"name": "brake", "serial": "OLD-BUILD", "retired_seq": 8}]}
        self.assertTrue(judge(after_=still_fitted), "the part retired again")
        no_part = {**after, "head": {**after["head"], "parts": {}}}
        self.assertTrue(judge(after_=no_part), "the head carries no brake")

    def test_a_baseline_is_a_developers(self):
        s = {"head": {"kind": "baseline"}, "baseline_values": 6}
        self.assertEqual(drill.judge_baseline(200, 403, s, 1), [])
        self.assertTrue(drill.judge_baseline(200, 200, s, 1))
        self.assertTrue(drill.judge_baseline(200, 403, {**s, "baseline_values": 0}, 1))

    def test_a_retry_writes_nothing_and_another_write_under_its_id_is_refused(self):
        refused = (422, {"error": "request_id was already used for another counters write"})
        self.assertEqual(drill.judge_retried((200, {}), 6, 6, 1, 1, [refused, refused]), [])
        self.assertTrue(drill.judge_retried((200, {}), 6, 7, 1, 1, [refused]))
        self.assertTrue(drill.judge_retried((200, {}), 6, 6, 1, 2, [refused]))
        self.assertTrue(drill.judge_retried((200, {}), 6, 6, 1, 1, [(200, {})]))

    def test_a_restore_goes_on_from_the_copy_with_the_copy_added(self):
        waiting = {"chain": "mismatch", "mismatch_reason": "chain_restarted", "restorable": True}
        copy = {"seq": 40, "robot": {"server_starts": 5.0, "pc_on_s": 1000.0, "pc_on_boot_base_s": 900.0}}
        own = {"server_starts": 2.0, "pc_on_s": 50.0, "pc_on_boot_base_s": 30.0}
        head = {"kind": "restored", "seq": 41,
                "robot": {"server_starts": 7.0, "pc_on_s": 1050.0, "pc_on_boot_base_s": 1030.0}}
        after = {"head": head, "set_aside": [{"seq": 1}, {"seq": 2}]}
        verified = {"chain": "verified", "restorable": False}
        again = (422, {"error": "this store took a copy before"})
        ok = drill.judge_restored(waiting, 200, after, copy, 2, own, verified, again, 1)
        self.assertEqual(ok, [])
        base_copied = {**after, "head": {**head, "robot": {**head["robot"], "pc_on_boot_base_s": 930.0}}}
        self.assertTrue(drill.judge_restored(waiting, 200, base_copied, copy, 2, own, verified, again, 1))
        self.assertTrue(drill.judge_restored({**waiting, "restorable": False}, 200, after, copy, 2, own,
                                             verified, again, 1))
        self.assertTrue(drill.judge_restored(waiting, 200, after, copy, 3, own, verified, again, 1))
        self.assertTrue(drill.judge_restored(waiting, 200, after, copy, 2, own, verified, (200, {}), 1))

    def test_a_restore_adds_the_time_the_robot_ran_since_its_own_row(self):
        waiting = {"chain": "mismatch", "mismatch_reason": "chain_restarted", "restorable": True}
        copy = {"seq": 40, "robot": {"server_starts": 5.0, "pc_on_s": 1000.0, "server_run_s": 500.0,
                                     "pc_on_boot_base_s": 900.0}}
        own = {"server_starts": 2.0, "pc_on_s": 50.0, "server_run_s": 40.0, "pc_on_boot_base_s": 30.0}
        verified = {"chain": "verified", "restorable": False}
        again = (422, {"error": "this store took a copy before"})

        def judged(robot, ran_s):
            after = {"head": {"kind": "restored", "seq": 41, "robot": robot}, "set_aside": [{"seq": 1}]}
            return drill.judge_restored(waiting, 200, after, copy, 1, own, verified, again, 1, ran_s)

        # The robot ran 20 s after its own row before the restore added the copy.
        ran = {"server_starts": 7.0, "pc_on_s": 1070.2, "server_run_s": 560.2, "pc_on_boot_base_s": 1030.0}
        self.assertEqual(judged(ran, 25.0), [])
        self.assertTrue(judged(ran, 10.0))
        self.assertTrue(judged({**ran, "pc_on_s": 1049.0}, 25.0))
        self.assertTrue(judged({**ran, "server_starts": 8.0}, 25.0))
        self.assertTrue(judged({**ran, "pc_on_boot_base_s": 1040.0}, 25.0))

    def test_rows_the_solution_had_not_taken_come_from_the_fleet_after_the_controller_left(self):
        made = {"head": {"seq": 30}}
        waiting = {"chain": "mismatch", "mismatch_reason": "chain_restarted", "restorable": True,
                   "reported": {"seq": 30}}

        def judge(waiting_=waiting, held=(28, 29, 30), before_swap=()):
            return drill.judge_untaken(made, waiting_, 27, list(held), list(before_swap))

        self.assertEqual(judge(), [])
        self.assertTrue(judge(waiting_={**waiting, "reported": {"seq": 28}}),
                        "the replaced controller's last rows lost with it")
        self.assertTrue(judge(waiting_={**waiting, "restorable": False}))
        # A fleet that kept only each robot's newest row gives the last one alone.
        self.assertTrue(judge(held=(30,)), "the rows before the last lost with the controller")
        self.assertTrue(judge(held=(28, 30)))

    def test_the_scene_needs_two_new_rows_or_a_newest_only_fleet_passes_it(self):
        # One new row: the fleet's newest-only copy gives it, so nothing is proved.
        waiting = {"restorable": True, "reported": {"seq": 28}}
        self.assertTrue(drill.judge_untaken({"head": {"seq": 28}}, waiting, 27, [28]))
        self.assertTrue(drill.judge_untaken({"head": {"seq": 27}}, {**waiting, "reported": {"seq": 27}},
                                            27, []), "no new row at all")
        two = drill.judge_untaken({"head": {"seq": 29}}, {**waiting, "reported": {"seq": 29}},
                                  27, [28, 29], [])
        self.assertEqual(two, [])

    def test_rows_the_solution_took_before_the_swap_prove_nothing_about_the_fleet(self):
        made = {"head": {"seq": 30}}
        waiting = {"restorable": True, "reported": {"seq": 30}}

        def judge(before_swap):
            return drill.judge_untaken(made, waiting, 27, [28, 29, 30], before_swap)

        self.assertEqual(judge([]), [])
        # One of three taken first: two came only from the fleet, which is enough
        # to tell a newest-only copy from a whole one.
        self.assertEqual(judge([28]), [])
        # Two of three taken first: one row only the fleet could give.
        taken_first = judge([28, 29])
        self.assertTrue(taken_first and all("inconclusive" in f for f in taken_first), taken_first)
        self.assertTrue(judge([28, 29, 30]), "the Solution held them all: the scene proved nothing")
        # Rows outside the scene's range are no part of it.
        self.assertEqual(judge([10, 11]), [])

    def test_rows_no_one_holds_any_more_show_as_left_by_a_replaced_controller(self):
        waiting = {"chain": "mismatch", "mismatch_reason": "chain_restarted", "restorable": True}
        after = {"chain": "unverified", "unverified_reason": "controller_replaced", "restorable": False,
                 "reported": {"seq": 34, "kind": "restored"}}

        waiting = {**waiting, "reported": {"seq": 33}}

        def judge(waiting_=waiting, status=200, after_=after, missing=(31, 32), held=(), late=()):
            return drill.judge_unfillable(waiting_, 33, status, after_, list(missing), list(held),
                                          list(late))

        self.assertEqual(judge(), [])
        self.assertTrue(judge(waiting_={**waiting, "restorable": False}))
        self.assertTrue(judge(status=409))
        self.assertTrue(judge(after_={**after, "chain": "verified", "unverified_reason": None}),
                        "a gap read as whole")
        self.assertTrue(judge(after_={**after, "unverified_reason": None}), "no reason given")
        self.assertTrue(judge(after_={**after, "restorable": True}))
        self.assertTrue(judge(missing=()), "no row was made off the fleet: the scene made no gap")
        self.assertTrue(judge(held=(31,)), "a row made off the fleet reached the Solution")
        self.assertTrue(judge(waiting_={**waiting, "reported": {"seq": 30}}),
                        "the row past the gap never taken: no gap below the restore")

    def test_the_restored_row_must_be_in_the_solution_for_the_gap_to_be_read_as_left(self):
        waiting = {"restorable": True, "reported": {"seq": 33}}
        after = {"chain": "unverified", "unverified_reason": "controller_replaced", "restorable": False}

        def judge(reported):
            return drill.judge_unfillable(waiting, 33, 200, {**after, "reported": reported},
                                          [31], [], [])

        # The same reason comes from a gap above the chain's head: the restore not
        # yet reflected must not pass.
        self.assertTrue(judge({"seq": 33, "kind": "report"}), "the restored row 34 not in the Solution")
        self.assertTrue(judge({"seq": 34, "kind": "report"}), "row 34 is not a restored row")
        self.assertTrue(judge(None))
        self.assertEqual(judge({"seq": 34, "kind": "restored"}), [])
        self.assertEqual(judge({"seq": 35, "kind": "restored"}), [])

    def test_the_reviews_own_reproductions_no_longer_pass(self):
        # One new row passed as a whole scene.
        self.assertTrue(drill.judge_untaken({"head": {"seq": 28}},
                                            {"restorable": True, "reported": {"seq": 28}}, 27, [28]))
        # The restored row 34 never reflected, and the verdict passed.
        waiting = {"chain": "mismatch", "mismatch_reason": "chain_restarted", "restorable": True,
                   "reported": {"seq": 33}}
        after = {"chain": "unverified", "unverified_reason": "controller_replaced", "restorable": False,
                 "reported": {"seq": 33, "kind": "report"}}
        self.assertTrue(drill.judge_unfillable(waiting, 33, 200, after, [31], []))

    def test_the_solution_taking_rows_below_the_restored_one_after_it_is_a_new_ask(self):
        waiting = {"restorable": True, "reported": {"seq": 33}}
        after = {"chain": "unverified", "unverified_reason": "controller_replaced", "restorable": False,
                 "reported": {"seq": 34, "kind": "restored"}}
        self.assertEqual(drill.judge_unfillable(waiting, 33, 200, after, [31], [], []), [])
        late = drill.judge_unfillable(waiting, 33, 200, after, [31], [], [32])
        self.assertTrue(late and "again" in late[0], late)

    def test_a_restore_onto_a_clone_is_refused_and_writes_nothing(self):
        forked = {"chain": "mismatch", "mismatch_reason": "prev_hash", "restorable": False}
        refused = (422, {"error": "this store's chain began as the copy's did"})
        self.assertEqual(drill.judge_clone_refused(forked, refused, 3, 3), [])
        self.assertTrue(drill.judge_clone_refused({**forked, "restorable": True}, refused, 3, 3))
        self.assertTrue(drill.judge_clone_refused(forked, (200, {}), 3, 4))


class Controllers(unittest.TestCase):
    """D11: a restore whose answer was lost, sent again to other controllers."""

    REQUEST = "5f0c0000-0000-4000-8000-000000000001"

    def test_the_scene_starts_from_a_waiting_controller_whose_answer_was_lost(self):
        waiting = {"chain": "mismatch", "restorable": True}
        self.assertEqual(drill.judge_answer_lost(waiting, 504, {"error": "timed out"}), [])
        self.assertEqual(drill.judge_answer_lost(waiting, 409, {"reason_code": "x"}), [])
        self.assertTrue(drill.judge_answer_lost(waiting, 200, {}))
        self.assertTrue(drill.judge_answer_lost({**waiting, "restorable": False}, 504, {}))

    def test_another_controller_refuses_and_writes_nothing(self):
        before = {"chain": [{"seq": 1, "kind": "report"}], "commands": []}
        after = {"chain": [{"seq": 1, "kind": "report"}, {"seq": 2, "kind": "report"}],
                 "commands": []}
        refused = (409, {"reason_code": drill.WRONG_CONTROLLER, "error": "for another"})
        self.assertEqual(drill.judge_wrong_controller(refused, before, after, self.REQUEST), [])
        done = (200, {})
        self.assertTrue(drill.judge_wrong_controller(done, before, after, self.REQUEST))
        other = (409, {"reason_code": "robot_counters_not_restorable"})
        self.assertTrue(drill.judge_wrong_controller(other, before, after, self.REQUEST))
        carried = {**after, "commands": [{"request_id": self.REQUEST}]}
        self.assertTrue(drill.judge_wrong_controller(refused, before, carried, self.REQUEST))
        restored = {**after, "chain": [{"seq": 41, "kind": "restored"}]}
        self.assertTrue(drill.judge_wrong_controller(refused, before, restored, self.REQUEST))

    def test_a_refusing_controller_changes_nothing_else_in_its_store(self):
        def stored(robot=None, **kw):
            robot = robot or {"server_starts": 1.0, "os_boots": 1.0, "pc_on_s": 50.0}
            return {"chain": [{"seq": 1, "kind": "report"}], "commands": [], "set_aside": [],
                    "problems": [], "head": {"robot": robot}, **kw}

        refused = (409, {"reason_code": drill.WRONG_CONTROLLER})
        before = stored()
        grown = stored({"server_starts": 1.0, "os_boots": 1.0, "pc_on_s": 80.0})
        self.assertEqual(drill.judge_wrong_controller(refused, before, grown, self.REQUEST), [])
        aside = stored(set_aside=[{"seq": 1, "kind": "report"}])
        self.assertTrue(drill.judge_wrong_controller(refused, before, aside, self.REQUEST))
        broken = stored(problems=["row 1: its body does not hash to its hash"])
        self.assertTrue(drill.judge_wrong_controller(refused, before, broken, self.REQUEST))
        down = stored({"server_starts": 1.0, "os_boots": 1.0, "pc_on_s": 10.0})
        self.assertTrue(drill.judge_wrong_controller(refused, before, down, self.REQUEST))
        started = stored({"server_starts": 2.0, "os_boots": 1.0, "pc_on_s": 80.0})
        self.assertTrue(drill.judge_wrong_controller(refused, before, started, self.REQUEST))
        # What it set aside before the request stays; a change is what fails.
        kept = stored(set_aside=[{"seq": 1, "kind": "report"}])
        self.assertEqual(drill.judge_wrong_controller(refused, kept, kept, self.REQUEST), [])

    def test_each_controller_runs_under_the_identity_the_scene_gives_it(self):
        y = {"chain_id": "chain-y", "host_id": drill.Y_HOST}
        self.assertEqual(drill.judge_controller_identity(y), [])
        self.assertTrue(drill.judge_controller_identity({**y, "chain_id": ""}))
        self.assertTrue(drill.judge_controller_identity({**y, "host_id": drill.Z_HOST}))
        self.assertTrue(drill.judge_controller_identity(None))

        def judge(name, z, host):
            return drill.judge_controller_identity(y, name, z, host)

        empty = {"chain_id": "chain-z", "host_id": drill.Z_HOST}
        self.assertEqual(judge("empty", empty, drill.Z_HOST), [])
        self.assertTrue(judge("empty", {**empty, "chain_id": "chain-y"}, drill.Z_HOST), "not another chain")
        self.assertTrue(judge("empty", {**empty, "chain_id": ""}, drill.Z_HOST))
        self.assertTrue(judge("empty", {**empty, "host_id": drill.Y_HOST}, drill.Z_HOST))
        copy = {"chain_id": "chain-y", "host_id": drill.OTHER_HOST}
        self.assertEqual(judge("disk-copy", copy, drill.OTHER_HOST), [])
        self.assertTrue(judge("disk-copy", {**copy, "chain_id": "chain-z"}, drill.OTHER_HOST))
        self.assertTrue(judge("disk-copy", {**copy, "host_id": drill.Y_HOST}, drill.OTHER_HOST),
                        "the copy still carrying the target's host value")
        bare = {"chain_id": "chain-y", "host_id": ""}
        self.assertEqual(judge("disk-copy-no-host", bare, drill.NO_HOST), [])
        self.assertTrue(judge("disk-copy-no-host", {**bare, "host_id": drill.OTHER_HOST}, drill.NO_HOST),
                        "a host value read where the firmware gives none")
        self.assertTrue(judge("disk-copy-no-host", {**bare, "chain_id": "chain-z"}, drill.NO_HOST))
        self.assertTrue(judge("disk-copy", None, drill.OTHER_HOST), "no row at all")

    def test_only_the_target_settles_the_request(self):
        self.assertEqual(drill.judge_unsettled([["sent", "t"]]), [])
        self.assertTrue(drill.judge_unsettled([["refused", "t"]]))
        self.assertTrue(drill.judge_unsettled([["sent", "f"]]))
        self.assertTrue(drill.judge_unsettled([]))

    def test_a_controller_announces_the_hardware_value_it_is_given(self):
        base = {"PATH": "p", "PROBE_TLS_CA": "ca", "PROBE_HOST_ID": "from-the-shell"}
        env = drill.robot_env(base, pathlib.Path("d"), drill.OTHER_HOST)
        self.assertEqual(env["PROBE_HOST_ID"], drill.OTHER_HOST)
        self.assertNotIn("PROBE_TLS_CA", env)
        self.assertNotIn("PROBE_HOST_ID", drill.robot_env(base, pathlib.Path("d"), None),
                         "none given = what the firmware gives")
        self.assertEqual(drill.robot_env(base, pathlib.Path("d"), drill.NO_HOST)["PROBE_HOST_ID"],
                         "none")

    def test_a_controller_off_the_fleet_dials_a_port_no_broker_listens_on(self):
        on = drill.robot_env({}, pathlib.Path("d"), None)
        off = drill.robot_env({}, pathlib.Path("d"), None, offline=True)
        self.assertEqual(on["CONDUIT_BROKER_PORT"], "1883")
        self.assertEqual(off["CONDUIT_BROKER_PORT"], drill.OFFLINE_BROKER_PORT)
        self.assertNotEqual(off["CONDUIT_BROKER_PORT"], on["CONDUIT_BROKER_PORT"])

    def test_a_start_is_read_as_brake_tested_once_its_log_says_so(self):
        with tempfile.TemporaryDirectory() as tmp:
            robot = drill.Robot(pathlib.Path(tmp) / "data", logs=pathlib.Path(tmp))
            robot.boots = 2
            log = pathlib.Path(tmp) / "robot-boot-2.log"
            self.assertFalse(robot.brake_tested(within=0.3), "no log yet")
            log.write_text("INFO fleet link: connected\n", encoding="utf-8")
            self.assertFalse(robot.brake_tested(within=0.3), "the link up, the test not passed")
            (pathlib.Path(tmp) / "robot-boot-1.log").write_text(
                f"INFO SafetyThread: {drill.BRAKE_TESTED}: an earlier start\n", encoding="utf-8")
            self.assertFalse(robot.brake_tested(within=0.3), "an earlier start's test is not this one's")
            with log.open("a", encoding="utf-8") as f:
                f.write(f"INFO SafetyThread: {drill.BRAKE_TESTED}: the brakes released and engaged again\n")
            self.assertTrue(robot.brake_tested(within=0.3))

    def test_a_held_process_lets_go_and_can_be_killed(self):
        import subprocess
        import time
        child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
        try:
            drill.suspend(child.pid)
            time.sleep(0.2)
            self.assertIsNone(child.poll())
            drill.suspend(child.pid, resume=True)
            drill.suspend(child.pid)
        finally:
            child.kill()
            child.wait(10)
        self.assertIsNotNone(child.poll(), "a held process is killed as it stands")


class StackRobot(unittest.TestCase):
    def test_the_robot_runs_under_the_instance_id_its_serial_names(self):
        page = {"items": [{"id": "a", "serial_number": "CONDUIT-02"},
                          {"id": "b", "serial_number": "CONDUIT-01"}], "total": 2}
        self.assertEqual(drill.instance_in(page, "CONDUIT-01"), "b")
        self.assertIsNone(drill.instance_in(page, "CONDUIT-03"))
        self.assertIsNone(drill.instance_in({"items": []}, "CONDUIT-01"))
        self.assertIsNone(drill.instance_in("not found", "CONDUIT-01"))

    def test_a_started_robot_is_read_once_its_link_row_is_in(self):
        stops_on_3 = iter([{"head": {"seq": 3}}, {"head": {"seq": 3}}, {"head": {"seq": 4}}])
        self.assertEqual(drill.past_row(lambda: next(stops_on_3), 3, 5, pause=0)["head"]["seq"], 4)
        self.assertEqual(drill.past_row(lambda: {"head": {"seq": 3}}, 3, 0, pause=0)["head"]["seq"], 3)
        self.assertEqual(drill.past_row(lambda: {"head": {"seq": 1}}, 0, 5, pause=0)["head"]["seq"], 1)
        self.assertEqual(drill.head_seq({"head": None}), 0)

    def test_a_restart_is_read_past_the_stop_row(self):
        class Robot:
            data, up, reads = "d", False, 0

            def start(self):
                self.up = True

        robot = Robot()

        def read(_data):
            # The link row lands on the second read after the start.
            if robot.up:
                robot.reads += 1
            return {"head": {"seq": 4 if robot.reads >= 2 else 3}}

        kept, drill.store = drill.store, read
        try:
            self.assertEqual(drill.started(robot)["head"]["seq"], 4)
        finally:
            drill.store = kept

    def test_a_fleet_restart_connects_the_robot_by_the_same_id(self):
        cmd = drill.restart_command(None, "b")
        self.assertEqual(cmd[cmd.index("-FirstRobotId") + 1], "b")
        self.assertNotIn("-SwInstanceId", cmd)
        cmd = drill.restart_command("sw", "b")
        self.assertEqual(cmd[cmd.index("-SwInstanceId") + 1], "sw")


class Promotion(unittest.TestCase):
    def test_a_row_passes_only_when_the_new_fleet_held_it_past_the_robots_last_row(self):
        judge = drill.judge_relayed
        self.assertEqual(judge(33, [34], [34]), [])
        self.assertEqual(judge(33, [34, 35], [35]), [])
        self.assertTrue(judge(33, [], []), "the new fleet relayed nothing")

    def test_a_row_only_the_solution_holds_is_no_proof_of_the_fleet(self):
        # The Solution stamps the rows it fills from the robot with its own clock.
        failed = drill.judge_relayed(33, [], [34])
        self.assertTrue(failed and all("inconclusive" in f for f in failed), failed)

    def test_a_row_not_past_the_robots_last_is_the_old_fleets(self):
        self.assertTrue(drill.judge_relayed(33, [33], [33]))
        self.assertTrue(drill.judge_relayed(33, [30, 33], [34]))
        self.assertTrue(drill.judge_relayed(33, [34], [30]), "the Solution took no row past the last")
        self.assertTrue(drill.judge_relayed(33, [34], []))

    def test_the_ledger_is_emptied_and_marked_between_the_old_fleet_and_the_new(self):
        events = []

        class FakeRobot:
            data = "d"

            def stop(self):
                events.append("robot stop")

            def start(self):
                events.append("robot start")

        def sql(db, query):
            events.append("delete" if query.startswith("DELETE") else
                          "since" if "now()" in query else "sql")
            return [["2026-12-18 10:00:00+00"]]

        patches = [
            mock.patch.object(drill, "store", lambda data: {"head": {"seq": 33}}),
            mock.patch.object(drill, "sql", sql),
            mock.patch.object(drill, "kill_fleet", lambda: events.append("kill fleet")),
            mock.patch.object(drill, "start_fleet", lambda sw: events.append("start fleet")),
            mock.patch.object(drill, "wait_ledger_row", lambda held: events.append("ledger") or [34]),
            mock.patch.object(drill, "wait_relayed", lambda since, held: events.append("taken") or [34]),
            mock.patch.object(drill, "reported_now", lambda *a: ({"head": {"seq": 35}}, {})),
            mock.patch.object(drill, "keep", lambda *a: None),
            mock.patch.object(drill, "judge_counted_on", lambda *a: []),
            mock.patch.object(drill, "judge_chain", lambda *a: []),
        ]
        for patch in patches:
            patch.start()
            self.addCleanup(patch.stop)
        self.assertEqual(drill.run_promotion(FakeRobot(), None, None), [])
        order = [e for e in events if e != "sql"]
        self.assertEqual(order, ["robot stop", "kill fleet", "delete", "since", "start fleet",
                                 "robot start", "ledger", "taken"])


class TokenRenewal(unittest.TestCase):
    def setUp(self):
        self.sent = []
        self.answers = []
        self.real_send = drill.send
        drill.send = self.fake_send

    def tearDown(self):
        drill.send = self.real_send

    def fake_send(self, method, path, token=None, body=None):
        self.sent.append((method, path, token))
        return self.answers.pop(0)

    def test_an_expired_token_is_taken_again_and_the_call_sent_once_more(self):
        self.answers = [(200, {"access_token": "t1"}), (401, {"error": "ExpiredSignature"}),
                        (200, {"access_token": "t2"}), (200, {"seq": 7})]
        admin = drill.login("admin")
        self.assertEqual(drill.call("GET", "/counters", admin), (200, {"seq": 7}))
        self.assertEqual(self.sent, [("POST", "/auth/login", None), ("GET", "/counters", "t1"),
                                     ("POST", "/auth/login", None), ("GET", "/counters", "t2")])
        self.answers = [(200, {"seq": 8})]
        drill.call("GET", "/counters", admin)
        self.assertEqual(self.sent[-1], ("GET", "/counters", "t2"))

    def test_a_second_refusal_fails_the_run(self):
        self.answers = [(200, {"access_token": "t1"}), (401, {"error": "ExpiredSignature"}),
                        (200, {"access_token": "t2"}), (401, {"error": "ExpiredSignature"})]
        admin = drill.login("admin")
        with self.assertRaises(SystemExit) as failed:
            drill.call("GET", "/counters", admin)
        self.assertIn("admin", str(failed.exception.code))
        self.assertEqual(len(self.sent), 4)

    def test_other_refusals_are_answers_not_renewals(self):
        self.answers = [(200, {"access_token": "t1"}), (403, {"error": "forbidden"})]
        admin = drill.login("admin")
        self.assertEqual(drill.call("POST", "/baseline", admin, {}), (403, {"error": "forbidden"}))
        self.assertEqual(len(self.sent), 2)


if __name__ == "__main__":
    unittest.main()
