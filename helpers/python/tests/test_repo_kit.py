#!/usr/bin/env python3
"""Tests for the shared repo-kit shell helper."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
HELPER = REPO_ROOT / "helpers" / "shell" / "repo-kit"
ZERO = "0" * 40
DRIFTED = "1" * 40


def run_helper(
    command: str,
    refs: str = "",
    cwd: Path = REPO_ROOT,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run the helper command with pre-push ref lines on stdin."""
    return subprocess.run(
        ["sh", str(HELPER), command],
        input=refs,
        text=True,
        capture_output=True,
        cwd=cwd,
        env=env,
        check=False,
    )


def git(repo: Path, *args: str) -> subprocess.CompletedProcess[str]:
    """Run one git command in a test repository."""
    return subprocess.run(
        ["git", "-C", str(repo), *args],
        text=True,
        capture_output=True,
        check=True,
    )


def init_repo(repo: Path) -> None:
    """Create a repository able to commit locally."""
    repo.mkdir(parents=True)
    git(repo, "init", "-b", "main")
    git(repo, "config", "user.email", "test@example.invalid")
    git(repo, "config", "user.name", "Test")
    git(repo, "config", "protocol.file.allow", "always")


def commit(repo: Path, message: str) -> None:
    """Stage and commit every change in a test repository."""
    git(repo, "add", "-A")
    git(repo, "commit", "-m", message)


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


class WorkflowPinSyncTest(unittest.TestCase):
    """Check workflow pin rewriting and drift reporting."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()

        self.addCleanup(temporary.cleanup)

        self.root = Path(temporary.name)
        self.upstream = self.root / "upstream"
        self.consumer = self.root / "consumer"

        init_repo(self.upstream)
        git(self.upstream, "commit", "--allow-empty", "-m", "initial")

        self.old = git(self.upstream, "rev-parse", "HEAD").stdout.strip()

        init_repo(self.consumer)
        git(
            self.consumer,
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            str(self.upstream),
            "docs/repo-kit",
        )

        self.workflows = self.consumer / ".github" / "workflows"

        self.workflows.mkdir(parents=True)
        self.write_workflows(self.old, self.old)

    def write_workflows(self, repo_kit_pin: str, legacy_pin: str) -> None:
        """Write caller workflows with the given workflow pins."""
        (self.workflows / "ci.yml").write_text(
            "name: CI\n"
            "jobs:\n"
            "  format:\n"
            "    uses: harzowl/repo-kit/.github/workflows/format.yml@"
            f"{repo_kit_pin}\n"
            "  lint:\n"
            "    uses: harzowl/repo-kit/.github/workflows/lint.yml@"
            f"{legacy_pin}\n"
            "  checkout:\n"
            "    uses: actions/checkout@v7\n",
            encoding="utf-8",
        )

        (self.workflows / "other.yaml").write_text(
            "name: Other\n"
            "jobs:\n"
            "  tests:\n"
            "    uses: harzowl/agent-rules/.github/workflows/tests.yml@"
            f"{legacy_pin}\n",
            encoding="utf-8",
        )

        commit(self.consumer, "write workflows")

    def test_status_reports_drifted_workflow_pin(self) -> None:
        self.write_workflows(self.old, DRIFTED)

        result = run_helper("status", cwd=self.consumer)

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("workflow pin", result.stderr)
        self.assertIn("ci.yml", result.stderr)
        self.assertIn("other.yaml", result.stderr)

    def test_status_passes_when_pin_and_workflows_match(self) -> None:
        result = run_helper("status", cwd=self.consumer)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"up to date ({self.old})", result.stdout)

    def test_update_rewrites_drifted_workflow_pins(self) -> None:
        git(self.upstream, "commit", "--allow-empty", "-m", "next")

        new = git(self.upstream, "rev-parse", "HEAD").stdout.strip()

        self.write_workflows(self.old, DRIFTED)

        env = os.environ | {
            "GIT_CONFIG_COUNT": "1",
            "GIT_CONFIG_KEY_0": "protocol.file.allow",
            "GIT_CONFIG_VALUE_0": "always",
        }

        result = run_helper("update", cwd=self.consumer, env=env)

        self.assertEqual(result.returncode, 0, result.stderr)

        ci = (self.workflows / "ci.yml").read_text(encoding="utf-8")
        other = (self.workflows / "other.yaml").read_text(encoding="utf-8")

        self.assertIn(f"format.yml@{new}", ci)
        self.assertIn(f"lint.yml@{new}", ci)
        self.assertIn("actions/checkout@v7", ci)
        self.assertIn(f"tests.yml@{new}", other)
        self.assertNotIn(DRIFTED, ci + other)
        self.assertNotIn(self.old, ci + other)

        stage = git(self.consumer, "ls-files", "--stage", "docs/repo-kit")

        self.assertIn(new, stage.stdout)

        commit(self.consumer, "bump repo-kit")

        status = run_helper("status", cwd=self.consumer)

        self.assertEqual(status.returncode, 0, status.stderr)


if __name__ == "__main__":
    unittest.main()
