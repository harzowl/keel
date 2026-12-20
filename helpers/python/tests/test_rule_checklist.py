#!/usr/bin/env python3
"""Tests for the rule checklist generator and agent reminder."""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import rule_checklist  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[3]
REMINDER = REPO_ROOT / "helpers" / "shell" / "agent-reminder.sh"
SHARED_CHECK = REPO_ROOT / "helpers" / "shell" / "check.sh"
TEMPLATE_CHECK = (
    REPO_ROOT / "presets" / "rust-workspace" / "templates" / "tools" / "check.sh"
)


def write_executable(path: Path, content: str) -> None:
    """Write one executable script."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    path.chmod(0o755)


class RuleChecklistTests(unittest.TestCase):
    """Check deterministic heading extraction and document discovery."""

    def test_generates_deterministic_checklist(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            (root / "rules" / "general").mkdir(parents=True)
            (root / "AGENTS.md").write_text(
                "# Agent entry\n\n## Self-hosting\n", encoding="utf-8"
            )
            (root / "rules" / "general" / "a.md").write_text(
                "# Title\n\n## Rule one\n\n"
                "```md\n## Not a heading\n```\n\n"
                "### Rule `two`\n",
                encoding="utf-8",
            )

            first = rule_checklist.checklist(root, [])
            second = rule_checklist.checklist(root, [])

            self.assertEqual(first, second)
            self.assertEqual(
                first,
                [
                    "- [ ] AGENTS.md: Agent entry",
                    "- [ ] AGENTS.md: Self-hosting",
                    "- [ ] rules/general/a.md: Title",
                    "- [ ] rules/general/a.md: Rule one",
                    "- [ ] rules/general/a.md: Rule two",
                ],
            )

    def test_discovers_consumer_rules_and_explicit_local_documents(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            shared = root / "docs" / "repo-kit" / "rules" / "general"
            local = root / "docs" / "agents"

            shared.mkdir(parents=True)
            local.mkdir(parents=True)
            (shared / "protocol.md").write_text("# Protocol\n", encoding="utf-8")
            (local / "README.md").write_text(
                "# Local rules\n\n## Game facts\n", encoding="utf-8"
            )

            result = rule_checklist.checklist(root, [Path("docs/agents/README.md")])

            self.assertEqual(
                result,
                [
                    "- [ ] docs/agents/README.md: Local rules",
                    "- [ ] docs/agents/README.md: Game facts",
                    "- [ ] docs/repo-kit/rules/general/protocol.md: Protocol",
                ],
            )


class AgentReminderTests(unittest.TestCase):
    """Check the reminder text and template check script behavior."""

    def test_reminder_requires_final_checklist_and_retry(self) -> None:
        result = subprocess.run(
            ["sh", str(REMINDER)],
            text=True,
            capture_output=True,
            check=False,
        )

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Agent reminder: automated checks passed.", result.stdout)
        self.assertIn("This review is mandatory", result.stdout)
        self.assertIn("do not use a workaround to skip it", result.stdout)
        self.assertIn("- [x]", result.stdout)
        self.assertIn("- [ ]", result.stdout)
        self.assertIn("fix it, retry, and go through all rules again", result.stdout)

    def make_template_repo(self, root: Path, fail: bool) -> None:
        """Create a minimal repository for the template check script."""
        subprocess.run(
            ["git", "-C", str(root), "init", "-q", "-b", "main"],
            check=True,
            capture_output=True,
        )
        (root / "tools").mkdir(parents=True)

        template = TEMPLATE_CHECK.read_text(encoding="utf-8").replace(
            "{{REPO_KIT_PATH}}", "docs/repo-kit"
        )

        (root / "tools" / "check.sh").write_text(template, encoding="utf-8")
        write_executable(
            root / "tools" / "format.sh",
            "#!/usr/bin/env sh\nexit 0\n",
        )
        write_executable(
            root / "docs" / "repo-kit" / "helpers" / "shell" / "check.sh",
            SHARED_CHECK.read_text(encoding="utf-8"),
        )
        write_executable(
            root / "docs" / "repo-kit" / "helpers" / "shell" / "format.sh",
            "#!/usr/bin/env sh\nexit 0\n",
        )

        for relative in (
            "docs/repo-kit/helpers/python/hygiene.py",
            "docs/repo-kit/helpers/cpp/statement_spacing.py",
            "docs/repo-kit/helpers/cpp/documentation.py",
            "docs/repo-kit/helpers/cpp/style_check.py",
        ):
            target = root / relative

            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text("", encoding="utf-8")

        write_executable(
            root / "docs" / "repo-kit" / "helpers" / "shell" / "agent-reminder.sh",
            REMINDER.read_text(encoding="utf-8"),
        )

        if fail:
            write_executable(
                root / "tools" / "check-rust.sh",
                "#!/usr/bin/env sh\nexit 1\n",
            )

    def test_template_check_prints_reminder_on_success(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            self.make_template_repo(root, fail=False)

            result = subprocess.run(
                ["sh", str(root / "tools" / "check.sh")],
                cwd=root,
                text=True,
                capture_output=True,
                check=False,
            )

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("Agent reminder: automated checks passed.", result.stdout)

    def test_template_check_omits_reminder_on_failure(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            self.make_template_repo(root, fail=True)

            result = subprocess.run(
                ["sh", str(root / "tools" / "check.sh")],
                cwd=root,
                text=True,
                capture_output=True,
                check=False,
            )

            self.assertNotEqual(result.returncode, 0)
            self.assertNotIn("Agent reminder:", result.stdout)


if __name__ == "__main__":
    unittest.main()
