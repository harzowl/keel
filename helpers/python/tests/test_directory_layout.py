#!/usr/bin/env python3
"""Tests for the shared directory layout checker."""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from directory_layout import Config, find_failures, find_warnings, load_config, main


def write_sources(directory: Path, names: list[str]) -> None:
    """Create empty source files under one directory."""

    directory.mkdir(parents=True, exist_ok=True)

    for name in names:
        (directory / name).write_text("", encoding="utf-8")


def letter_names(
    prefix: str, count: int, extensions: tuple[str, ...] = (".rs",)
) -> list[str]:
    """Build non-numbered source names for testing directories."""

    return [
        f"{prefix}_{chr(ord('a') + index)}{extensions[index % len(extensions)]}"
        for index in range(count)
    ]


class DirectoryBudgetTest(unittest.TestCase):
    """Check direct source file budget enforcement."""

    def test_over_budget_directory_warns(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            files = letter_names("module", 13)

            write_sources(root / "src", files)

            config = Config(budget=12, roots=("src",))

            self.assertEqual(find_failures(root, config), [])

            warnings = find_warnings(root, config)

            self.assertEqual(len(warnings), 1)
            self.assertEqual(
                warnings[0].render(),
                "src: warning: 13 source files exceed recommended limit 12; consider splitting by subsystem/domain",
            )

    def test_main_reports_budget_warning_and_exits_zero(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            files = letter_names("module", 13)

            write_sources(root / "src", files)
            (root / "directory_layout.toml").write_text(
                '[layout]\nbudget = 12\nroots = ["src"]\n',
                encoding="utf-8",
            )

            stderr = io.StringIO()

            with contextlib.redirect_stderr(stderr):
                code = main(["--root", str(root)])

            self.assertEqual(code, 0)
            self.assertIn("warning:", stderr.getvalue())
            self.assertIn("recommended limit 12", stderr.getvalue())

    def test_under_budget_directory_passes(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            files = letter_names("module", 12)

            write_sources(root / "src", files)

            config = Config(budget=12, roots=("src",))

            self.assertEqual(find_failures(root, config), [])
            self.assertEqual(find_warnings(root, config), [])

    def test_subdirectory_relieves_parent_directory(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            write_sources(
                root / "src" / "alpha",
                letter_names("alpha", 7),
            )
            write_sources(
                root / "src" / "beta",
                letter_names("beta", 6),
            )

            self.assertEqual(
                find_failures(root, Config(budget=12, roots=("src",))),
                [],
            )

    def test_counts_direct_files_only(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            write_sources(
                root / "src",
                letter_names("root", 12),
            )
            write_sources(
                root / "src" / "nested",
                letter_names("nested", 12),
            )

            self.assertEqual(
                find_failures(root, Config(budget=12, roots=("src",))),
                [],
            )

            write_sources(root / "src" / "nested", ["extra.rs"])

            config = Config(budget=12, roots=("src",))

            self.assertEqual(find_failures(root, config), [])

            warnings = find_warnings(root, config)

            self.assertEqual(len(warnings), 1)
            self.assertEqual(warnings[0].path, "src/nested")

    def test_mixed_extensions_count_together(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            extensions = [".rs", ".py", ".sh", ".ts", ".cpp", ".h"]

            write_sources(
                root / "src",
                letter_names("mixed", 13, tuple(extensions)),
            )
            write_sources(root / "src", ["notes.md"])

            config = Config(budget=12, roots=("src",))

            self.assertEqual(find_failures(root, config), [])

            warnings = find_warnings(root, config)

            self.assertEqual(len(warnings), 1)
            self.assertIn("13 source files", warnings[0].message)

    def test_ignored_build_and_vcs_directories_are_skipped(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            names = letter_names("generated", 13)

            write_sources(root / "target" / "debug", names)
            write_sources(root / ".git" / "objects", names)
            write_sources(root / "node_modules" / "pkg", names)
            write_sources(root / "src", ["main.rs"])

            self.assertEqual(
                find_failures(root, Config(budget=12, roots=(".",))),
                [],
            )


class NumberedSiblingsTest(unittest.TestCase):
    """Check numbered sibling chunk detection."""

    def test_four_numbered_siblings_fail_below_budget(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            write_sources(
                root / "src",
                ["ai_1.rs", "ai_2.rs", "ai_3.rs", "ai_4.rs"],
            )

            failures = find_failures(root, Config(budget=12, roots=("src",)))

            self.assertEqual(len(failures), 1)
            self.assertEqual(failures[0].path, "src")
            self.assertIn("numbered sibling chunks ai.rs", failures[0].message)
            self.assertIn("ai_1.rs, ai_2.rs, ai_3.rs, ai_4.rs", failures[0].message)

    def test_three_numbered_siblings_pass(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            write_sources(root / "src", ["ai_1.rs", "ai_2.rs", "ai_3.rs"])

            self.assertEqual(
                find_failures(root, Config(budget=12, roots=("src",))),
                [],
            )

    def test_numbered_siblings_group_by_extension(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            write_sources(
                root / "src",
                ["ai_1.rs", "ai_2.rs", "ai_3.rs", "ai_1.py", "ai_2.py"],
            )

            self.assertEqual(
                find_failures(root, Config(budget=12, roots=("src",))),
                [],
            )


class ExemptionAndOrderTest(unittest.TestCase):
    """Check explicit exemptions, configuration loading and deterministic output."""

    def test_configured_exemptions_skip_budget_and_numbered_chunks(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            write_sources(
                root / "generated",
                letter_names("generated", 13),
            )
            write_sources(
                root / "chunks",
                ["ui_1.rs", "ui_2.rs", "ui_3.rs", "ui_4.rs"],
            )
            write_sources(root / "src", ["main.rs"])

            config = Config(
                budget=12,
                roots=("generated", "chunks", "src"),
                exemptions=("generated/**", "chunks/**"),
            )

            self.assertEqual(find_failures(root, config), [])
            self.assertEqual(find_warnings(root, config), [])

    def test_config_loading_reads_budget_roots_extensions_and_exemptions(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            config_path = root / "directory_layout.toml"

            config_path.write_text(
                "[layout]\n"
                "budget = 2\n"
                'extensions = [".rs"]\n'
                'roots = ["code"]\n'
                'exemptions = ["code/generated/**"]\n',
                encoding="utf-8",
            )

            config = load_config(config_path)

            self.assertEqual(config.budget, 2)
            self.assertEqual(config.extensions, (".rs",))
            self.assertEqual(config.roots, ("code",))
            self.assertEqual(config.exemptions, ("code/generated/**",))

    def test_warnings_are_sorted_by_path(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            names = letter_names("file", 13)

            write_sources(root / "zeta", names)
            write_sources(root / "alpha", names)
            write_sources(root / "middle", names)

            warnings = find_warnings(
                root,
                Config(budget=12, roots=("zeta", "middle", "alpha")),
            )

            self.assertEqual(
                [warning.path for warning in warnings],
                ["alpha", "middle", "zeta"],
            )


if __name__ == "__main__":
    unittest.main()
