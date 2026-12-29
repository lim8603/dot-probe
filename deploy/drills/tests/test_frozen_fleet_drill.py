"""Checks, offline, the verdicts of the drill of a fleet that freezes past its lease, that it can
freeze a process and let it go on, and that the two fleets share nothing but the ledger.

    python deploy/drills/tests/test_frozen_fleet_drill.py
"""

import subprocess
import sys
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import frozen_fleet_drill as drill  # noqa: E402

OLD, NEW = drill.who("A"), drill.who("B")


class Verdicts(unittest.TestCase):
    def test_the_old_fleet_may_write_only_of_itself(self):
        quiet = [(NEW, "orders", 9), (OLD, "fleet_runs", 1), (OLD, "fleet_lease", 1)]
        self.assertEqual(drill.judge_silent(quiet, OLD), [])
        for table in ("orders", "order_events", "robot_payload", "fleet_state", "payload_moves"):
            self.assertEqual(len(drill.judge_silent([*quiet, (OLD, table, 1)], OLD)), 1, table)

    def test_what_is_committed_late_counts_whenever_it_was_written(self):
        before = {(OLD, "orders"): 3, (NEW, "orders"): 1}
        self.assertEqual(drill.committed_since(before, before), [])
        after = before | {(OLD, "orders"): 4, (OLD, "fleet_state"): 2}
        self.assertEqual(drill.committed_since(before, after), [(OLD, "orders", 1), (OLD, "fleet_state", 2)])

    def test_an_ended_order_stays_as_it_ended(self):
        before = {"a": "completed", "b": "failed", "c": "processing"}
        self.assertEqual(drill.judge_kept(before, before | {"c": "completed"}), [])
        for after in ({"a": "processing"}, {"a": "failed"}, {"b": "completed"}):
            self.assertEqual(len(drill.judge_kept(before, before | after)), 1, after)
        self.assertEqual(len(drill.judge_kept(before, {"b": "failed"})), 1)

    def test_each_order_taken_ends(self):
        self.assertEqual(drill.judge_ended({"a", "b"}, {"a": "completed", "b": "cancelled", "x": "processing"}), [])
        self.assertEqual(len(drill.judge_ended({"a", "b"}, {"a": "processing"})), 2)


class Setup(unittest.TestCase):
    def test_the_fleets_share_the_ledger_and_no_address(self):
        a, b = (drill.fleet_env(side, "k") for side in "AB")
        same = {name for name in a if a[name] == b[name]}
        self.assertFalse({"COMPUTERNAME", "FLEET_GRPC_ADDR", "FLEET_HTTP_ADDR", "FLEET_PEER_ADDR", "REWIND_DIR",
                          "FLEET_LEDGER_DATABASE_URL"} & same)
        self.assertEqual(*(env["FLEET_LEDGER_DATABASE_URL"].split("?")[0] for env in (a, b)))
        # The stack's own, so the drill never touches what it runs on.
        used = {port for ports in drill.PORTS.values() for port in ports.values()}
        self.assertEqual(len(used), 6)
        self.assertFalse(used & {21061, 21062, 8081, 8080, 1883, 21111, 27421})

    def test_the_demo_world_has_the_places(self):
        world = drill.WORLD.read_text(encoding="utf-8")
        for place in drill.PLACES:
            self.assertIn(f'"{place}"', world)


class Freeze(unittest.TestCase):
    def test_a_frozen_process_stands_and_goes_on(self):
        count = "import sys,time\nfor i in range(10**6): print(i, flush=True); time.sleep(0.02)"
        with subprocess.Popen([sys.executable, "-u", "-c", count], stdout=subprocess.PIPE, text=True) as process:
            try:
                process.stdout.readline()
                drill.suspended(process.pid, True)
                time.sleep(0.5)
                drill.suspended(process.pid, False)
                began, last = time.monotonic(), 0
                while time.monotonic() - began < 0.3:
                    last = int(process.stdout.readline())
                # Some 15 more in that time, not the 25 it would have counted meanwhile as well.
                self.assertGreater(last, 0)
                self.assertLess(last, 30)
            finally:
                process.kill()


if __name__ == "__main__":
    unittest.main()
