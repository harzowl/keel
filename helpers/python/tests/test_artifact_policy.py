#!/usr/bin/env python3
"""Tests for the shared tracked-artifact policy helper."""

from __future__ import annotations

import io
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from artifact_policy import (
    AllowEntry,
    Config,
    check_file,
    find_failures,
    is_binary,
    load_config,
    main,
    tracked_entries,
)


def git(repo: Path, *args: str) -> subprocess.CompletedProcess[str]:
    """Run one git command in a temporary test repository."""

    return subprocess.run(
        ["git", "-C", str(repo), *args],
        text=True,
        capture_output=True,
        check=True,
    )


def init_repo(repo: Path) -> None:
    """Create one temporary repository able to track files."""

    repo.mkdir(parents=True, exist_ok=True)
    git(repo, "init", "-b", "main")
    git(repo, "config", "user.email", "test@example.invalid")
    git(repo, "config", "user.name", "Test")


def add_file(repo: Path, relative: str, data: bytes) -> Path:
    """Write and stage one tracked file."""

    path = repo / relative

    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    git(repo, "add", relative)

    return path


def write_config(repo: Path, text: str) -> Path:
    """Write one artifact policy configuration file."""

    path = repo / "artifact_policy.toml"

    path.write_text(text, encoding="utf-8")

    return path


class ArtifactPolicyTests(unittest.TestCase):
    """Check artifact path, extension, binary and configuration handling."""

    def test_forbidden_globs_and_extensions_report_one_failure_per_path(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            init_repo(root)
            add_file(root, "captures/shot.txt", b"text")
            add_file(root, "saves/profile.sav", b"text")
            add_file(root, "save.sav", b"MZ binary match")

            config = Config(
                forbidden_globs=("captures/**", "*.sav"),
                forbidden_extensions=(".sav",),
            )

            failures = find_failures(root, config)
            rendered = [failure.render() for failure in failures]

            self.assertEqual(len(failures), 3)
            self.assertIn(
                "captures/shot.txt: matches forbidden path pattern 'captures/**'",
                rendered,
            )
            self.assertIn(
                "saves/profile.sav: matches forbidden path pattern '*.sav'",
                rendered,
            )
            self.assertEqual(
                sum(1 for failure in failures if failure.path == "save.sav"), 1
            )

    def test_extension_rule_applies_without_matching_glob(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            init_repo(root)
            add_file(root, "data/save.sav", b"text")

            config = Config(forbidden_extensions=(".sav",))

            failure = check_file("data/save.sav", b"text", config)

            self.assertIsNotNone(failure)
            assert failure is not None
            self.assertEqual(failure.message, "uses forbidden extension '.sav'")

    def test_allowlisted_binary_passes_and_unlisted_binaries_fail(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            init_repo(root)
            add_file(root, "fonts/reviewed.ttf", b"\x00\x01\x02")
            add_file(root, "data/unknown.bin", b"\x00\x01\x02")
            add_file(root, "tools/magic", b"MZ" + b"A" * 64)
            add_file(root, "notes.txt", b"plain text")

            config = Config(
                allowlist=(AllowEntry("fonts/reviewed.ttf", "reviewed font"),)
            )

            failures = find_failures(root, config)
            paths = [failure.path for failure in failures]

            self.assertNotIn("fonts/reviewed.ttf", paths)
            self.assertNotIn("notes.txt", paths)
            self.assertIn("data/unknown.bin", paths)
            self.assertIn("tools/magic", paths)
            self.assertEqual(len(paths), 2)

    def test_binary_detection_covers_nul_invalid_utf8_and_executable_magic(
        self,
    ) -> None:
        self.assertTrue(is_binary(b"\x00plain"))
        self.assertTrue(is_binary(b"\xff\xfe"))
        self.assertTrue(is_binary(b"\x7fELFrest"))
        self.assertTrue(is_binary(b"MZ" + b"A" * 10))
        self.assertFalse(is_binary(b"plain utf-8 text"))

    def test_submodule_entries_and_deleted_paths_are_skipped(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            init_repo(root)
            add_file(root, "README.md", b"text")
            git(root, "commit", "-m", "initial")

            commit = git(root, "rev-parse", "HEAD").stdout.strip()

            git(
                root,
                "update-index",
                "--add",
                "--cacheinfo",
                f"160000,{commit},vendor/assets",
            )
            add_file(root, "deleted/old.sav", b"old")
            (root / "deleted/old.sav").unlink()

            config = Config(forbidden_extensions=(".sav",))

            entries = tracked_entries(root)
            failures = find_failures(root, config)

            self.assertNotIn("vendor/assets", entries)
            self.assertEqual(failures, [])

    def test_missing_malformed_and_unknown_config_are_errors(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            init_repo(root)

            with self.assertRaisesRegex(ValueError, "missing artifact policy"):
                load_config(root / "missing.toml")

            malformed = write_config(root, "[policy\n")

            with self.assertRaisesRegex(ValueError, "invalid artifact policy"):
                load_config(malformed)

            unknown = write_config(root, "[policy]\nunknown_key = true\n")

            with self.assertRaisesRegex(ValueError, "unknown policy key"):
                load_config(unknown)

            bad_type = write_config(root, '[policy]\nforbidden_globs = "*.exe"\n')

            with self.assertRaisesRegex(ValueError, "list of non-empty strings"):
                load_config(bad_type)

    def test_allowlist_parses_strings_tables_and_requires_wildcard_reason(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            init_repo(root)

            config_path = write_config(
                root,
                '[policy]\nallowlist = ["exact.ttf", { path = "fonts/*.ttf", reason = "reviewed font" }]\n',
            )
            config = load_config(config_path)

            self.assertEqual(len(config.allowlist), 2)
            self.assertEqual(config.allowlist[0].path, "exact.ttf")
            self.assertEqual(config.allowlist[1].reason, "reviewed font")

            wildcard_without_reason = write_config(
                root, '[policy]\nallowlist = ["fonts/*.ttf"]\n'
            )

            with self.assertRaisesRegex(ValueError, "justification reason"):
                load_config(wildcard_without_reason)

            absolute = write_config(root, '[policy]\nallowlist = ["/abs/font.ttf"]\n')

            with self.assertRaisesRegex(ValueError, "repository-relative"):
                load_config(absolute)

    def test_empty_policy_passes_text_and_still_flags_binaries(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            init_repo(root)
            add_file(root, "README.md", b"clean")

            config_path = write_config(root, "[policy]\n")
            config = load_config(config_path)

            self.assertEqual(find_failures(root, config), [])

            add_file(root, "blob.dat", b"\x00")

            failures = find_failures(root, config)

            self.assertEqual(len(failures), 1)
            self.assertEqual(
                failures[0].render(),
                "blob.dat: binary content is not in the reviewed allowlist",
            )

    def test_cli_reports_success_findings_and_config_errors(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            init_repo(root)
            add_file(root, "README.md", b"clean")
            write_config(root, "[policy]\n")

            success_output = io.StringIO()

            with redirect_stderr(success_output):
                code = main(["--root", str(root), "--config", "artifact_policy.toml"])

            self.assertEqual(code, 0)
            self.assertEqual(success_output.getvalue(), "")

            write_config(root, '[policy]\nforbidden_extensions = [".sav"]\n')
            add_file(root, "save.sav", b"text")

            failure_output = io.StringIO()

            with redirect_stderr(failure_output):
                code = main(["--root", str(root), "--config", "artifact_policy.toml"])

            self.assertEqual(code, 1)
            self.assertIn(
                "save.sav: uses forbidden extension '.sav'", failure_output.getvalue()
            )
            self.assertIn("artifact_policy: 1 finding(s)", failure_output.getvalue())

            (root / "artifact_policy.toml").unlink()

            error_output = io.StringIO()

            with redirect_stderr(error_output):
                code = main(["--root", str(root), "--config", "artifact_policy.toml"])

            self.assertEqual(code, 2)
            self.assertIn(
                "missing artifact policy configuration", error_output.getvalue()
            )


if __name__ == "__main__":
    unittest.main()
