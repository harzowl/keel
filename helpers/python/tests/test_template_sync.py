#!/usr/bin/env python3
"""Tests for managed template manifest creation and synchronization."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import template_sync  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[3]
SCRIPT = REPO_ROOT / "helpers" / "python" / "template_sync.py"
PRESET = "rust-workspace"


def git(repo: Path, *args: str) -> subprocess.CompletedProcess[str]:
    """Run one git command in a test repository."""
    return subprocess.run(
        ["git", "-C", str(repo), *args],
        text=True,
        capture_output=True,
        check=True,
    )


def init_repo(repo: Path) -> None:
    """Create a git repository with a local identity."""
    repo.mkdir(parents=True)
    git(repo, "init", "-q", "-b", "main")
    git(repo, "config", "user.email", "test@example.invalid")
    git(repo, "config", "user.name", "Test")


def commit(repo: Path, message: str) -> str:
    """Stage and commit everything, returning the new commit id."""
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", message)

    return git(repo, "rev-parse", "HEAD").stdout.strip()


class TemplateSyncTests(unittest.TestCase):
    """Exercise sync cases against temporary kit and consumer repositories."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()

        self.addCleanup(temporary.cleanup)

        self.root = Path(temporary.name)
        self.kit = self.root / "kit"
        self.consumer = self.root / "consumer"

        init_repo(self.kit)

        templates = self.kit / "presets" / PRESET / "templates"

        (templates / "tools").mkdir(parents=True)
        (templates / "tools" / "check.sh").write_text(
            "check v1 {{REPO_KIT_REF}} {{REPO_KIT_PATH}}\n", encoding="utf-8"
        )
        (templates / "tools" / "keep.sh").write_text("keep v1\n", encoding="utf-8")
        (templates / "tools" / "merge.sh").write_text(
            "a\nb\nc\nd\ne\nf\n", encoding="utf-8"
        )
        (templates / "tools" / "conflict.sh").write_text(
            "one\ntwo\nthree\n", encoding="utf-8"
        )
        (self.kit / "presets" / PRESET / "AGENTS.section.md").write_text(
            "<!-- repo-kit:start -->\n## Shared v1\n<!-- repo-kit:end -->\n",
            encoding="utf-8",
        )

        self.rev1 = commit(self.kit, "v1")

        (templates / "tools" / "check.sh").write_text(
            "check v2 {{REPO_KIT_REF}} {{REPO_KIT_PATH}}\n", encoding="utf-8"
        )
        (templates / "tools" / "new.sh").write_text("new file\n", encoding="utf-8")
        (templates / "tools" / "merge.sh").write_text(
            "a\nb changed\nc\nd\ne\nf\n", encoding="utf-8"
        )
        (templates / "tools" / "conflict.sh").write_text(
            "one\ntwo changed\nthree\n", encoding="utf-8"
        )
        (self.kit / "presets" / PRESET / "AGENTS.section.md").write_text(
            "<!-- repo-kit:start -->\n## Shared v2\n<!-- repo-kit:end -->\n",
            encoding="utf-8",
        )

        self.rev2 = commit(self.kit, "v2")

        init_repo(self.consumer)

        submodule = self.consumer / "docs" / "repo-kit"

        git(self.root, "clone", "-q", str(self.kit), str(submodule))
        git(submodule, "checkout", "-q", self.rev2)
        self.write_consumer_files()

    def write_consumer_files(self) -> None:
        """Write an initial consumer state synced to revision one."""
        manifest = template_sync.Manifest(
            preset=PRESET,
            submodule_path="docs/repo-kit",
            synced_ref=self.rev1,
            languages=["rust"],
            managed=[
                "tools/check.sh",
                "tools/keep.sh",
                "tools/merge.sh",
                "tools/conflict.sh",
                "tools/new.sh",
            ],
            repo_owned=["tools/owned.sh"],
        )

        template_sync.write_manifest(self.consumer, manifest)
        (self.consumer / "tools").mkdir()
        (self.consumer / "tools" / "check.sh").write_text(
            f"check v1 {self.rev1} docs/repo-kit\n", encoding="utf-8"
        )
        (self.consumer / "tools" / "keep.sh").write_text("keep v1\n", encoding="utf-8")
        (self.consumer / "tools" / "merge.sh").write_text(
            "a\nb\nc\nd\ne\nf\n", encoding="utf-8"
        )
        (self.consumer / "tools" / "conflict.sh").write_text(
            "one\ntwo\nthree\n", encoding="utf-8"
        )
        (self.consumer / "AGENTS.md").write_text(
            "# Entry\n\n<!-- repo-kit:start -->\n## Shared v1\n<!-- repo-kit:end -->\n\nTail\n",
            encoding="utf-8",
        )

        workflows = self.consumer / ".github" / "workflows"

        workflows.mkdir(parents=True)
        (workflows / "ci.yml").write_text(
            f"uses: harzowl/repo-kit/.github/workflows/format.yml@{self.rev1}\n",
            encoding="utf-8",
        )
        commit(self.consumer, "initial")

    def test_sync_ignores_inherited_git_hook_environment(self) -> None:
        git_dir = self.consumer / ".git"

        with unittest.mock.patch.dict(
            os.environ,
            {
                "GIT_DIR": str(git_dir),
                "GIT_WORK_TREE": str(self.consumer),
                "GIT_INDEX_FILE": str(git_dir / "index"),
            },
        ):
            result = template_sync.sync_repository(self.kit, self.consumer, check=True)

        self.assertIn("tools/check.sh", result.drift)

    def test_sync_creates_updates_keeps_and_refreshes_agents(self) -> None:
        result = template_sync.sync_repository(self.kit, self.consumer)

        self.assertIn("tools/check.sh", result.updated)
        self.assertIn("tools/new.sh", result.created)
        self.assertIn("tools/keep.sh", result.kept)
        self.assertIn("AGENTS.md", result.updated)
        self.assertEqual(result.conflicted, [])
        self.assertIn(
            f"check v2 {self.rev2} docs/repo-kit",
            (self.consumer / "tools" / "check.sh").read_text(encoding="utf-8"),
        )
        self.assertTrue((self.consumer / "tools" / "new.sh").exists())

        agents = (self.consumer / "AGENTS.md").read_text(encoding="utf-8")

        self.assertIn("## Shared v2", agents)
        self.assertIn("Tail", agents)

        workflow = (self.consumer / ".github" / "workflows" / "ci.yml").read_text(
            encoding="utf-8"
        )

        self.assertIn(f"@{self.rev2}", workflow)

        manifest = template_sync.load_manifest(self.consumer)

        self.assertEqual(manifest.synced_ref, self.rev2)

        staged = git(self.consumer, "diff", "--cached", "--name-only").stdout

        self.assertIn("tools/check.sh", staged)
        self.assertIn("tools/new.sh", staged)

    def test_local_only_edit_is_kept(self) -> None:
        (self.consumer / "tools" / "keep.sh").write_text(
            "local keep\n", encoding="utf-8"
        )

        result = template_sync.sync_repository(self.kit, self.consumer)

        self.assertIn("tools/keep.sh", result.kept)
        self.assertEqual(
            (self.consumer / "tools" / "keep.sh").read_text(encoding="utf-8"),
            "local keep\n",
        )

    def test_both_changed_merge_and_conflict(self) -> None:
        (self.consumer / "tools" / "merge.sh").write_text(
            "a\nb\nc\nd\ne\nf local\n", encoding="utf-8"
        )
        (self.consumer / "tools" / "conflict.sh").write_text(
            "one\ntwo local\nthree\n", encoding="utf-8"
        )

        result = template_sync.sync_repository(self.kit, self.consumer)
        merged = (self.consumer / "tools" / "merge.sh").read_text(encoding="utf-8")

        self.assertIn("tools/merge.sh", result.updated)
        self.assertIn("b changed", merged)
        self.assertIn("f local", merged)
        self.assertIn("tools/conflict.sh", result.conflicted)

        conflict = (self.consumer / "tools" / "conflict.sh").read_text(encoding="utf-8")

        self.assertIn("<<<<<<< current", conflict)
        self.assertIn("=======", conflict)
        self.assertIn(">>>>>>> template", conflict)
        self.assertEqual(template_sync._report(result, False), 1)

    def test_sync_check_detects_drift_and_passes_after_sync(self) -> None:
        drift = template_sync.sync_repository(self.kit, self.consumer, check=True)

        self.assertIn("tools/check.sh", drift.drift)
        self.assertIn("tools/new.sh", drift.drift)
        self.assertEqual(template_sync._report(drift, True), 1)
        template_sync.sync_repository(self.kit, self.consumer)

        clean = template_sync.sync_repository(self.kit, self.consumer, check=True)

        self.assertEqual(clean.drift, [])
        self.assertEqual(template_sync._report(clean, True), 0)

    def test_init_manifest_records_managed_and_repo_owned(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            (root / "managed.txt").write_text("tools/check.sh\n", encoding="utf-8")
            (root / "owned.txt").write_text("tools/owned.sh\n", encoding="utf-8")

            result = subprocess.run(
                [
                    sys.executable,
                    str(SCRIPT),
                    "init",
                    "--root",
                    str(root),
                    "--preset",
                    PRESET,
                    "--submodule",
                    "docs/repo-kit",
                    "--revision",
                    self.rev2,
                    "--languages",
                    "rust",
                    "--managed-file",
                    str(root / "managed.txt"),
                    "--repo-owned-file",
                    str(root / "owned.txt"),
                ],
                text=True,
                capture_output=True,
                check=False,
            )

            self.assertEqual(result.returncode, 0, result.stderr)

            manifest = template_sync.load_manifest(root)

            self.assertEqual(manifest.managed, ["tools/check.sh"])
            self.assertEqual(manifest.repo_owned, ["tools/owned.sh"])
            self.assertEqual(manifest.languages, ["rust"])
            self.assertEqual(manifest.synced_ref, self.rev2)


if __name__ == "__main__":
    unittest.main()
