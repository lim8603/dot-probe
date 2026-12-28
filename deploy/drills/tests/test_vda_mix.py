"""Checks what vda_mix.py makes of a seed and of its roster.

    python deploy/drills/tests/test_vda_mix.py
"""

import importlib.util
import json
import pathlib
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("vda_mix", HERE.parent / "vda_mix.py")
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)

MAP = "f2f66445-5e6e-460c-959b-c5b8edfbb56f"
LIFT, TOP = "5eed0000-0000-4000-9000-000000000000", "5eed0000-0000-4000-9000-000000000001"


def seed(lifts: int = 6, tops: int = 3) -> tuple[dict, dict]:
    def model(name, stand_in):
        return {"name": name, "stand_in": stand_in, "payloads": ["roll"],
                "body": {"name": name, "capabilities": ["conduit", "navigation", "pio_ir"]}}

    def robot(serial, model):
        return {"serial": serial, "model": model, "sim_model": "seed.toml", "node": "W", "pose": [0, 0, 0]}

    bundle = {"overlay": "overlay.json", "robot_models": [model("lift", LIFT), model("top", TOP)],
              "robots": [robot(f"RL-{i}", "lift") for i in range(lifts)]
              + [robot(f"CT-{i}", "top") for i in range(tops)]}
    overlay = {"nodes": [{"id": "a", "wait_models": [LIFT]}, {"id": "b"}],
               "zones": [{"id": "z", "wait_models": [LIFT, TOP]}]}
    return bundle, overlay


ROSTER = """# The seed's robots.

# RL-1 at W-1
[[robots]]
id = "11111111-1111-1111-1111-111111111111"
start_soc = 0.871
model = "seed-roll-lift.toml"
start = { x = 1.5, y = 2.0, theta = -1.5707963267948966 }
body = { length_m = 1.4, width_m = 2.0 }

# V-RL-2 at W-2
[[robots]]
id = "22222222-2222-2222-2222-222222222222"
start_soc = 0.433
start = { x = 3.5, y = 2.0, theta = 0.0 }
body = { length_m = 1.4, width_m = 2.0 }

# V-RL-3 at W-3
[[robots]]
id = "33333333-3333-3333-3333-333333333333"
start = { x = 5.5, y = 2.0, theta = 0.0 }
"""


class Bundle(unittest.TestCase):
    def test_robots_are_taken_in_proportion_to_their_models(self):
        self.assertEqual(tool.shares({"a": 30, "b": 32, "c": 16, "d": 22}, 20), {"a": 6, "b": 7, "c": 3, "d": 4})
        self.assertEqual(sum(tool.shares({"a": 1, "b": 1, "c": 1}, 2).values()), 2)
        for wrong in (0, 4):
            with self.assertRaises(ValueError):
                tool.shares({"a": 3}, wrong)

    def test_a_turned_robot_is_a_new_one_of_a_twin_model_at_the_same_place(self):
        bundle, overlay = seed()
        before = json.loads(json.dumps(bundle))
        taken = tool.mixed(bundle, overlay, 3, seed=1)
        self.assertEqual(len(taken), 3)
        turned = [r for r in bundle["robots"] if r["serial"].startswith("V-")]
        self.assertEqual(sorted(r["serial"] for r in turned), sorted("V-" + s for s in taken))
        self.assertEqual({r["model"] for r in turned}, {"lift_vda5050", "top_vda5050"})
        self.assertTrue(all("sim_model" not in r and r["node"] == "W" for r in turned))
        self.assertEqual(len(bundle["robots"]), len(before["robots"]))
        models = {m["name"]: m for m in bundle["robot_models"]}
        self.assertEqual(models["lift"], before["robot_models"][0])
        twin = models["lift_vda5050"]
        self.assertEqual(twin["body"]["name"], "lift_vda5050")
        self.assertEqual(twin["body"]["capabilities"], ["navigation", "vda5050"], "no signal module either")
        self.assertEqual(twin["payloads"], ["roll"])

        both = {twin["stand_in"], models["top_vda5050"]["stand_in"]}
        self.assertEqual(len(both | {LIFT, TOP}), 4)
        self.assertEqual(overlay["nodes"][0]["wait_models"], [LIFT, twin["stand_in"]])
        self.assertNotIn("wait_models", overlay["nodes"][1])
        self.assertEqual(set(overlay["zones"][0]["wait_models"]), both | {LIFT, TOP})

    def test_the_same_seed_takes_the_same_robots(self):
        runs = [tool.mixed(*seed(), 4, seed=s) for s in (1, 1, 2)]
        self.assertEqual(runs[0], runs[1])
        self.assertNotEqual(runs[0], runs[2])

    def test_a_charger_opened_is_a_unit_of_a_type_of_its_own_that_asks_for_no_signal(self):
        def unit(name, kind):
            return {"name": name, "equipment_type": kind, "ports": [{"id": "C1", "protocol": {"template": "charger", "medium": "IR"}}]}

        def kind(name, what):
            return {"name": name, "body": {"name": name, "kind": what}}

        bundle = {"equipment": [unit("CHG-1", "chg"), unit("CHG-2", "chg"), unit("CHG-3", "chg"), unit("CTR-1", "ctr")],
                  "equipment_types": [kind("chg", "Charger"), kind("ctr", "Station")]}
        tool.open_chargers(bundle, ["CHG-1", "CHG-3"])
        self.assertEqual([u["equipment_type"] for u in bundle["equipment"]], ["chg-open", "chg", "chg-open", "ctr"])
        self.assertEqual([u["ports"][0]["protocol"]["medium"] for u in bundle["equipment"]], ["NONE", "IR", "NONE", "IR"])
        self.assertEqual([t["name"] for t in bundle["equipment_types"]], ["chg", "ctr", "chg-open"])
        self.assertEqual(bundle["equipment_types"][2]["body"], {"name": "chg-open", "kind": "Charger"})
        tool.open_chargers(bundle, ["CHG-2"], switched=True)
        self.assertEqual((bundle["equipment"][1]["equipment_type"], bundle["equipment"][1]["ports"][0]["protocol"]),
                         ("chg-switched", None))
        for wrong in ("CTR-1", "CHG-9"):
            with self.assertRaisesRegex(ValueError, wrong):
                tool.open_chargers(bundle, [wrong])

    def test_a_charger_that_takes_a_model_takes_its_vda_robots_too(self):
        bundle, overlay = seed()
        chargers = {"name": "chg", "body": {"kind": "Charger", "spec": {"charge_models": [LIFT]}}}
        bundle["equipment_types"] = [chargers, {"name": "ctr", "body": {"kind": "Station"}}]
        tool.mixed(bundle, overlay, 9, seed=1)
        twin = next(m["stand_in"] for m in bundle["robot_models"] if m["name"] == "lift_vda5050")
        self.assertEqual(chargers["body"]["spec"]["charge_models"], [LIFT, twin])

    def test_a_model_left_without_robots_is_dropped(self):
        bundle, overlay = seed()
        tool.mixed(bundle, overlay, 9, seed=1)
        self.assertEqual([m["name"] for m in bundle["robot_models"]], ["lift_vda5050", "top_vda5050"])
        with self.assertRaisesRegex(ValueError, "already"):
            tool.mixed(bundle, overlay, 1, seed=1)


class Rosters(unittest.TestCase):
    def test_each_robot_goes_to_the_program_that_runs_it(self):
        sim, vda, ids = tool.split(ROSTER, MAP, "127.0.0.1:1883", ["plain", "refusing"], None)
        self.assertEqual(sim, ROSTER[:ROSTER.index("# V-RL-2")])
        self.assertEqual(ids, ["22222222-2222-2222-2222-222222222222", "33333333-3333-3333-3333-333333333333"])
        read = tomllib.loads(vda)
        self.assertEqual(read["fleet"], {"broker": "127.0.0.1:1883"})
        first, second = read["robots"]
        self.assertEqual(first, {
            "id": ids[0], "serial_number": "V-RL-2", "start_charge": 43.3,
            "start": {"x": 3.5, "y": 2.0, "theta": 0.0, "map": MAP},
            "maps": [{"id": MAP, "version": "1"}]})
        self.assertEqual(second["refuses"], {"startPause": 1, "stopPause": 1, "cancelOrder": 1})

    def test_over_tls_each_robot_has_its_own_certificate(self):
        _, vda, _ = tool.split(ROSTER, MAP, "b:1", ["plain"], pathlib.Path("/site/certs"))
        read = tomllib.loads(vda)
        self.assertTrue(read["fleet"]["ca"].endswith("site/certs/ca.crt"))
        self.assertTrue(read["robots"][0]["key"].endswith("robot-22222222222222222222222222222222.key"))

    def test_every_behaviour_is_toml_and_named_ones_are_dealt_in_turn(self):
        for name in tool.dealt("all"):
            tomllib.loads(tool.BEHAVIOURS[name])
        self.assertEqual(tool.dealt("none"), ["plain"])
        self.assertEqual(tool.dealt("panel,plain"), ["panel", "plain"])
        with self.assertRaisesRegex(ValueError, "no behaviour dance"):
            tool.dealt("dance")

    def test_a_person_drives_a_robot_back_to_where_its_roster_starts_it(self):
        _, vda, _ = tool.split(ROSTER, MAP, "b:1", ["driven_manual", "driven_intervened"], None)
        first, second = tomllib.loads(vda)["robots"]
        self.assertEqual(first["person"]["drives_to"], [{"x": 3.5, "y": 2.0, "theta": 0.0}])
        self.assertEqual((first["person"]["mode"], second["person"]["mode"]), ("MANUAL", "INTERVENED"))

    def test_somebody_ends_a_pause_where_no_behaviour_has_anybody(self):
        _, vda, _ = tool.split(ROSTER, MAP, "b:1", ["plain"], None, 120)
        self.assertEqual(tomllib.loads(vda)["robots"][0]["panel"], {"resumes_after_s": 120.0})
        _, vda, _ = tool.split(ROSTER, MAP, "b:1", ["stubborn_panel"], None, 120)
        self.assertEqual(tomllib.loads(vda)["robots"][0]["panel"]["resumes_after_s"], 20.0)
        _, vda, _ = tool.split(ROSTER, MAP, "b:1", ["plain"], None)
        self.assertNotIn("panel", tomllib.loads(vda)["robots"][0])

    def test_the_first_robots_start_at_the_charges_given(self):
        _, vda, _ = tool.split(ROSTER, MAP, "b:1", ["plain"], None, None, (28.0,), ("drain_per_metre = 0.015",))
        first, *rest = tomllib.loads(vda)["robots"]
        self.assertEqual((first["start_charge"], first["drain_per_metre"]), (28.0, 0.015))
        _, plain, _ = tool.split(ROSTER, MAP, "b:1", ["plain"], None)
        self.assertEqual([r.get("start_charge") for r in rest],
                         [r.get("start_charge") for r in tomllib.loads(plain)["robots"][1:]])

    def test_a_roster_with_nothing_to_split_is_refused(self):
        with self.assertRaisesRegex(ValueError, "nothing to mix"):
            tool.split(ROSTER[:ROSTER.index("# V-RL-2")], MAP, "b:1", ["plain"], None)
        with self.assertRaisesRegex(ValueError, "serial"):
            tool.entries('[[robots]]\nid = "x"\n')


if __name__ == "__main__":
    unittest.main()
