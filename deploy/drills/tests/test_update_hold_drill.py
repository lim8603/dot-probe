"""Checks the update hold drill's verdicts and the release it packs, offline.

    python deploy/drills/tests/test_update_hold_drill.py

An install passes only when another process runs the new version's program and
the robot was asked twice and never refused. A silence is told with its grade
and how long it stood, one before the scene left out. What the fleet sent is
counted only within the time asked for, a release apart from a cancel. The packed
model starts the robot at its wait node.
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
            artifact = drill.RobotHost(None, "id").package("2.0")
        with zipfile.ZipFile(io.BytesIO(artifact)) as z:
            manifest = json.loads(z.read("probe-manifest.json"))
            self.assertIn(b"start = { x = 3.0, y = 23.0 }", z.read("robot.toml"))
            self.assertIn(manifest["executable"], z.namelist())
            self.assertIn(manifest["args"][0], z.namelist())


if __name__ == "__main__":
    unittest.main()
