"""Regression tests for the check-before-commit guard in git_guard.py.

Run with `python .claude/hooks/test_git_guard.py` from the repository root.
"""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from git_guard import unguarded_check_before_commit  # noqa: E402


class CheckBeforeCommit(unittest.TestCase):
    def test_a_check_joined_by_and_commits_only_when_it_passes(self):
        self.assertIsNone(unguarded_check_before_commit("cargo test && git commit -m x"))

    def test_a_semicolon_or_or_lets_a_failed_check_commit(self):
        for cmd in ("cargo test; git commit -m x", "cargo test || git commit -m x"):
            self.assertEqual(unguarded_check_before_commit(cmd), "cargo test", cmd)

    def test_a_pipe_hides_the_check_whatever_pipefail_says(self):
        # Each Bash call starts a fresh shell, and the word alone proves nothing:
        # it may switch pipefail off, sit in an echo, or sit in the message.
        for cmd in (
            "cargo test | tee out && git commit -m x",
            "set -o pipefail; cargo test | tee out && git commit -m x",
            "set +o pipefail; cargo test | tee out && git commit -m x",
            "echo pipefail; cargo test | tee out && git commit -m x",
            'cargo test | tee out && git commit -m "pipefail note"',
        ):
            self.assertEqual(unguarded_check_before_commit(cmd), "cargo test", cmd)

    def test_a_commit_message_naming_a_check_is_not_a_check(self):
        self.assertIsNone(unguarded_check_before_commit('git commit -m "cargo test; fix"'))


if __name__ == "__main__":
    unittest.main()
