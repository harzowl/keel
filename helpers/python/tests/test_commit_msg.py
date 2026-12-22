#!/usr/bin/env python3
"""Tests for the shared commit-msg file-count hook."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
HOOK = REPO_ROOT / "helpers" / "shell" / "hooks" / "body" / "commit-msg"


def git(repo: Path, *args: str) -> None:
    """Run one git command in a temporary repository."""

    subprocess.run(
        ["git", "-C", str(repo), *args],
        text=True,
        capture_output=True,
        check=True,
    )


def init_repo(repo: Path) -> None:
    """Create a temporary git repository for hook tests."""

    repo.mkdir(parents=True, exist_ok=True)
    git(repo, "init", "-b", "main")
    git(repo, "config", "user.email", "test@example.invalid")
    git(repo, "config", "user.name", "Test")


def stage_files(repo: Path, count: int) -> None:
    """Write and stage the requested number of files."""

    for index in range(count):
        path = repo / f"file_{chr(ord('a') + index)}.txt"

        path.write_text("content\n", encoding="utf-8")
        git(repo, "add", path.name)


def run_hook(repo: Path, message: str) -> subprocess.CompletedProcess[str]:
    """Run the commit-msg hook body against one message in a repo."""

    path = repo / "message.txt"

    path.write_text(message, encoding="utf-8")

    return subprocess.run(
        ["sh", str(HOOK), str(path)],
        text=True,
        capture_output=True,
        cwd=repo,
        check=False,
    )


class CommitFileLimitTest(unittest.TestCase):
    """Check the five-file limit for feat and fix commits."""

    def test_feat_with_six_files_is_blocked(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            stage_files(repo, 6)

            result = run_hook(repo, "feat(scope): split work\n\nBody.\n")

            self.assertNotEqual(result.returncode, 0)
            self.assertIn("commit blocked", result.stderr)
            self.assertIn("split into atomic commits", result.stderr)

    def test_fix_with_six_files_is_blocked(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            stage_files(repo, 6)

            result = run_hook(repo, "fix: repair parser\n\nBody.\n")

            self.assertNotEqual(result.returncode, 0)
            self.assertIn("commit blocked", result.stderr)

    def test_feat_with_five_files_is_allowed(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            stage_files(repo, 5)

            result = run_hook(repo, "feat: add reader\n\nBody.\n")

            self.assertEqual(result.returncode, 0, result.stderr)

    def test_other_types_may_touch_more_files(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            stage_files(repo, 7)

            result = run_hook(repo, "chore: format workspace\n\nBody.\n")

            self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
