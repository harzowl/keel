#!/usr/bin/env python3
"""Tests for the Keel feature/config CLI."""

from __future__ import annotations

import json
import os
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
KEEL = REPO_ROOT / "bin" / "keel"


def git(repo: Path, *args: str) -> None:
    """Run one git command in a test repository."""
    subprocess.run(
        ["git", "-C", str(repo), *args],
        text=True,
        capture_output=True,
        check=True,
    )


def init_repo(repo: Path) -> None:
    """Create a temporary git repository."""
    repo.mkdir(parents=True, exist_ok=True)
    git(repo, "init", "-q", "-b", "main")
    git(repo, "config", "user.email", "test@example.invalid")
    git(repo, "config", "user.name", "Test")


def run_keel(
    repo: Path, *args: str, env: dict[str, str] | None = None
) -> subprocess.CompletedProcess[str]:
    """Run the Keel CLI in a repository."""
    environment = os.environ.copy()

    if env:
        environment.update(env)

    return subprocess.run(
        ["python3", str(KEEL), *args],
        cwd=repo,
        text=True,
        capture_output=True,
        check=False,
        env=environment,
    )


class KeelLifecycleTests(unittest.TestCase):
    """Check init, feature reconciliation and drift detection."""

    def test_empty_repo_init_adds_config_hooks_and_state(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)

            result = run_keel(
                repo,
                "init",
                "--non-interactive",
                "--yes",
                "--keel-path",
                "docs/keel",
            )

            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
            self.assertTrue((repo / ".keel" / "config.toml").exists())
            self.assertTrue((repo / ".keel" / "state.toml").exists())
            self.assertTrue((repo / ".githooks" / "pre-commit").exists())
            self.assertTrue((repo / ".githooks" / "pre-push").exists())

            pre_merge = repo / ".githooks" / "pre-merge-commit"

            self.assertTrue(pre_merge.exists())
            self.assertTrue(os.access(pre_merge, os.X_OK))
            self.assertIn("rebase", pre_merge.read_text(encoding="utf-8"))
            self.assertIn(
                "MERGE_HEAD",
                (repo / ".githooks" / "pre-commit").read_text(encoding="utf-8"),
            )

            merge_hook = subprocess.run(
                [str(pre_merge)],
                cwd=repo,
                text=True,
                capture_output=True,
                check=False,
            )

            self.assertNotEqual(merge_hook.returncode, 0)
            self.assertIn("rebase", merge_hook.stderr)

            check = run_keel(repo, "check", "--color", "never")

            self.assertEqual(check.returncode, 0, check.stdout + check.stderr)

    def test_features_prints_active_feature_ids(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            (repo / "Cargo.toml").write_text(
                "[workspace]\nmembers = []\n", encoding="utf-8"
            )
            (repo / "source.c").write_text("int value;\n", encoding="utf-8")

            result = run_keel(repo, "features")

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout.strip().split(), ["base", "c", "rust"])

    def test_rust_requires_facade_and_python_is_added_and_removed(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            (repo / "Cargo.toml").write_text(
                "[workspace]\nmembers = []\n", encoding="utf-8"
            )

            missing = run_keel(
                repo,
                "init",
                "--non-interactive",
                "--yes",
                "--keel-path",
                "docs/keel",
            )

            self.assertNotEqual(missing.returncode, 0)
            self.assertIn("facade_package", missing.stdout)

            initialized = run_keel(
                repo,
                "init",
                "--non-interactive",
                "--facade",
                "demo",
                "--keel-path",
                "docs/keel",
            )

            self.assertEqual(
                initialized.returncode, 0, initialized.stdout + initialized.stderr
            )
            self.assertTrue((repo / "rust-toolchain.toml").exists())

            overrides = tomllib.loads(
                (repo / ".keel" / "config.toml").read_text(encoding="utf-8")
            )

            self.assertEqual(
                overrides["checks"]["rust"]["workspace"]["package"]["facade_package"],
                "demo",
            )

            (repo / "script.py").write_text("x=1\n", encoding="utf-8")

            added = run_keel(repo, "apply")

            self.assertEqual(added.returncode, 0, added.stdout + added.stderr)
            self.assertTrue((repo / "ruff.toml").exists())

            state = tomllib.loads(
                (repo / ".keel" / "state.toml").read_text(encoding="utf-8")
            )

            self.assertIn("python", state["features"])

            (repo / "script.py").unlink()

            removed = run_keel(repo, "apply")

            self.assertEqual(removed.returncode, 0, removed.stdout + removed.stderr)
            self.assertFalse((repo / "ruff.toml").exists())

            state = tomllib.loads(
                (repo / ".keel" / "state.toml").read_text(encoding="utf-8")
            )

            self.assertNotIn("python", state["features"])

    def test_check_finds_missing_and_modified_generated_files(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            (repo / "Cargo.toml").write_text(
                "[workspace]\nmembers = []\n", encoding="utf-8"
            )
            run_keel(
                repo,
                "init",
                "--non-interactive",
                "--facade",
                "demo",
                "--keel-path",
                "docs/keel",
            )

            (repo / "rust-toolchain.toml").unlink()

            missing = run_keel(repo, "check", "--color", "never")

            self.assertNotEqual(missing.returncode, 0)
            self.assertIn("[CRITICAL]", missing.stdout)
            self.assertIn("rust-toolchain.toml", missing.stdout)

            repaired = run_keel(repo, "apply")

            self.assertEqual(repaired.returncode, 0, repaired.stdout)

            (repo / "deny.toml").write_text("# local edit\n", encoding="utf-8")

            modified = run_keel(repo, "apply", "--color", "never")

            self.assertNotEqual(modified.returncode, 0)
            self.assertIn("modified locally", modified.stdout)
            self.assertEqual(
                (repo / "deny.toml").read_text(encoding="utf-8"), "# local edit\n"
            )


class KeelConfigAndDiagnosticsTests(unittest.TestCase):
    """Check config inheritance, local checks, severity colors and output."""

    def make_initialized(self, repo: Path) -> None:
        """Initialize a Rust repository with a facade override."""
        init_repo(repo)
        (repo / "Cargo.toml").write_text(
            "[workspace]\nmembers = []\n", encoding="utf-8"
        )

        result = run_keel(
            repo,
            "init",
            "--non-interactive",
            "--facade",
            "demo",
            "--keel-path",
            "docs/keel",
        )

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_overrides_merge_over_builtin_defaults(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            self.make_initialized(repo)
            (repo / ".keel" / "config.toml").write_text(
                "schema = 1\n"
                "[checks.rust.workspace.package]\n"
                'facade_package = "demo"\n'
                "[checks.rust]\n"
                'directory_layout_extensions = [".rs"]\n'
                "[checks.severity.rust]\n"
                'naming = "warning"\n',
                encoding="utf-8",
            )

            result = run_keel(repo, "config", "dump", "--effective")

            self.assertEqual(result.returncode, 0, result.stderr)

            effective = tomllib.loads(result.stdout)

            self.assertEqual(effective["checks"]["max_file_lines"], 400)
            self.assertEqual(
                effective["checks"]["rust"]["directory_layout_extensions"], [".rs"]
            )
            self.assertEqual(
                effective["checks"]["severity"]["rust"]["naming"], "warning"
            )

    def test_unknown_config_key_is_critical(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            self.make_initialized(repo)

            with (repo / ".keel" / "config.toml").open("a", encoding="utf-8") as handle:
                handle.write("[checks]\nunknown_setting = true\n")

            result = run_keel(repo, "check", "--color", "never")

            self.assertNotEqual(result.returncode, 0)
            self.assertIn("unknown setting", result.stdout)

    def test_local_check_jsonl_severity_colors_and_suggestions(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            self.make_initialized(repo)

            script = repo / "check.py"

            script.write_text(
                "import json\n"
                "for severity, problem, suggestion in [\n"
                '    ("suggestion", "slot_1 uses a numeric counter suffix.", "Rename it to first_slot."),\n'
                '    ("warning", "File is long.", "Split by responsibility."),\n'
                '    ("critical", "Reference is stale.", "Run the generator."),\n'
                "]:\n"
                '    print(json.dumps({"severity": severity, "problem": problem, "suggestion": suggestion, "path": "demo.txt", "line": 1}))\n'
                "raise SystemExit(1)\n",
                encoding="utf-8",
            )

            with (repo / ".keel" / "config.toml").open("a", encoding="utf-8") as handle:
                handle.write(
                    "[[checks.local_checks]]\n"
                    'id = "local.demo"\n'
                    'name = "Demo"\n'
                    'command = ["python3", "check.py"]\n'
                    'severity = "suggestion"\n'
                    'format = "jsonl"\n'
                    'problem = "Demo failed."\n'
                    'suggestion = "Fix the demo check."\n'
                )

            colored = run_keel(repo, "verify", "--color", "always")

            self.assertNotEqual(colored.returncode, 0)
            self.assertIn("\033[34m[SUGGESTION]\033[0m", colored.stdout)
            self.assertIn("\033[33m[WARNING]\033[0m", colored.stdout)
            self.assertIn("\033[31m[CRITICAL]\033[0m", colored.stdout)
            self.assertIn("Try: Rename it to first_slot.", colored.stdout)

            json_result = run_keel(repo, "verify", "--format", "json")

            self.assertNotEqual(json_result.returncode, 0)

            findings = json.loads(json_result.stdout)

            self.assertEqual(
                [finding["severity"] for finding in findings],
                ["suggestion", "warning", "critical"],
            )
            self.assertNotIn("\033[", json_result.stdout)
            self.assertTrue(all(finding["suggestion"] for finding in findings))


if __name__ == "__main__":
    unittest.main()
