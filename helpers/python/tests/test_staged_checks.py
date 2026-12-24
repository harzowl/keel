#!/usr/bin/env python3
"""Tests for staged formatting and fast Rust checks."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
FORMAT_HELPER = REPO_ROOT / "helpers" / "shell" / "format.sh"
CHECK_HELPER = REPO_ROOT / "helpers" / "shell" / "check.sh"
CHECK_RUST_HELPER = REPO_ROOT / "helpers" / "shell" / "check-rust.sh"


def git(repo: Path, *args: str) -> None:
    """Run one git command in a temporary repository."""
    subprocess.run(
        ["git", "-C", str(repo), *args],
        text=True,
        capture_output=True,
        check=True,
    )


def init_repo(repo: Path) -> None:
    """Create a temporary repository with one empty initial commit."""
    repo.mkdir(parents=True, exist_ok=True)
    git(repo, "init", "-q", "-b", "main")
    git(repo, "config", "user.email", "test@example.invalid")
    git(repo, "config", "user.name", "Test")
    git(repo, "commit", "--allow-empty", "-q", "-m", "initial")


def write_executable(path: Path, text: str) -> None:
    """Write one executable test command."""
    path.write_text(text, encoding="utf-8")
    path.chmod(0o755)


class StagedFormatTests(unittest.TestCase):
    """Check that staged formatting does not touch unstaged files."""

    def test_staged_format_only_changes_staged_files(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            (repo / "staged.py").write_text("value=1\n", encoding="utf-8")
            (repo / "unstaged.py").write_text("value=1\n", encoding="utf-8")
            git(repo, "add", "staged.py")

            result = subprocess.run(
                ["sh", str(FORMAT_HELPER), "--staged"],
                cwd=repo,
                text=True,
                capture_output=True,
                check=False,
            )

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(
                (repo / "staged.py").read_text(encoding="utf-8"), "value = 1\n"
            )
            self.assertEqual(
                (repo / "unstaged.py").read_text(encoding="utf-8"), "value=1\n"
            )

    def test_staged_format_only_changes_staged_rust_files(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            (repo / "Cargo.toml").write_text(
                '[workspace]\n[workspace.package]\nedition = "2024"\n',
                encoding="utf-8",
            )
            (repo / "staged.rs").write_text("fn main(){let x=1;}\n", encoding="utf-8")
            (repo / "unstaged.rs").write_text("fn main(){let y=2;}\n", encoding="utf-8")
            git(repo, "add", "Cargo.toml", "staged.rs")

            result = subprocess.run(
                ["sh", str(FORMAT_HELPER), "--staged"],
                cwd=repo,
                text=True,
                capture_output=True,
                check=False,
            )

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(
                (repo / "staged.rs").read_text(encoding="utf-8"),
                "fn main() {\n    let x = 1;\n}\n",
            )
            self.assertEqual(
                (repo / "unstaged.rs").read_text(encoding="utf-8"),
                "fn main(){let y=2;}\n",
            )

    def test_staged_format_check_rejects_unformatted_staged_file(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            (repo / "staged.py").write_text("value=1\n", encoding="utf-8")
            git(repo, "add", "staged.py")

            result = subprocess.run(
                ["sh", str(FORMAT_HELPER), "--check", "--staged"],
                cwd=repo,
                text=True,
                capture_output=True,
                check=False,
            )

            self.assertNotEqual(result.returncode, 0)


class StagedRustCheckTests(unittest.TestCase):
    """Check fast and full Rust verification command sets."""

    def run_check(
        self, repo: Path, log: Path, *arguments: str
    ) -> subprocess.CompletedProcess[str]:
        """Run the helper with logging cargo stubs."""
        environment = os.environ.copy()
        environment["CARGO_LOG"] = str(log)
        environment["PATH"] = f"{repo / 'bin'}:{environment['PATH']}"
        environment["KEEL_IN_NIX"] = "1"

        return subprocess.run(
            ["sh", str(CHECK_RUST_HELPER), *arguments],
            cwd=repo,
            text=True,
            capture_output=True,
            check=False,
            env=environment,
        )

    def make_repo(self, repo: Path) -> Path:
        """Create a Python repository with cargo stubs and logging."""
        init_repo(repo)
        (repo / "xtask").mkdir()
        (repo / "xtask" / "Cargo.toml").write_text("", encoding="utf-8")
        (repo / "Cargo.toml").write_text("", encoding="utf-8")
        (repo / "deny.toml").write_text("", encoding="utf-8")

        binary = repo / "bin"

        binary.mkdir()

        for name in ("cargo", "cargo-deny", "cargo-machete"):
            write_executable(
                binary / name,
                f'#!/usr/bin/env sh\nprintf "%s %s\\n" "{name}" "$*" >> "$CARGO_LOG"\n',
            )

        return repo / "cargo.log"

    def test_staged_mode_skips_workspace_verification(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)
            log = self.make_repo(repo)

            result = self.run_check(repo, log, "--staged")

            self.assertEqual(result.returncode, 0, result.stderr)

            calls = log.read_text(encoding="utf-8")

            self.assertIn("cargo run --quiet --manifest-path xtask/Cargo.toml", calls)
            self.assertNotIn("clippy", calls)
            self.assertNotIn("cargo-deny", calls)
            self.assertNotIn("cargo-machete", calls)

    def test_full_mode_runs_workspace_verification(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)
            log = self.make_repo(repo)

            result = self.run_check(repo, log)

            self.assertEqual(result.returncode, 0, result.stderr)

            calls = log.read_text(encoding="utf-8")

            self.assertIn("cargo clippy --manifest-path xtask/Cargo.toml", calls)
            self.assertIn("cargo clippy --workspace --all-targets", calls)
            self.assertIn("cargo deny check", calls)
            self.assertIn("cargo machete", calls)


class LanguageGatingTests(unittest.TestCase):
    """Check that shared checks run only for active repository languages."""

    def run_check(
        self,
        repo: Path,
        log: Path,
        features: str,
        *arguments: str,
    ) -> subprocess.CompletedProcess[str]:
        """Run check.sh with stubbed feature detection and commands."""
        environment = os.environ.copy()
        environment["KEEL_IN_NIX"] = "1"
        environment["PATH"] = f"{repo / 'bin'}:{environment['PATH']}"
        environment["TEST_FEATURES"] = features
        environment["CALL_LOG"] = str(log)

        return subprocess.run(
            ["sh", str(CHECK_HELPER), *arguments],
            cwd=repo,
            text=True,
            capture_output=True,
            check=False,
            env=environment,
        )

    def make_repo(self, repo: Path, features: str) -> Path:
        """Create a repository with logging language-check stubs."""
        init_repo(repo)

        log = repo / "calls.log"
        kit = repo / "fakekeel"

        (kit / "bin").mkdir(parents=True)
        (kit / "helpers" / "shell").mkdir(parents=True)
        (kit / "helpers" / "python").mkdir(parents=True)
        (kit / "helpers" / "cpp").mkdir(parents=True)
        (repo / "bin").mkdir()
        (repo / "tools").mkdir()

        write_executable(
            kit / "bin" / "keel",
            '#!/usr/bin/env python3\nimport os\nprint(os.environ["TEST_FEATURES"])\n',
        )
        write_executable(
            kit / "helpers" / "shell" / "format.sh",
            "#!/usr/bin/env sh\nexit 0\n",
        )
        (kit / "helpers" / "python" / "hygiene.py").write_text(
            "raise SystemExit(0)\n", encoding="utf-8"
        )
        write_executable(
            kit / "helpers" / "python" / "markdown_style.py",
            "#!/usr/bin/env python3\n"
            "import os\n"
            'open(os.environ["CALL_LOG"], "a").write("markdown\\n")\n',
        )

        for name in ("statement_spacing", "documentation", "style_check"):
            write_executable(
                kit / "helpers" / "cpp" / f"{name}.py",
                "#!/usr/bin/env python3\n"
                "import os\n"
                f'open(os.environ["CALL_LOG"], "a").write("cpp-{name}\\n")\n',
            )

        for name in ("ruff", "shellcheck", "typos"):
            write_executable(
                repo / "bin" / name,
                f'#!/usr/bin/env sh\nprintf "{name}\\n" >> "$CALL_LOG"\n',
            )

        write_executable(
            repo / "tools" / "check-rust.sh",
            '#!/usr/bin/env sh\nprintf "rust\\n" >> "$CALL_LOG"\n',
        )
        (repo / ".keel.toml").write_text(
            'preset = "rust-workspace"\nsubmodule_path = "fakekeel"\n',
            encoding="utf-8",
        )

        for name in ("source.py", "source.sh", "source.c", "source.rs"):
            (repo / name).write_text("# file\n", encoding="utf-8")

        git(repo, "add", ".")

        return log

    def test_rust_repository_skips_c_python_and_shell_checks(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)
            log = self.make_repo(repo, "base rust")

            result = self.run_check(repo, log, "base rust", "--staged")

            self.assertEqual(result.returncode, 0, result.stderr)

            calls = log.read_text(encoding="utf-8")

            self.assertIn("rust", calls)
            self.assertIn("markdown", calls)
            self.assertNotIn("cpp-", calls)
            self.assertNotIn("ruff", calls)
            self.assertNotIn("shellcheck", calls)

    def test_c_repository_runs_only_c_checks(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)
            log = self.make_repo(repo, "base c")

            result = self.run_check(repo, log, "base c", "--staged")

            self.assertEqual(result.returncode, 0, result.stderr)

            calls = log.read_text(encoding="utf-8")

            self.assertIn("cpp-statement_spacing", calls)
            self.assertIn("cpp-documentation", calls)
            self.assertIn("cpp-style_check", calls)
            self.assertNotIn("rust", calls)
            self.assertNotIn("ruff", calls)
            self.assertNotIn("shellcheck", calls)


class NixReexecTests(unittest.TestCase):
    """Check staged flags survive the Nix shell re-exec."""

    def run_reexec(self, helper: Path) -> str:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)

            init_repo(repo)
            (repo / "flake.nix").write_text("{}\n", encoding="utf-8")

            binary = repo / "bin"

            binary.mkdir()

            log = repo / "nix.log"

            write_executable(
                binary / "nix",
                '#!/usr/bin/env sh\nprintf "%s\\n" "$*" >> "$NIX_LOG"\n',
            )

            environment = os.environ.copy()

            environment.pop("IN_NIX_SHELL", None)
            environment.pop("KEEL_IN_NIX", None)

            environment["NIX_LOG"] = str(log)
            environment["PATH"] = f"{binary}:{environment['PATH']}"

            result = subprocess.run(
                ["sh", str(helper), "--staged"],
                cwd=repo,
                text=True,
                capture_output=True,
                check=False,
                env=environment,
            )

            self.assertEqual(result.returncode, 0, result.stderr)

            return log.read_text(encoding="utf-8")

    def test_check_preserves_staged_flag_across_reexec(self) -> None:
        self.assertIn("--staged", self.run_reexec(CHECK_HELPER))

    def test_check_rust_preserves_staged_flag_across_reexec(self) -> None:
        self.assertIn("--staged", self.run_reexec(CHECK_RUST_HELPER))


if __name__ == "__main__":
    unittest.main()
