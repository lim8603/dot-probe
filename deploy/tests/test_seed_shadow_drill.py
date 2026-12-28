"""Checks that the seed's -ShadowDrill switch is opt-in, offline.

    python deploy/tests/test_seed_shadow_drill.py

Drawn without the switch, the seed must draw the layout it drew before the switch
was added: everything the switch draws sits in one `if ($ShadowDrill)` block that
only adds to the nodes and links, and no node it names is drawn or driven to
anywhere else, by the seed or by another drill.
"""

import pathlib
import re
import unittest

DEPLOY = pathlib.Path(__file__).resolve().parents[1]
SEED = (DEPLOY / "seed-protocol-port.ps1").read_text(encoding="utf-8")
OPENER = "if ($ShadowDrill) {"


def split_block(text: str) -> tuple[str, str]:
    """The switch's block (its body) and the script without it."""
    start = text.index(OPENER)
    depth, i = 0, start + len(OPENER) - 1
    while True:
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        if depth == 0:
            return text[start + len(OPENER):i], text[:start] + text[i + 1:]
        i += 1


def code_lines(text: str) -> list[str]:
    """The lines of `text` that are not comments, their comments cut off."""
    lines = (line.split("#", 1)[0].strip() for line in text.splitlines())
    return [line for line in lines if line]


BLOCK, REST = split_block(SEED)
NODES = sorted(set(re.findall(r'& \$point "(\w+)"', BLOCK)))


class ShadowDrillTest(unittest.TestCase):
    def test_the_switch_opens_one_block(self):
        self.assertEqual(SEED.count(OPENER), 1)
        self.assertEqual(NODES, ["SD0", "SDA0", "SDA1", "SDB0", "SDB1"])

    def test_the_block_only_adds_nodes_and_links(self):
        for line in code_lines(BLOCK):
            with self.subTest(line=line):
                self.assertRegex(line, r"^(\$point = |\$nodes \+= @\(|\(& \$point |\)$|\$links \+= )")

    def test_nothing_outside_the_block_reads_the_switch_or_its_nodes(self):
        outside = [line for line in code_lines(REST)
                   if "ShadowDrill" in line or any(f'"{node}"' in line for node in NODES)]
        self.assertEqual(outside, ["[switch]$ShadowDrill,"])

    def test_no_other_drill_names_its_nodes(self):
        for path in sorted((DEPLOY / "drills").glob("*.py")):
            if path.name == "handover_drill.py":
                continue
            with self.subTest(drill=path.name):
                text = path.read_text(encoding="utf-8")
                self.assertEqual([n for n in NODES if f'"{n}"' in text], [])


if __name__ == "__main__":
    unittest.main()
