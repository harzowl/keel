#!/usr/bin/env python3
"""Tests for the Markdown style checker."""

from __future__ import annotations

import contextlib
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from markdown_style import (
    MAX_LINE_LENGTH,
    check_source,
    find_failures,
    is_generated,
    main,
)


def failure_messages(source: str, changed: set[int] | None = None) -> list[str]:
    """Return rendered failures for one Markdown snippet."""
    failures = check_source("sample.md", source, changed)

    return [failure.render() for failure in failures]


class LineRulesTest(unittest.TestCase):
    """Check line length and bullet formatting."""

    def test_short_bullets_pass(self) -> None:
        source = "- First fact.\n- Second fact.\n  - Nested fact.\n1. Ordered step.\n"

        self.assertEqual(failure_messages(source), [])

    def test_prose_paragraph_fails_bullet_rule(self) -> None:
        messages = failure_messages("A plain paragraph.\n")

        self.assertEqual(len(messages), 1)
        self.assertIn("sample.md:1:", messages[0])
        self.assertIn("bullet point", messages[0])

    def test_wrapped_bullet_continuation_fails(self) -> None:
        messages = failure_messages("- A bullet wraps\nonto another line.\n")

        self.assertEqual(len(messages), 1)
        self.assertIn("sample.md:2:", messages[0])
        self.assertIn("bullet point", messages[0])

    def test_exact_limit_passes(self) -> None:
        line = "- " + "a" * (MAX_LINE_LENGTH - 2)

        self.assertEqual(len(line), MAX_LINE_LENGTH)
        self.assertEqual(failure_messages(line + "\n"), [])

    def test_long_bullet_fails_length_rule(self) -> None:
        line = "- " + "a" * (MAX_LINE_LENGTH - 1)
        messages = failure_messages(line + "\n")

        self.assertEqual(len(messages), 1)
        self.assertIn("line is 101 characters", messages[0])
        self.assertIn("maximum is 100", messages[0])

    def test_structural_lines_skip_bullet_rule(self) -> None:
        source = """\
# Heading

| a | b |
| - | - |

[ref]: https://example.invalid

---

<!-- comment -->

```sh
echo this-is-a-very-long-code-example-that-does-not-need-a-bullet
```

"""

        self.assertEqual(failure_messages(source), [])

    def test_long_heading_fails_but_table_line_is_ignored(self) -> None:
        heading = "# " + "a" * MAX_LINE_LENGTH
        table = "| " + "a" * MAX_LINE_LENGTH + " |"
        messages = failure_messages(heading + "\n\n" + table + "\n")

        self.assertEqual(len(messages), 1)
        self.assertIn("sample.md:1:", messages[0])

    def test_frontmatter_and_comments_are_ignored(self) -> None:
        source = "\n".join(
            [
                "---",
                "name: Example",
                "description: " + "a" * MAX_LINE_LENGTH,
                "---",
                "",
                "<!--",
                "comment text",
                "-->",
                "",
                "- Visible fact.",
                "",
            ]
        )

        self.assertEqual(failure_messages(source), [])

    def test_long_comment_fails_length_rule(self) -> None:
        source = "<!-- " + "a" * MAX_LINE_LENGTH + " -->\n"
        messages = failure_messages(source)

        self.assertEqual(len(messages), 1)
        self.assertIn("sample.md:1:", messages[0])
        self.assertIn("maximum is 100", messages[0])

    def test_changed_lines_limit_reporting(self) -> None:
        source = "A long existing paragraph that is not a bullet.\n- New fact.\n"
        messages = failure_messages(source, changed={2})

        self.assertEqual(messages, [])


class GeneratedFileTest(unittest.TestCase):
    """Check generated-file exclusion markers."""

    def test_generated_marker_excludes_entire_file(self) -> None:
        source = (
            "<!-- Generated from the Example schema. Do not edit. -->\n"
            "\n"
            "A long generated line " + "x" * MAX_LINE_LENGTH + "\n"
        )

        self.assertTrue(is_generated(source))
        self.assertEqual(failure_messages(source), [])

    def test_generated_title_without_marker_is_checked(self) -> None:
        source = "# Generated settings guide\n\nLong prose " + "x" * 120 + "\n"
        messages = failure_messages(source)

        self.assertFalse(is_generated(source))
        self.assertGreaterEqual(len(messages), 2)

    def test_marker_must_be_first_non_empty_line(self) -> None:
        source = (
            "# Heading\n"
            "<!-- Generated from the Example schema. Do not edit. -->\n"
            "A plain paragraph.\n"
        )

        self.assertFalse(is_generated(source))
        self.assertEqual(len(failure_messages(source)), 1)


class RepositoryScanTest(unittest.TestCase):
    """Check file scanning, CLI output and git line selection."""

    def test_reports_design_file_and_skips_outside_generated_files(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            design = root / "docs" / "design"

            design.mkdir(parents=True)
            (design / "bad.md").write_text("A plain paragraph.\n", encoding="utf-8")
            (design / "generated.md").write_text(
                "<!-- Generated from schema. Do not edit. -->\n"
                "Generated prose without bullets.\n",
                encoding="utf-8",
            )
            (root / "docs" / "other.md").write_text(
                "Outside scope paragraph.\n", encoding="utf-8"
            )

            failures = find_failures(root)

            self.assertEqual(len(failures), 1)
            self.assertEqual(failures[0].path, "docs/design/bad.md")
            self.assertEqual(failures[0].line, 1)

    def test_command_line_returns_failure_and_prints_location(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            design = root / "docs" / "design"

            design.mkdir(parents=True)
            (design / "bad.md").write_text("A plain paragraph.\n", encoding="utf-8")

            stderr = io.StringIO()

            with contextlib.redirect_stderr(stderr):
                status = main(["--root", str(root)])

            self.assertEqual(status, 1)
            self.assertIn("docs/design/bad.md:1:", stderr.getvalue())
            self.assertIn("bullet point", stderr.getvalue())

    def test_command_line_accepts_clean_directory(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            design = root / "docs" / "design"

            design.mkdir(parents=True)
            (design / "good.md").write_text("- One fact.\n", encoding="utf-8")

            stdout = io.StringIO()

            with contextlib.redirect_stdout(stdout):
                status = main(["--root", str(root)])

            self.assertEqual(status, 0)
            self.assertEqual(stdout.getvalue(), "markdown_style: ok\n")

    def run_git(self, repo: Path, *arguments: str) -> None:
        """Run one git command in a temporary repository."""
        subprocess.run(
            ["git", "-C", str(repo), *arguments],
            text=True,
            capture_output=True,
            check=True,
        )

    def make_repo(self, root: Path) -> None:
        """Create a temporary repository with one committed design file."""
        self.run_git(root, "init", "-q", "-b", "main")
        self.run_git(root, "config", "user.email", "test@example.invalid")
        self.run_git(root, "config", "user.name", "Test")

        design = root / "docs" / "design"

        design.mkdir(parents=True)
        (design / "notes.md").write_text(
            "Legacy paragraph that predates the rule.\n", encoding="utf-8"
        )
        self.run_git(root, "add", "docs/design/notes.md")
        self.run_git(root, "commit", "-q", "-m", "initial")

    def test_staged_mode_checks_only_added_lines(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            self.make_repo(root)

            notes = root / "docs" / "design" / "notes.md"

            notes.write_text(
                "Legacy paragraph that predates the rule.\n- A new compliant fact.\n",
                encoding="utf-8",
            )
            self.run_git(root, "add", "docs/design/notes.md")

            stdout = io.StringIO()

            with contextlib.redirect_stdout(stdout):
                status = main(["--root", str(root), "--staged"])

            self.assertEqual(status, 0, stdout.getvalue())

            notes.write_text(
                "Legacy paragraph that predates the rule.\n"
                "- A new compliant fact.\n"
                "Another new plain paragraph.\n",
                encoding="utf-8",
            )
            self.run_git(root, "add", "docs/design/notes.md")

            stderr = io.StringIO()

            with contextlib.redirect_stderr(stderr):
                status = main(["--root", str(root), "--staged"])

            self.assertEqual(status, 1)
            self.assertIn("docs/design/notes.md:3:", stderr.getvalue())

    def test_changed_mode_checks_unstaged_and_untracked_files(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            self.make_repo(root)

            design = root / "docs" / "design"

            (design / "notes.md").write_text(
                "Legacy paragraph that predates the rule.\nA new plain paragraph.\n",
                encoding="utf-8",
            )
            (design / "new.md").write_text("Untracked prose.\n", encoding="utf-8")

            stderr = io.StringIO()

            with contextlib.redirect_stderr(stderr):
                status = main(["--root", str(root), "--changed"])

            self.assertEqual(status, 1)

            output = stderr.getvalue()

            self.assertIn("docs/design/notes.md:2:", output)
            self.assertIn("docs/design/new.md:1:", output)
            self.assertNotIn("docs/design/notes.md:1:", output)


if __name__ == "__main__":
    unittest.main()
