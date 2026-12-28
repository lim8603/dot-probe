"""Checks the update hold drill's verdicts and the release it packs, offline.

    python deploy/drills/tests/test_update_hold_drill.py

An install passes only when another process runs the new version's program and
the robot was asked twice and never refused. A silence is told with its grade
and how long it stood, one before the scene left out. What the fleet sent is
counted only within the time asked for, a release apart from a cancel. The packed
model starts the robot at its wait node, and only the slow version waits after it is
unpacked. An update of a robot that arrived low passes only once it charged to the
target, and says nothing when the robot did not arrive low.
"""

import io
import json
import pathlib
import sys
import tempfile
import unittest
import zipfile
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import update_hold_drill as drill  # noqa: E402

OLD = (10, "C:/agent/versions/1.0/robot-serve.exe")
NEW = (20, "C:/agent/versions/2.0/robot-serve.exe")


class NewVersion(unittest.TestCase):
    def test_a_new_process_of_the_new_version_asked_twice_passes(self):
        self.assertEqual(drill.judge_new_version(OLD, NEW, "2.0", ["intent=3", "intent=3"]), [])

    def test_each_thing_missing_fails(self):
        for after, asked in ((OLD, ["", ""]), ((20, OLD[1]), ["", ""]), ((None, ""), ["", ""]), (NEW, [""]),
                             (NEW, ["", 'intent=3 refused="robot_busy"'])):
            self.assertTrue(drill.judge_new_version(OLD, after, "2.0", asked), (after, asked))


class Silences(unittest.TestCase):
    def test_each_is_told_with_its_grade_and_length(self):
        raised = [(1.0, "A", drill.COMMS_LOST, "Warning"), (12.0, "A", drill.COMMS_LOST, "Warning"),
                  (13.0, "B", drill.COMMS_LOST, "Warning"), (20.0, "A", drill.COMMS_LOST, "Danger")]
        cleared = [(2.0, "A", drill.COMMS_LOST), (15.5, "A", drill.COMMS_LOST)]
        self.assertEqual(drill.silences(raised, cleared, "A", 10.0),
                         ["Warning at +2.0 s, stood 3.5 s", "Danger at +10.0 s, still stands"])


class SentToTheRobot(unittest.TestCase):
    def test_only_what_was_sent_in_the_time_counts(self):
        sent = drill.Sent.__new__(drill.Sent)
        sent.heard = [(1.0, "cmd", {}), (5.0, "interrupt", {2: 1}), (6.0, "interrupt", {2: 5}), (9.0, "cmd", {})]
        self.assertEqual(sent.between(2.0, 8.0), {"dispatch": 0, "release": 1, "other interrupt": 1})


class Release(unittest.TestCase):
    def test_the_robot_starts_at_its_wait_node(self):
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(drill, "BIN", pathlib.Path(folder)):
            (pathlib.Path(folder) / f"robot-serve{drill.EXE}").write_bytes(b"exe")
            host = drill.RobotHost(None, "id")
            artifact, slow = host.package(host.new), host.package(host.slow)
        with zipfile.ZipFile(io.BytesIO(artifact)) as z:
            manifest = json.loads(z.read("probe-manifest.json"))
            self.assertIn(b"start = { x = 3.0, y = 23.0 }", z.read("robot.toml"))
            self.assertIn(manifest["executable"], z.namelist())
            self.assertIn(manifest["args"][0], z.namelist())
            self.assertNotIn("post_install_script", manifest)
        with zipfile.ZipFile(io.BytesIO(slow)) as z:
            step = json.loads(z.read("probe-manifest.json"))["post_install_script"]
            self.assertIn(step, z.namelist())


class LowBattery(unittest.TestCase):
    def test_only_a_charge_to_the_target_before_the_hold_passes(self):
        judge = drill.judge_low
        self.assertEqual(judge(0.29, 0.3, True, 0.9, 0.9), ([], None))
        for charging, held_at in ((False, 0.29), (True, 0.5), (True, None)):
            f, gap = judge(0.29, 0.3, charging, held_at, 0.9)
            self.assertTrue(f, (charging, held_at))
            self.assertIsNone(gap)

    def test_a_robot_that_did_not_arrive_low_proves_nothing(self):
        for arrived in (0.31, None):
            f, gap = drill.judge_low(arrived, 0.3, False, 0.31, 0.9)
            self.assertEqual(f, [])
            self.assertTrue(gap)


if __name__ == "__main__":
    unittest.main()
