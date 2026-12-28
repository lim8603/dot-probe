"""Checks that seed_reference.py leaves the payloads and robot models other seeds
share as they are, adding only this seed's payloads to a model's slots.

    python deploy/tests/test_seed_reference.py
"""

import contextlib
import importlib.util
import io
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("seed_reference", HERE.parent / "seed_reference.py")
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)


class FakeApi:
    """Rows by path and name, and every write sent."""

    def __init__(self, rows: dict):
        self.rows = rows
        self.writes = []

    def find(self, path, field, value):
        return next((r for r in self.rows.get(path, []) if r.get(field) == value), None)

    def ensure(self, path, field, value, body):
        found = self.find(path, field, value)
        if found:
            return found
        made = {"id": f"{path}-{value}", field: value, **body}
        self.rows.setdefault(path, []).append(made)
        self.writes.append(("POST", path, body))
        return made

    def call(self, method, path, body=None):
        if method == "GET":
            kind, row_id = path.rsplit("/", 1)
            return next(r for r in self.rows[kind] if r["id"] == row_id)
        self.writes.append((method, path, body))
        kind, row_id = path.rsplit("/", 1)
        row = next(r for r in self.rows[kind] if r["id"] == row_id)
        row.update(body)
        return row


def model(payload_ids, speed=1.5):
    return {"max_speed_mps": speed, "payload_slots": {"cells": [{"slot": 0,
                                                                 "payload_ids": payload_ids}]}}


def seed_with(speed=1.5, payloads=("glass",)):
    body = model([], speed)
    return {"robot_models": [{"name": "roll_lift", "body": body, "payloads": list(payloads)}],
            "robots": [{"serial": "RL-001", "model": "roll_lift"}]}


def quiet(fn, *args, **kwargs):
    with contextlib.redirect_stdout(io.StringIO()):
        return fn(*args, **kwargs)


class SharedPayloads(unittest.TestCase):
    def api(self):
        return FakeApi({"/payloads": [{"id": "p1", "name": "glass", "weight_kg": 10}]})

    def test_a_payload_another_seed_holds_otherwise_stops_the_load(self):
        api = self.api()
        seed = {"payloads": [{"name": "glass", "body": {"name": "glass", "weight_kg": 12}}]}
        with self.assertRaises(SystemExit) as stopped:
            quiet(tool.payloads, api, seed)
        self.assertIn("weight_kg", str(stopped.exception.code))
        self.assertEqual(api.writes, [])

    def test_asked_to_it_is_brought_to_the_seed(self):
        api = self.api()
        seed = {"payloads": [{"name": "glass", "body": {"name": "glass", "weight_kg": 12}}]}
        quiet(tool.payloads, api, seed, True)
        self.assertEqual(api.writes, [("PUT", "/payloads/p1",
                                       {"id": "p1", "name": "glass", "weight_kg": 12})])

    def test_brought_to_the_seed_it_keeps_what_the_bundle_does_not_name(self):
        api = FakeApi({"/payloads": [{"id": "p1", "name": "glass", "weight_kg": 10,
                                      "tag_ids": ["t1"], "drive_limits": {"max_mps": 0.8}}]})
        seed = {"payloads": [{"name": "glass", "body": {"name": "glass", "weight_kg": 12,
                                                        "drive_limits": {"max_accel": 0.3}}}]}
        quiet(tool.payloads, api, seed, True)
        put = api.writes[0][2]
        self.assertEqual(put["tag_ids"], ["t1"])
        self.assertEqual(put["drive_limits"], {"max_mps": 0.8, "max_accel": 0.3})

    def test_a_payload_within_float_noise_is_the_same(self):
        api = FakeApi({"/payloads": [{"id": "p1", "name": "glass", "weight_kg": 0.1 + 0.2}]})
        seed = {"payloads": [{"name": "glass", "body": {"name": "glass", "weight_kg": 0.3}}]}
        quiet(tool.payloads, api, seed)
        self.assertEqual(api.writes, [])


class SharedModels(unittest.TestCase):
    def api(self, held_ids, speed=1.5):
        return FakeApi({"/robot-models": [{"id": "m1", "name": "roll_lift",
                                           **model(held_ids, speed)}]})

    def test_a_model_takes_this_seeds_payloads_beside_the_others(self):
        api = self.api(["other"])
        updated = []
        quiet(tool.robots, api, seed_with(), {"glass": "p1"}, updated)
        puts = [w for w in api.writes if w[0] == "PUT"]
        self.assertEqual(len(puts), 1)
        self.assertEqual(puts[0][2]["payload_slots"]["cells"][0]["payload_ids"], ["other", "p1"])
        self.assertEqual(updated, ["roll_lift"])

    def test_adding_this_seeds_payloads_keeps_what_the_bundle_does_not_name(self):
        api = FakeApi({"/robot-models": [{"id": "m1", "name": "roll_lift", **model(["other"]),
                                          "body_mass_kg": 220, "turning_radius_mm": 800,
                                          "drive_profile": {"linear": {"kp": 2.0}}}]})
        quiet(tool.robots, api, seed_with(), {"glass": "p1"}, [])
        put = next(w for w in api.writes if w[0] == "PUT")[2]
        self.assertEqual(put["body_mass_kg"], 220)
        self.assertEqual(put["turning_radius_mm"], 800)
        self.assertEqual(put["drive_profile"], {"linear": {"kp": 2.0}})
        self.assertEqual(put["payload_slots"]["cells"][0]["payload_ids"], ["other", "p1"])

    def test_a_model_that_already_takes_them_is_left_alone(self):
        api = self.api(["other", "p1"])
        updated = []
        quiet(tool.robots, api, seed_with(), {"glass": "p1"}, updated)
        self.assertEqual([w for w in api.writes if w[0] == "PUT"], [])
        self.assertEqual(updated, [])

    def test_a_model_another_seed_holds_otherwise_stops_the_load(self):
        api = self.api(["other"], speed=1.2)
        with self.assertRaises(SystemExit) as stopped:
            quiet(tool.robots, api, seed_with(speed=1.5), {"glass": "p1"}, [])
        self.assertIn(".max_speed_mps", str(stopped.exception.code))
        self.assertEqual([w for w in api.writes if w[0] == "PUT"], [])

    def test_asked_to_it_is_brought_to_the_seed_keeping_the_others_payloads(self):
        api = self.api(["other"], speed=1.2)
        quiet(tool.robots, api, seed_with(speed=1.5), {"glass": "p1"}, [], True)
        put = next(w for w in api.writes if w[0] == "PUT")
        self.assertEqual(put[2]["max_speed_mps"], 1.5)
        self.assertEqual(put[2]["payload_slots"]["cells"][0]["payload_ids"], ["other", "p1"])


class ChargerTypes(unittest.TestCase):
    def test_the_lists_name_the_models_by_the_ids_solution_gave_them(self):
        seed = {"robot_models": [{"name": "lift", "stand_in": "s1", "id": "m1"}],
                "equipment_types": [{"name": "chg", "body": {"spec": {"charge_models": ["s1", "gone"]}}},
                                    {"name": "ctr", "body": {}}]}
        tool.swap_model_stand_ins({}, seed)
        self.assertEqual(seed["equipment_types"][0]["body"], {"spec": {"charge_models": ["m1"]}})
        self.assertEqual(seed["equipment_types"][1]["body"], {})

    def test_a_type_already_there_takes_this_seeds_models_beside_its_own(self):
        for held, after in (({"rated_power_kw": 7, "charge_models": ["m0"]}, ["m0", "m1"]),
                            ({"rated_power_kw": 7}, ["m1"])):
            row = {"id": "t1", "name": "chg", "kind": "Charger", "spec": held}
            api = FakeApi({"/equipment-types": [row]})
            quiet(tool.take_models, api, dict(row), {"spec": {"charge_models": ["m1"]}})
            self.assertEqual(api.writes[0][2]["spec"], {"rated_power_kw": 7, "charge_models": after})

    def test_a_type_that_takes_them_and_a_type_of_no_list_are_left_alone(self):
        row = {"id": "t1", "name": "chg", "spec": {"charge_models": ["m1", "m0"]}}
        api = FakeApi({"/equipment-types": [row]})
        quiet(tool.take_models, api, row, {"spec": {"charge_models": ["m1"]}})
        quiet(tool.take_models, api, row, {"kind": "Workstation"})
        self.assertEqual(api.writes, [])


if __name__ == "__main__":
    unittest.main()
