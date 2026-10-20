"""Regression tests for the anchor check in comment_skill_gate.py.

Run with `python .claude/hooks/test_comment_skill_gate.py` from the repository root.
"""

import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from comment_skill_gate import stolen_lines  # noqa: E402

RUST = """/// Attaches a device.
#[cfg(feature = "virtual")]
#[allow(clippy::cast_possible_truncation)]
fn attach_device() {
    let mut count = 0;
    *count += 1;
}
"""

TS = """/**
 * Builds the frame.
 */
@Injectable()
export function frame() {}
"""


def written(text, suffix):
    handle, path = tempfile.mkstemp(suffix=suffix)
    with os.fdopen(handle, "w", encoding="utf-8", newline="") as f:
        f.write(text)
    return path


class AnchorUnderAttributes(unittest.TestCase):
    def setUp(self):
        self.rs = written(RUST, ".rs")
        self.ts = written(TS, ".ts")
        self.crlf = written(RUST.replace("\n", "\r\n"), ".rs")

    def tearDown(self):
        for path in (self.rs, self.ts, self.crlf):
            os.remove(path)

    def test_code_put_in_front_of_an_item_takes_its_attributes_and_doc(self):
        old = "fn attach_device() {"
        new = "fn helper() {}\n\n" + old
        for path in (self.rs, self.crlf):
            self.assertEqual(
                stolen_lines(path, old, new),
                [
                    "/// Attaches a device.",
                    '#[cfg(feature = "virtual")]',
                    "#[allow(clippy::cast_possible_truncation)]",
                ],
                path,
            )

    def test_a_typescript_doc_block_and_decorator_go_too(self):
        old = "export function frame() {}"
        new = "export const X = 1;\n" + old
        self.assertEqual(
            stolen_lines(self.ts, old, new),
            ["/**", "* Builds the frame.", "*/", "@Injectable()"],
        )

    def test_an_anchor_taken_from_its_first_attribute_loses_nothing(self):
        old = "/// Attaches a device.\n"
        self.assertEqual(stolen_lines(self.rs, old, "fn helper() {}\n\n" + old), [])

    def test_more_attributes_in_front_are_meant_for_the_anchor(self):
        old = "fn attach_device() {"
        self.assertEqual(stolen_lines(self.rs, old, "#[must_use]\n" + old), [])

    def test_code_after_the_anchor_or_a_replacement_is_not_an_insertion_in_front(self):
        old = "fn attach_device() {"
        self.assertEqual(stolen_lines(self.rs, old, old + "\n    helper();"), [])
        self.assertEqual(stolen_lines(self.rs, old, "fn attach() {"), [])

    def test_a_rust_line_that_starts_with_a_star_is_code(self):
        old = "    let x = 1;\n"
        source = written("fn f() {\n    *count += 1;\n" + old + "}\n", ".rs")
        try:
            self.assertEqual(stolen_lines(source, old, "    g();\n" + old), [])
        finally:
            os.remove(source)


if __name__ == "__main__":
    unittest.main()
