#!/usr/bin/env python3
"""Tests for consumer discovery and rollout verification."""

from __future__ import annotations

import base64
import subprocess
import sys
import tempfile
import unittest
import urllib.parse
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import consumer_rollout  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[3]
HELPER = REPO_ROOT / "helpers" / "shell" / "repo-kit"
OLD = "a" * 40
NEW = "b" * 40


def file_content(text: str) -> dict[str, Any]:
    """Return a GitHub contents API file payload."""
    return {
        "type": "file",
        "content": base64.b64encode(text.encode("utf-8")).decode("ascii"),
    }


def fake_transport(routes: dict[str, Any]) -> consumer_rollout.Transport:
    """Return a transport serving fixed responses by request path and query."""

    def transport(method: str, url: str, headers: dict[str, str]) -> tuple[int, Any]:
        parsed = urllib.parse.urlparse(url)
        key = parsed.path + (f"?{parsed.query}" if parsed.query else "")

        if method == "GET" and key in routes:
            return 200, routes[key]

        return 404, {"message": "Not Found"}

    return transport


def client(routes: dict[str, Any]) -> consumer_rollout.GitHubClient:
    """Return an API client backed by fixed routes."""
    return consumer_rollout.GitHubClient(transport=fake_transport(routes))


class DiscoveryTests(unittest.TestCase):
    """Check discovery from submodules and shared caller workflows."""

    def setUp(self) -> None:
        self.routes: dict[str, Any] = {
            "/users/example/repos?per_page=100&page=1": [
                {"full_name": "example/repo-kit", "archived": False},
                {"full_name": "example/alpha", "archived": False},
                {"full_name": "example/beta", "archived": False},
                {"full_name": "harzowl/old", "archived": True},
                {"full_name": "harzowl/unrelated", "archived": False},
            ],
            "/repos/example/alpha/contents/docs/repo-kit?ref=main": {
                "type": "submodule",
                "sha": OLD,
            },
            "/repos/example/alpha/contents/.github/workflows?ref=main": [
                {"type": "file", "name": "format.yml"},
                {"type": "file", "name": "lint.yml"},
            ],
            "/repos/example/alpha/contents/.github/workflows/format.yml?ref=main": (
                file_content(
                    "uses: harzowl/repo-kit/.github/workflows/format.yml@" + OLD
                )
            ),
            "/repos/example/alpha/contents/.github/workflows/lint.yml?ref=main": (
                file_content("uses: harzowl/repo-kit/.github/workflows/lint.yml@" + OLD)
            ),
            "/repos/example/beta/contents/.github/workflows?ref=main": [
                {"type": "file", "name": "tests.yml"}
            ],
            "/repos/example/beta/contents/.github/workflows/tests.yml?ref=main": (
                file_content(
                    "uses: harzowl/repo-kit/.github/workflows/tests.yml@" + NEW
                )
            ),
        }

    def test_discovers_submodule_and_workflow_only_consumers(self) -> None:
        consumers = consumer_rollout.discover_consumers(
            client(self.routes), owner="example", source="example/repo-kit"
        )
        names = [consumer.repository for consumer in consumers]

        self.assertEqual(names, ["example/alpha", "example/beta"])
        self.assertEqual(consumers[0].submodule, "docs/repo-kit")
        self.assertEqual(consumers[0].pin, OLD)
        self.assertEqual(
            consumers[0].workflows,
            (("format.yml", OLD), ("lint.yml", OLD)),
        )
        self.assertIsNone(consumers[1].submodule)
        self.assertEqual(consumers[1].workflows, (("tests.yml", NEW),))

    def test_reports_pin_status_and_table(self) -> None:
        consumers = consumer_rollout.discover_consumers(
            client(self.routes), owner="example", source="example/repo-kit"
        )
        table = consumer_rollout.format_consumers(consumers, NEW)

        self.assertIn("example/alpha", table)
        self.assertIn("behind", table)
        self.assertIn("example/beta", table)
        self.assertIn("current", table)
        self.assertIn("format, lint", table)

    def test_json_consumer_rows_include_workflows_and_status(self) -> None:
        consumers = consumer_rollout.discover_consumers(
            client(self.routes), owner="example", source="example/repo-kit"
        )
        rows = consumer_rollout.consumer_json(consumers, NEW)

        self.assertEqual(rows[0]["pin"], OLD)
        self.assertEqual(rows[0]["pin_status"], "behind")
        self.assertEqual(rows[0]["workflows"], ["format", "lint"])
        self.assertEqual(rows[1]["pin_status"], "current")


class RolloutCheckTests(unittest.TestCase):
    """Check coverage tracking and rollout issue drafts."""

    def consumers(self) -> list[consumer_rollout.Consumer]:
        """Return a fixed pair of consumers."""
        return [
            consumer_rollout.Consumer(
                "example/alpha", "main", "docs/repo-kit", OLD, ()
            ),
            consumer_rollout.Consumer("example/beta", "main", None, None, ()),
        ]

    def test_accepts_closed_issue_and_not_applicable_note(self) -> None:
        routes = {
            "/repos/example/repo-kit/issues/99": {
                "body": "Rollout: https://github.com/example/alpha/issues/5"
            },
            "/repos/example/repo-kit/issues/99/comments?per_page=100&page=1": [
                {"body": "- `beta` not applicable: no matching surface"}
            ],
            "/repos/example/alpha/issues/5": {"state": "closed"},
        }
        statuses = consumer_rollout.rollout_statuses(
            client(routes), self.consumers(), 99, source="example/repo-kit"
        )

        self.assertEqual(
            [status.state for status in statuses],
            ["covered", "covered"],
        )

    def test_reports_pending_and_missing_rollout_coverage(self) -> None:
        routes = {
            "/repos/example/repo-kit/issues/99": {
                "body": "Rollout: https://github.com/example/alpha/issues/7"
            },
            "/repos/example/repo-kit/issues/99/comments?per_page=100&page=1": [],
            "/repos/example/alpha/issues/7": {"state": "open"},
        }
        statuses = consumer_rollout.rollout_statuses(
            client(routes), self.consumers(), 99, source="example/repo-kit"
        )
        rendered = consumer_rollout.format_statuses(statuses)

        self.assertEqual(statuses[0].state, "pending")
        self.assertEqual(statuses[1].state, "missing")
        self.assertIn("example/alpha: pending", rendered)
        self.assertIn("example/beta: missing", rendered)

    def test_draft_contains_rule_issue_examples_and_not_applicable_option(self) -> None:
        draft = consumer_rollout.rollout_draft(
            "rules/general/working-style.md#one-edit-point",
            "https://github.com/example/repo-kit/issues/60",
            ["src/owner.rs:12 - defines the keys"],
            consumer="example/alpha",
        )

        self.assertIn("Canonical rule: rules/general/working-style.md", draft)
        self.assertIn("https://github.com/example/repo-kit/issues/60", draft)
        self.assertIn("src/owner.rs:12 - defines the keys", draft)
        self.assertIn("illustrative, not exhaustive", draft)
        self.assertIn("scan the entire repository", draft)
        self.assertIn("not applicable", draft)
        self.assertIn("for `example/alpha`", draft)


class ScanTests(unittest.TestCase):
    """Check the local surface inventory scan and helper dispatch."""

    def test_scan_emits_stable_example_inventory(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            (root / "src").mkdir()
            (root / "src" / "owner.rs").write_text(
                'const KEYS: &[&str] = &["alpha", "beta"];\nfn plain() {}\n',
                encoding="utf-8",
            )
            (root / "README.md").write_text(
                "alpha appears here too\n", encoding="utf-8"
            )

            matches = consumer_rollout.scan_repository(
                root,
                [__import__("re").compile(r"KEYS|alpha")],
                ["src/*.rs"],
            )

            self.assertEqual(
                matches,
                ['- src/owner.rs:1 - const KEYS: &[&str] = &["alpha", "beta"];'],
            )

    def test_shell_helper_dispatches_rollout_scan(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            (root / "note.txt").write_text("owner helper needed\n", encoding="utf-8")

            result = subprocess.run(
                [
                    "sh",
                    str(HELPER),
                    "rollout",
                    "scan",
                    "--root",
                    str(root),
                    "--pattern",
                    "owner",
                ],
                text=True,
                capture_output=True,
                check=False,
            )

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("- note.txt:1 - owner helper needed", result.stdout)

    def test_cli_renders_draft(self) -> None:
        result = subprocess.run(
            [
                sys.executable,
                str(REPO_ROOT / "helpers" / "python" / "consumer_rollout.py"),
                "rollout",
                "draft",
                "--rule",
                "rules/general/example.md",
                "--issue",
                "https://github.com/example/repo-kit/issues/1",
            ],
            text=True,
            capture_output=True,
            check=False,
        )

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Canonical rule: rules/general/example.md", result.stdout)
        self.assertIn("not applicable", result.stdout)


if __name__ == "__main__":
    unittest.main()
