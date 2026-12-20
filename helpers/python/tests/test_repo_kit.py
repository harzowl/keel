#!/usr/bin/env python3
"""Tests for the shared repo-kit shell helper."""

from __future__ import annotations

import subprocess
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
HELPER = REPO_ROOT / "helpers" / "shell" / "repo-kit"
ZERO = "0" * 40


def run_helper(command: str, refs: str) -> subprocess.CompletedProcess[str]:
    """Run the helper command with pre-push ref lines on stdin."""
    return subprocess.run(
        ["sh", str(HELPER), command],
        input=refs,
        text=True,
        capture_output=True,
        cwd=REPO_ROOT,
        check=False,
    )


class PushRefValidationTest(unittest.TestCase):
    """Check protected-branch and branch-name validation."""

    def test_feature_branch_is_allowed(self) -> None:
        result = run_helper(
            "check-refs",
            f"refs/heads/feat/42-add-reader {ZERO} refs/heads/feat/42-add-reader {ZERO}\n",
        )

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, "")

    def test_protected_branches_are_blocked(self) -> None:
        for branch in ("main", "master"):
            with self.subTest(branch=branch):
                result = run_helper(
                    "check-refs",
                    f"refs/heads/{branch} {ZERO} refs/heads/{branch} {ZERO}\n",
                )

                self.assertNotEqual(result.returncode, 0)
                self.assertIn(f"push blocked: {branch} is protected", result.stderr)

    def test_invalid_branch_names_are_blocked(self) -> None:
        for branch in ("feature/no-issue", "feat/abc-slug", "fix/42", "main-ish"):
            with self.subTest(branch=branch):
                result = run_helper(
                    "check-refs",
                    f"refs/heads/{branch} {ZERO} refs/heads/{branch} {ZERO}\n",
                )

                self.assertNotEqual(result.returncode, 0)
                self.assertIn("must match <type>/<issue>-<slug>", result.stderr)

    def test_deletions_and_non_branch_refs_are_ignored(self) -> None:
        refs = (
            f"(delete) {ZERO} refs/heads/main {ZERO}\n"
            f"refs/tags/v1.0 {ZERO} refs/tags/v1.0 {ZERO}\n"
        )
        result = run_helper("check-refs", refs)

        self.assertEqual(result.returncode, 0, result.stderr)

    def test_one_bad_ref_blocks_the_whole_push(self) -> None:
        refs = (
            f"refs/heads/feat/42-add-reader {ZERO} refs/heads/feat/42-add-reader {ZERO}\n"
            f"refs/heads/main {ZERO} refs/heads/main {ZERO}\n"
        )
        result = run_helper("check-refs", refs)

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("push blocked: main is protected", result.stderr)

    def test_check_push_blocks_before_pin_lookup(self) -> None:
        result = run_helper(
            "check-push",
            f"refs/heads/main {ZERO} refs/heads/main {ZERO}\n",
        )

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("push blocked: main is protected", result.stderr)


if __name__ == "__main__":
    unittest.main()
