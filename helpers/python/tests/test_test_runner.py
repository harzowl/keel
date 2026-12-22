#!/usr/bin/env python3
"""Tests for the shared pre-push test runner."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
TEST_HELPER = REPO_ROOT / "helpers" / "shell" / "test.sh"


class TestRunnerTests(unittest.TestCase):
    """Check local test hook execution."""

    def init_repository(self, root: Path) -> None:
        subprocess.run(["git", "init", "-q"], cwd=root, check=True)

    def run_helper(self, root: Path) -> subprocess.CompletedProcess[str]:
        environment = os.environ.copy()
        environment["REPO_KIT_IN_NIX"] = "1"

        return subprocess.run(
            [str(TEST_HELPER)],
            cwd=root,
            text=True,
            capture_output=True,
            check=False,
            env=environment,
        )

    def test_runs_local_test_hooks_in_name_order(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            self.init_repository(root)

            hooks = root / ".repo-kit" / "tests.d"

            hooks.mkdir(parents=True)

            (hooks / "10-first.sh").write_text(
                "#!/usr/bin/env sh\nprintf 'first\\n' >> hook.log\n",
                encoding="utf-8",
            )

            (hooks / "20-second.sh").write_text(
                "#!/usr/bin/env sh\nprintf 'second\\n' >> hook.log\n",
                encoding="utf-8",
            )

            result = self.run_helper(root)

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(
                (root / "hook.log").read_text(encoding="utf-8").splitlines(),
                ["first", "second"],
            )

    def test_failing_local_test_hook_fails_the_runner(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)

            self.init_repository(root)

            hooks = root / ".repo-kit" / "tests.d"

            hooks.mkdir(parents=True)

            failing = hooks / "10-fail.sh"

            failing.write_text("#!/usr/bin/env sh\nexit 3\n", encoding="utf-8")
            failing.chmod(0o755)

            result = self.run_helper(root)

            self.assertNotEqual(result.returncode, 0)


if __name__ == "__main__":
    unittest.main()
