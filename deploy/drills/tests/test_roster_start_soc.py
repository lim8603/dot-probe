"""Checks that roster_start_soc.py gives each robot one charge from its band.

    python deploy/drills/tests/test_roster_start_soc.py
"""

import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("roster_start_soc", HERE.parent / "roster_start_soc.py")
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)

ROSTER = """# two robots
[[robots]]
id = "11111111-1111-1111-1111-111111111111"
model = "seed-conveyor-top.toml"
start = { x = 1.0, y = 2.0, theta = 0.0 }
start_soc = 0.1
body = { length_m = 1.0, width_m = 0.8 }

[[robots]]
id = "22222222-2222-2222-2222-222222222222"
start = { x = 3.0, y = 4.0, theta = 0.0 }
"""


class Bands(unittest.TestCase):
    def test_a_band_is_a_range_or_one_value(self):
        self.assertEqual(tool.parse_bands("0.5-0.9:60,0.3:40"), [(0.5, 0.9, 60.0), (0.3, 0.3, 40.0)])

    def test_bands_that_cannot_be_drawn_are_refused(self):
        for spec, why in [
            ("0.5:60,0.3:30", "add up to 90"),
            ("0.9-0.5:100", "low before high"),
            ("1.2:100", "0 to 1"),
            ("0.5", "charge:percent"),
            ("0.5:100,0.3:0", "above 0"),
        ]:
            with self.assertRaises(ValueError, msg=spec) as refused:
                tool.parse_bands(spec)
            self.assertIn(why, str(refused.exception))

    def test_counts_add_up_to_every_robot(self):
        bands = tool.parse_bands("0.9:33.3,0.6:33.3,0.3:33.4")
        for robots in (1, 2, 3, 7, 200):
            self.assertEqual(sum(tool.counts(bands, robots)), robots)
        self.assertEqual(tool.counts(tool.parse_bands("0.9:40,0.6:35,0.3:25"), 200), [80, 70, 50])

    def test_each_band_gets_its_share_drawn_inside_it_and_the_seed_repeats(self):
        bands = tool.parse_bands("0.8-0.95:40,0.5-0.8:40,0.32-0.5:20")
        socs = tool.charges(bands, 200, seed=7)
        self.assertEqual(len(socs), 200)
        self.assertEqual(sum(1 for s in socs if s >= 0.8), 80)
        self.assertEqual(sum(1 for s in socs if 0.5 <= s < 0.8), 80)
        self.assertEqual(sum(1 for s in socs if 0.32 <= s < 0.5), 40)
        self.assertEqual(socs, tool.charges(bands, 200, seed=7))
        self.assertNotEqual(socs, sorted(socs, reverse=True), "shuffled, not by band")


class Copy(unittest.TestCase):
    def test_each_robot_gets_one_charge_under_its_id_and_the_rest_stays(self):
        out = tool.with_start_soc(ROSTER, [0.75, 0.4])
        self.assertEqual(out.count("start_soc"), 2, "the earlier 0.1 is dropped")
        lines = out.splitlines()
        first = lines.index('id = "11111111-1111-1111-1111-111111111111"')
        second = lines.index('id = "22222222-2222-2222-2222-222222222222"')
        self.assertEqual(lines[first + 1], "start_soc = 0.75")
        self.assertEqual(lines[second + 1], "start_soc = 0.4")
        for kept in ('model = "seed-conveyor-top.toml"', "body = { length_m = 1.0, width_m = 0.8 }",
                     "start = { x = 3.0, y = 4.0, theta = 0.0 }", "# two robots"):
            self.assertIn(kept, lines)

    def test_a_last_id_without_a_newline_still_gets_its_own_line(self):
        out = tool.with_start_soc('[[robots]]\nid = "11111111-1111-1111-1111-111111111111"', [0.5])
        self.assertTrue(out.endswith('"\nstart_soc = 0.5\n'), out)


if __name__ == "__main__":
    unittest.main()
