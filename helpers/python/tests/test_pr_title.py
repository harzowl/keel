#!/usr/bin/env python3
"""Tests for the shared pull request title validator."""

from __future__ import annotations

import os
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from pr_title import ALLOWED_TYPES, MAX_TITLE_LENGTH, validate_title

HELPER = Path(__file__).resolve().parents[1] / "pr_title.py"


class ValidationTest(unittest.TestCase):
    """Check the Conventional Commit title format."""

    def test_allowed_examples_pass(self) -> None:
        examples = (
            "feat(host): add game setting console commands",
            "fix(render): prevent cloud layers from being frustum-culled",
            "docs: document review rules",
        )

        for title in examples:
            with self.subTest(title=title):
                self.assertEqual(validate_title(title), [])

    def test_every_allowed_type_passes(self) -> None:
        for type_name in ALLOWED_TYPES:
            with self.subTest(type_name=type_name):
                self.assertEqual(validate_title(f"{type_name}: add behavior"), [])

    def test_scope_is_optional_and_accepts_digits_and_hyphens(self) -> None:
        self.assertEqual(validate_title("fix(api-2): update cache"), [])
        self.assertEqual(validate_title("fix: update cache"), [])

    def test_missing_type_fails(self) -> None:
        for title in (": add behavior", "add behavior", "(scope): add behavior"):
            with self.subTest(title=title):
                self.assertTrue(validate_title(title))

    def test_invalid_type_fails(self) -> None:
        for title in ("feature: add behavior", "Feat: add behavior", "fixt: add"):
            with self.subTest(title=title):
                self.assertTrue(validate_title(title))

    def test_malformed_scope_fails(self) -> None:
        for title in (
            "feat(): add behavior",
            "feat(API): add behavior",
            "feat(api_v2): add behavior",
            "feat(api space): add behavior",
            "feat(api: add behavior",
            "featapi): add behavior",
        ):
            with self.subTest(title=title):
                self.assertTrue(validate_title(title))

    def test_empty_description_fails(self) -> None:
        for title in ("feat(host):", "feat(host): ", "feat(host):  add behavior"):
            with self.subTest(title=title):
                self.assertTrue(validate_title(title))

    def test_uppercase_description_fails(self) -> None:
        for title in ("feat(host): Add behavior", "docs: DOCUMENT review rules"):
            with self.subTest(title=title):
                self.assertTrue(validate_title(title))

    def test_title_length_limit(self) -> None:
        prefix = "feat(host): "
        exact = prefix + "a" * (MAX_TITLE_LENGTH - len(prefix))
        too_long = exact + "b"

        self.assertEqual(len(exact), MAX_TITLE_LENGTH)
        self.assertEqual(validate_title(exact), [])
        self.assertTrue(validate_title(too_long))

    def test_multiline_or_untrimmed_title_fails(self) -> None:
        for title in (
            "feat(host): add behavior\nmore",
            "feat(host):\tadd behavior",
            " feat(host): add behavior",
            "feat(host): add behavior ",
        ):
            with self.subTest(title=title):
                self.assertTrue(validate_title(title))


class CommandLineTest(unittest.TestCase):
    """Check the environment-driven command line entry point."""

    def run_helper(
        self, args: list[str], title: str | None
    ) -> subprocess.CompletedProcess[str]:
        environment = os.environ.copy()

        if title is None:
            environment.pop("PR_TITLE", None)
        else:
            environment["PR_TITLE"] = title

        return subprocess.run(
            [sys.executable, str(HELPER), *args],
            env=environment,
            text=True,
            capture_output=True,
            check=False,
        )

    def test_environment_title_passes(self) -> None:
        result = self.run_helper([], "fix(render): prevent cloud culling")

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("pr_title: ok", result.stdout)

    def test_invalid_environment_title_fails_with_guidance(self) -> None:
        result = self.run_helper([], "Add cloud culling")

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("expected type(scope): description", result.stderr)

    def test_positional_title_overrides_environment(self) -> None:
        result = self.run_helper(["docs: document review rules"], "Add docs")

        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
