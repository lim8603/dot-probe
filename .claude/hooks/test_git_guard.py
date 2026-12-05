"""Regression tests for the check-before-commit guard in git_guard.py.

Run with `python .claude/hooks/test_git_guard.py` from the repository root.
"""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from git_guard import WASM_HASH, edited_requests, runs_prettier, stale_wasm, unguarded_check_before_commit  # noqa: E402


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


class RequestsWrittenOnce(unittest.TestCase):
    REQ = ".cowork/members/sage/requests/REQ-084_x.md"

    def test_a_changed_request_is_named_staged_or_not(self):
        for code in (" M", "M ", "MM", " D", "D "):
            self.assertEqual(edited_requests(f"{code} {self.REQ}\n"), [self.REQ], code)

    def test_a_renamed_request_is_named_by_its_old_path(self):
        self.assertEqual(edited_requests(f"R  {self.REQ} -> {self.REQ}.bak\n"), [self.REQ])

    def test_a_new_request_or_another_file_is_not(self):
        for line in (
            f"?? {self.REQ}",
            f"A  {self.REQ}",
            " M .cowork/members/sage/requests/README.md",
            " M .cowork/members/sage/reviews/review_2026-10-17_004.md",
        ):
            self.assertEqual(edited_requests(line + "\n"), [], line)


class WasmRebuiltWithItsKernel(unittest.TestCase):
    SRC = "core/probe-world/src/interference.rs"

    def test_a_kernel_source_staged_or_added_without_the_hash_is_named(self):
        self.assertEqual(stale_wasm([self.SRC], "git commit -m x"), [self.SRC])
        cmd = f"git add {self.SRC} && git commit -m x"
        self.assertEqual(stale_wasm([], cmd), [self.SRC])
        self.assertEqual(stale_wasm(["core/probe-math/Cargo.toml"], "git commit -m x"), ["core/probe-math/Cargo.toml"])

    def test_the_hash_with_it_or_another_crate_passes(self):
        cmd = f"git add {self.SRC} {WASM_HASH} && git commit -m x"
        self.assertEqual(stale_wasm([], cmd), [])
        self.assertEqual(stale_wasm([self.SRC, WASM_HASH], "git commit -m x"), [])
        self.assertEqual(stale_wasm(["servers/fleet/src/drive_shadow.rs"], "git commit -m x"), [])
        self.assertEqual(stale_wasm(["core/probe-robot/src/x.rs"], "git commit -m x"), [])


class NoPrettier(unittest.TestCase):
    def test_a_prettier_run_is_refused_however_it_is_started(self):
        for cmd in (
            "npx prettier --write src/a.ts",
            "cd client && npx prettier --write src/a.ts",
            "npx --yes prettier --check .",
            "npm exec prettier -- --write x.ts",
            "pnpm dlx prettier --write x.ts",
            "yarn dlx prettier --write x.ts",
            "npx tsc -b; npx prettier -w x.ts",
            "npx prettier@3 --write x.ts",
            "npx prettier",
            "(npx prettier --check .)",
        ):
            self.assertTrue(runs_prettier(cmd), cmd)

    def test_a_mention_or_another_tool_is_not(self):
        for cmd in (
            "npx eslint src",
            "npx tsc -b --noEmit",
            "grep -rn prettier client/package.json",
            'git commit -m "do not run npx prettier"',
            "echo 'npx prettier is refused'",
            "npx prettier-eslint --write x.ts",
            "npx prettier-plugin-organize-imports --help",
            "pnpm dlx prettier_tool x",
        ):
            self.assertFalse(runs_prettier(cmd), cmd)


if __name__ == "__main__":
    unittest.main()
