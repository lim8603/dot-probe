"""Checks the verdicts of vda_charge_report.py on made-up records.

    python deploy/drills/tests/test_vda_charge_report.py
"""

import json
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import charge_frames  # noqa: E402
import vda_charge_report as tool  # noqa: E402


def state(at: float, soc: float | None, charging=False, driving=False, told=()) -> str:
    power = {"charging": charging} | ({} if soc is None else {"stateOfCharge": soc})
    return json.dumps({"at": int(at * 1000), "robot": "V-1", "way": "out", "topic": "state", "message": {
        "powerSupply": power, "driving": driving, "actionStates": [],
        "instantActionStates": [{"actionId": i, "actionType": t, "actionStatus": "FINISHED"} for i, t in told]}})


def frame(at: float, status: str, robot_id: str | None = "id-1") -> str:
    return json.dumps({"wall_time_ms": int(at * 1000), "robots": [{"robot_id": "id-1", "serial_number": "V-1"}],
                       "chargers": [{"charger_id": "C", "robot_id": robot_id, "status": status}]})


OLD, STOP = ("c0", "cancelOrder"), ("s1", "stopCharging")
RECORD = [state(0, 30, driving=True, told=[OLD]), state(10, 30, charging=True, told=[OLD]),
          state(60, 91, charging=True, told=[OLD]), state(61, 91, told=[OLD, STOP]),
          state(70, 91, driving=True, told=[OLD, STOP])]
END = frame(99, "Available", None)
FRAMES = [frame(5, "Reserved"), frame(9, "Charging"), frame(60, "Charging"), frame(62, "Available", None), END]


def verdict(record=RECORD, frames=FRAMES, target=90, killed=None):
    return tool.report(tool.charges(record), tool.stations(frames), target, killed)


class Charges(unittest.TestCase):
    def test_a_charge_to_the_target_that_the_fleet_ends_passes(self):
        self.assertEqual(verdict(), ("V-1: 51 s: PASS", True))

    def test_a_record_silent_while_only_the_charge_rose_is_read_at_its_end(self):
        self.assertEqual(verdict([*RECORD[:2], *RECORD[3:]]), ("V-1: 51 s: PASS", True))

    def test_each_thing_missing_is_named(self):
        cases = {
            "no station of the fleet's": {"frames": [frame(5, "Reserved"), END]},
            "did not rise": {"record": [RECORD[1], state(61, 30, told=[OLD, STOP]),
                                         state(70, 30, driving=True, told=[OLD, STOP])]},
            "short of 95 %": {"target": 95},
            "by the fleet's word": {"record": [*RECORD[:3], state(61, 91, told=[OLD]),
                                               state(70, 91, driving=True, told=[OLD])]},
            "still charging": {"frames": [*FRAMES[:3], END]},
            "how full it is": {"record": [state(10, None, charging=True), state(61, None, told=[STOP])]},
        }
        for said, given in cases.items():
            text, well = verdict(**given)
            self.assertIn(said, text)
            self.assertFalse(well, said)
            self.assertNotIn(";", text, said)

    def test_a_charge_over_the_fleets_restart_is_asked_for(self):
        text, well = verdict(killed=30_000)
        self.assertIn("the fleet restarted meanwhile: PASS", text)
        self.assertTrue(well)
        text, well = verdict(killed=65_000)
        self.assertIn("no charge was under way", text)
        self.assertFalse(well)

    def test_the_frames_are_written_with_what_is_read_of_them(self):
        whole = [json.loads(line) | {"alarms": [], "zones": []} for line in FRAMES]
        written = [json.dumps(charge_frames.kept(f)) for f in whole]
        self.assertEqual(tool.stations(written), tool.stations(FRAMES))
        self.assertIsNone(charge_frames.kept({"kind": "OrderStatus"}))

    def test_a_charge_the_frames_do_not_cover_is_not_judged(self):
        for frames in (FRAMES[2:], FRAMES[:3], []):
            text, well = verdict(frames=frames)
            self.assertIn("the frames do not cover it", text)
            self.assertFalse(well)

    def test_a_run_with_no_charge_that_ended_does_not_pass(self):
        self.assertFalse(verdict(record=RECORD[:2])[1])
        self.assertFalse(verdict(record=[])[1])


if __name__ == "__main__":
    unittest.main()
