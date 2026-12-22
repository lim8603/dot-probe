"""Checks how the run manifest reads the running stack, offline.

    python deploy/drills/tests/test_run_manifest.py

The manifest is read off the stack's command lines and the roster robot-sim
was started with; a path it misreads records a run that did not happen.
"""

import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import run_manifest as rm  # noqa: E402

SIM = (r'"D:\GitHub\lim8603\dot-probe-pulse\target\debug\robot-sim-serve.exe" --roster '
       r'D:\GitHub\lim8603\dot-probe-pulse\storages\local-stack\robot-sim-roster.toml --signal '
       r'"D:\Git Hub\dot-probe-pulse\deploy\robot-sim\signal-dev.toml"')
FLEET = r'"D:\GitHub\lim8603\dot-probe-pulse\target\release\fleet-serve.exe"'
ROSTER = """data_dir = 'robot-sim-data'

[[robots]]
id = '11111111-1111-1111-1111-111111111111'
model = "D:\\\\GitHub\\\\dot-probe-pulse\\\\deploy\\\\robot-sim\\\\dev-amr-charge.toml"
start = { x = 14.0, y = 30.0 }

[[robots]]
id = '22222222-2222-2222-2222-222222222222'
model = "D:\\\\GitHub\\\\dot-probe-pulse\\\\deploy\\\\robot-sim\\\\dev-amr-charge-hang.toml"

[[robots]]
id = '33333333-3333-3333-3333-333333333333'
model = "D:\\\\GitHub\\\\dot-probe-pulse\\\\deploy\\\\robot-sim\\\\dev-amr-charge.toml"
"""


class ReadsTheStack(unittest.TestCase):
    def test_the_build_is_the_profile_folder_the_binary_runs_from(self):
        self.assertEqual(rm.build_kind(SIM), "debug")
        self.assertEqual(rm.build_kind(FLEET), "release")
        self.assertEqual(rm.build_kind("powershell.exe -File x.ps1"), "unknown")

    def test_the_signal_is_robot_sims_signal_argument(self):
        self.assertEqual(rm.signal_arg(SIM), "D:/Git Hub/dot-probe-pulse/deploy/robot-sim/signal-dev.toml")
        self.assertIsNone(rm.signal_arg(FLEET))

    def test_each_model_the_roster_names_once_in_order(self):
        self.assertEqual(rm.roster_models(ROSTER), [
            "D:\\GitHub\\dot-probe-pulse\\deploy\\robot-sim\\dev-amr-charge.toml",
            "D:\\GitHub\\dot-probe-pulse\\deploy\\robot-sim\\dev-amr-charge-hang.toml",
        ])


class Assembles(unittest.TestCase):
    def test_a_manifest_names_what_the_run_ran_on(self):
        policy = {"solution": "s1", "policy": {"traffic": {}}, "ignored": []}
        out = rm.manifest(policy, {"id": "s1", "world_pack_hash": "abc"},
                          {"fleet": FLEET, "robot-sim": SIM}, ROSTER, "r0",
                          lambda path: f"sha:{pathlib.PureWindowsPath(path).name}", "c0ffee", [" M deploy/x.py"])
        self.assertEqual(out["policy"], policy)
        self.assertEqual(out["builds"], {"fleet": "release", "robot-sim": "debug"})
        self.assertEqual(out["commit"], {"head": "c0ffee", "dirty": True, "changes": [" M deploy/x.py"]})
        self.assertEqual(sorted(out["simulation"]["models"].values()),
                         ["sha:dev-amr-charge-hang.toml", "sha:dev-amr-charge.toml"])
        self.assertEqual(out["simulation"]["signal"],
                         {"D:/Git Hub/dot-probe-pulse/deploy/robot-sim/signal-dev.toml": "sha:signal-dev.toml"})
        self.assertEqual(out["simulation"]["roster"], "r0")

    def test_no_signal_and_a_clean_tree(self):
        out = rm.manifest({"solution": "s1"}, None, {"fleet": FLEET, "robot-sim": FLEET}, "", None,
                          lambda path: "x", "c0ffee", [])
        self.assertIsNone(out["simulation"]["signal"])
        self.assertFalse(out["commit"]["dirty"])
        self.assertEqual(out["simulation"]["models"], {})


if __name__ == "__main__":
    unittest.main()
