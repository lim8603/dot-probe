"""Checks that signal_field.py draws a field robot-sim reads, from a seed's layout.

    python deploy/drills/tests/test_signal_field.py
"""

import importlib.util
import json
import math
import pathlib
import shutil
import tempfile
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("signal_field", HERE.parent / "signal_field.py")
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)

# What robot-sim's signal file takes: its top-level keys and each table's.
FIELD_KEYS = {"path_loss_exponent", "noise_floor_dbm", "drop_below_dbm", "jitter_db", "ap", "shadow"}
AP_KEYS = {"x", "y", "tx_dbm", "medium", "attach_id", "band"}
SHADOW_KEYS = {"min_x", "min_y", "max_x", "max_y", "loss_db"}


def seed(directory: pathlib.Path) -> pathlib.Path:
    """A seed of a 100 x 60 m floor: nodes every 5 m, one machine turned a quarter
    turn with a port node beside it, and one charger."""
    nodes = [{"id": f"n{x}-{y}", "position": {"x": float(x), "y": float(y), "theta": 0.0}}
             for x in range(0, 101, 5) for y in range(0, 61, 5)]
    nodes.append({"id": "OVN-P1", "position": {"x": 50.0, "y": 36.0, "theta": 0.0}})
    overlay = {
        "nodes": nodes,
        "links": [],
        "zones": [],
        "equipments": [
            {"id": "OVN", "equipment_id": "e1", "pose": {"x": 50.0, "y": 30.0, "theta": math.pi / 2}},
            {"id": "CHG", "equipment_id": "e2", "pose": {"x": 10.0, "y": 10.0, "theta": 0.0}},
        ],
        "ports": [{"id": "OVN-P1", "node_id": "OVN-P1", "equip_id": "OVN", "equipment_port_id": "P1",
                   "contact_offset": {"x": 0, "y": 0, "z": 0}}],
    }
    bundle = {
        "equipment_types": [
            {"name": "oven", "body": {"width_mm": 10000, "depth_mm": 4000, "kind": "Workstation"}},
            {"name": "charger", "body": {"width_mm": 1000, "depth_mm": 1000, "kind": "Charger"}},
        ],
        "equipment": [
            {"name": "OVN", "placement": "OVN", "equipment_type": "oven"},
            {"name": "CHG", "placement": "CHG", "equipment_type": "charger"},
        ],
    }
    (directory / "overlay.json").write_text(json.dumps(overlay), encoding="utf-8")
    (directory / "bundle.json").write_text(json.dumps(bundle), encoding="utf-8")
    return directory


class Field(unittest.TestCase):
    def setUp(self):
        self.dir = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir, ignore_errors=True)
        self.seed = seed(self.dir)

    def draw(self, *extra):
        out = self.dir / "signal.toml"
        report = tool.main([str(self.seed), "--out", str(out), "--dead", "2", "--dead-size", "10", *extra])
        return tomllib.loads(out.read_text(encoding="utf-8")), report, out

    def test_the_file_is_in_robot_sims_shape_and_says_it_is_assumed(self):
        field, _, out = self.draw()
        self.assertTrue(out.read_text(encoding="utf-8").startswith("# Assumed values, not a site survey"))
        self.assertEqual(set(field), FIELD_KEYS)
        for ap in field["ap"]:
            self.assertEqual(set(ap), AP_KEYS)
        for shadow in field["shadow"]:
            self.assertEqual(set(shadow), SHADOW_KEYS)
            self.assertLess(shadow["min_x"], shadow["max_x"])

    def test_access_points_cover_the_floor_evenly_and_neighbours_differ_in_channel(self):
        field, _, _ = self.draw("--spacing", "40")
        xs = sorted({ap["x"] for ap in field["ap"]})
        ys = sorted({ap["y"] for ap in field["ap"]})
        self.assertEqual((len(xs), len(ys)), (3, 2), "100 x 60 m at 40 m")
        self.assertAlmostEqual(xs[0] + xs[-1], 100.0, msg="centred on the floor")
        self.assertAlmostEqual(xs[1] - xs[0], 40.0)
        by_place = {(ap["x"], ap["y"]): ap["band"] for ap in field["ap"]}
        self.assertNotEqual(by_place[(xs[0], ys[0])], by_place[(xs[1], ys[0])])
        self.assertNotEqual(by_place[(xs[0], ys[0])], by_place[(xs[0], ys[1])])
        self.assertEqual(len({ap["attach_id"] for ap in field["ap"]}), len(field["ap"]))

    def test_a_machine_turned_a_quarter_shades_its_footprint_turned(self):
        field, _, _ = self.draw("--equipment-margin", "1")
        oven = field["shadow"][0]
        # 10 m wide, 4 m deep, turned: 4 m along x and 10 m along y, 1 m round.
        self.assertAlmostEqual(oven["max_x"] - oven["min_x"], 6.0)
        self.assertAlmostEqual(oven["max_y"] - oven["min_y"], 12.0)
        self.assertEqual(oven["loss_db"], 8.0)

    def test_dead_spots_keep_off_ports_and_apart_and_follow_the_seed(self):
        field, report, _ = self.draw()
        spots = [s for s in field["shadow"] if s["loss_db"] == 35.0]
        self.assertEqual(len(spots), 2)
        centres = [((s["min_x"] + s["max_x"]) / 2, (s["min_y"] + s["max_y"]) / 2) for s in spots]
        self.assertNotIn((50.0, 36.0), centres, "no dead spot on a port node")
        self.assertGreaterEqual(math.dist(*centres), 30.0, "three sizes apart")
        again, _, _ = self.draw()
        self.assertEqual(again, field, "the same seed draws the same field")
        other, _, _ = self.draw("--seed", "2")
        self.assertNotEqual(other["shadow"][-2:], field["shadow"][-2:])
        self.assertGreater(report["faded"], 0, "the dead spots fade nodes out")
        self.assertEqual(report["faded_outside_spots"], 0)

    def test_points_too_far_apart_leave_nodes_faded_away_from_the_spots(self):
        _, report, _ = self.draw("--spacing", "400", "--tx", "-50")
        self.assertGreater(report["faded_outside_spots"], 0)


if __name__ == "__main__":
    unittest.main()
