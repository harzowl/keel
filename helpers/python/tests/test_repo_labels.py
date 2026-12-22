import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from repo_labels import (
    SHARED_LABELS,
    ConfigError,
    GitHubClient,
    GitHubError,
    Label,
    LabelConfig,
    effective_labels,
    load_config,
    main,
    plan_changes,
)


class FakeTransport:
    def __init__(self, pages=None, status=200):
        self.pages = list(pages or [])
        self.status = status
        self.requests = []

    def __call__(self, method, url, headers, payload):
        self.requests.append(
            (
                method,
                url,
                headers,
                json.loads(payload.decode("utf-8")) if payload else None,
            )
        )

        if self.status >= 400:
            return self.status, {"message": "API failure"}

        if method == "GET":
            if self.pages:
                return 200, self.pages.pop(0)

            return 200, []

        if method == "DELETE":
            return 204, None

        return 201 if method == "POST" else 200, {}


def shared_payload():
    return [
        {
            "name": label.name,
            "color": label.color,
            "description": label.description,
        }
        for label in SHARED_LABELS
    ]


class SharedLabelTests(unittest.TestCase):
    def test_shared_fixed_labels(self):
        names = {label.name for label in SHARED_LABELS}

        self.assertEqual(
            names,
            {
                "ci:run",
                "scope:build",
                "scope:documentation",
                "type:bug",
                "type:enhancement",
                "wayfinder:grilling",
                "wayfinder:map",
                "wayfinder:prototype",
                "wayfinder:research",
                "wayfinder:task",
            },
        )


class ConfigTests(unittest.TestCase):
    def test_missing_config_is_empty(self):
        with tempfile.TemporaryDirectory() as directory:
            config = load_config(Path(directory) / "labels.toml")

        self.assertEqual(config, LabelConfig())

    def test_valid_extras_load_and_normalize(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "labels.toml"

            path.write_text(
                "[[extra]]\n"
                'name = "type:example"\n'
                'description = "Example type"\n'
                'color = "A2EEEF"\n'
                "\n"
                "[[extra]]\n"
                'name = "scope:example"\n'
                'description = "Scope: example"\n'
                'color = "6c757d"\n',
                encoding="utf-8",
            )

            config = load_config(path)

        self.assertEqual(
            config.extras,
            (
                Label("type:example", "a2eeef", "Example type"),
                Label("scope:example", "6c757d", "Scope: example"),
            ),
        )
        self.assertEqual(len(effective_labels(config)), len(SHARED_LABELS) + 2)

    def test_invalid_extras_are_rejected(self):
        invalid_configs = {
            "wrong_prefix": '[[extra]]\nname = "bug:x"\ndescription = "x"\ncolor = "abc123"\n',
            "baseline_override": '[[extra]]\nname = "type:bug"\ndescription = "x"\ncolor = "abc123"\n',
            "bad_color": '[[extra]]\nname = "scope:x"\ndescription = "x"\ncolor = "#fff"\n',
            "empty_description": '[[extra]]\nname = "scope:x"\ndescription = " "\ncolor = "abc123"\n',
            "unknown_key": '[[extra]]\nname = "scope:x"\ndescription = "x"\ncolor = "abc123"\nextra = true\n',
            "duplicate": (
                '[[extra]]\nname = "scope:x"\ndescription = "x"\ncolor = "abc123"\n'
                '\n[[extra]]\nname = "scope:x"\ndescription = "y"\ncolor = "abcdef"\n'
            ),
            "unknown_section": "[other]\nvalue = 1\n",
        }

        for name, text in invalid_configs.items():
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "labels.toml"

                path.write_text(text, encoding="utf-8")

                with self.assertRaises(ConfigError):
                    load_config(path)


class PlanTests(unittest.TestCase):
    def test_matching_labels_produce_no_changes(self):
        changes = plan_changes(list(SHARED_LABELS), SHARED_LABELS)

        self.assertFalse(changes.has_changes)

    def test_missing_extra_update_and_delete_are_planned(self):
        existing = [
            Label("type:bug", "000000", "Something is broken"),
            Label("good first issue", "7057ff", "Good for newcomers"),
            Label("type:enhancement", "0e8a16", "Improvement or new capability"),
        ]
        allowed = SHARED_LABELS + (Label("scope:example", "6c757d", "Scope: example"),)

        changes = plan_changes(existing, allowed)

        self.assertIn(
            Label("type:bug", "d73a4a", "Something is broken"), changes.update
        )
        self.assertIn(
            Label("scope:example", "6c757d", "Scope: example"), changes.create
        )
        self.assertIn("good first issue", changes.delete)

    def test_null_description_matches_empty_description(self):
        existing = [
            Label(label.name, label.color, label.description) for label in SHARED_LABELS
        ]
        changes = plan_changes(existing, SHARED_LABELS)

        self.assertFalse(changes.has_changes)

    def test_colors_compare_case_insensitively(self):
        existing = [
            Label(label.name, label.color.upper(), label.description)
            for label in SHARED_LABELS
        ]
        changes = plan_changes(existing, SHARED_LABELS)

        self.assertFalse(changes.has_changes)


class GitHubClientTests(unittest.TestCase):
    def test_list_labels_paginates(self):
        page_one = shared_payload() + [
            {
                "name": f"scope:filler-{index}",
                "color": "6c757d",
                "description": "Filler",
            }
            for index in range(100 - len(SHARED_LABELS))
        ]
        page_two = [
            {
                "name": "extra:one",
                "color": "ABCDEF",
                "description": None,
            }
        ]
        transport = FakeTransport(pages=[page_one, page_two])
        client = GitHubClient("secret-token", "owner/repo", transport=transport)

        labels = client.list_labels()

        self.assertEqual(len(labels), 101)
        self.assertEqual(labels[-1], Label("extra:one", "abcdef", ""))

        get_requests = [
            request for request in transport.requests if request[0] == "GET"
        ]

        self.assertEqual(len(get_requests), 2)
        self.assertIn("page=1", get_requests[0][1])
        self.assertIn("page=2", get_requests[1][1])
        self.assertEqual(get_requests[0][2]["Authorization"], "Bearer secret-token")

    def test_mutations_use_encoded_urls_and_payloads(self):
        transport = FakeTransport()
        client = GitHubClient("token", "owner/repo", transport=transport)
        label = Label("scope:example", "6c757d", "Scope: example")

        client.create_label(label)
        client.update_label(label)
        client.delete_label(label.name)

        methods = [request[0] for request in transport.requests]

        self.assertEqual(methods, ["POST", "PATCH", "DELETE"])
        self.assertEqual(
            transport.requests[0][3],
            {
                "name": "scope:example",
                "color": "6c757d",
                "description": "Scope: example",
            },
        )
        self.assertIn("scope%3Aexample", transport.requests[1][1])
        self.assertEqual(
            transport.requests[1][3],
            {"color": "6c757d", "description": "Scope: example"},
        )

    def test_api_error_does_not_expose_token(self):
        transport = FakeTransport(status=401)
        client = GitHubClient("super-secret-token", "owner/repo", transport=transport)

        with self.assertRaises(GitHubError) as caught:
            client.list_labels()

        self.assertNotIn("super-secret-token", str(caught.exception))


class CommandLineTests(unittest.TestCase):
    def run_main(self, argv, env=None):
        stdout = io.StringIO()
        stderr = io.StringIO()

        with (
            mock.patch.dict("os.environ", env or {}, clear=True),
            contextlib.redirect_stdout(stdout),
            contextlib.redirect_stderr(stderr),
        ):
            status = main(argv)

        return status, stdout.getvalue(), stderr.getvalue()

    def test_validate_config_command(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "labels.toml"

            path.write_text("", encoding="utf-8")

            status, stdout, _ = self.run_main(
                ["validate-config", "--config", str(path)]
            )

        self.assertEqual(status, 0)
        self.assertEqual(stdout, "labels config: ok\n")

    def test_config_error_returns_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "labels.toml"

            path.write_text("[other]\nx = 1\n", encoding="utf-8")

            status, _, stderr = self.run_main(
                ["validate-config", "--config", str(path)]
            )

        self.assertEqual(status, 1)
        self.assertIn("unknown config section", stderr)

    def test_check_reports_drift_without_mutating(self):
        with tempfile.TemporaryDirectory() as directory:
            config_path = Path(directory) / "labels.toml"

            config_path.write_text("", encoding="utf-8")

            client = mock.Mock()
            client.list_labels.return_value = [
                Label("type:bug", "d73a4a", "Something is broken"),
                Label("legacy", "abcdef", "Old label"),
            ]

            with mock.patch("repo_labels.GitHubClient", return_value=client):
                status, _, stderr = self.run_main(
                    [
                        "check",
                        "--config",
                        str(config_path),
                        "--repo",
                        "owner/repo",
                    ],
                    env={"GITHUB_TOKEN": "secret-token"},
                )

        self.assertEqual(status, 1)
        self.assertIn("disallowed label 'legacy'", stderr)
        client.create_label.assert_not_called()
        client.delete_label.assert_not_called()

    def test_sync_requires_apply_and_applies_changes(self):
        with tempfile.TemporaryDirectory() as directory:
            config_path = Path(directory) / "labels.toml"

            config_path.write_text("", encoding="utf-8")

            client = mock.Mock()
            client.list_labels.return_value = [
                Label("legacy", "abcdef", "Old label"),
            ]

            with mock.patch("repo_labels.GitHubClient", return_value=client):
                dry_status, _, dry_stderr = self.run_main(
                    ["sync", "--config", str(config_path), "--repo", "owner/repo"],
                    env={"GITHUB_TOKEN": "secret-token"},
                )
                apply_status, apply_stdout, _ = self.run_main(
                    [
                        "sync",
                        "--config",
                        str(config_path),
                        "--repo",
                        "owner/repo",
                        "--apply",
                    ],
                    env={"GITHUB_TOKEN": "secret-token"},
                )

        self.assertEqual(dry_status, 1)
        self.assertIn("would create label", dry_stderr)
        self.assertNotIn("secret-token", dry_stderr)
        self.assertEqual(apply_status, 0)
        self.assertIn("created label", apply_stdout)
        self.assertIn("deleted label 'legacy'", apply_stdout)
        self.assertEqual(client.create_label.call_count, len(SHARED_LABELS))
        client.delete_label.assert_called_once_with("legacy")

    def test_missing_token_returns_usage_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            config_path = Path(directory) / "labels.toml"

            config_path.write_text("", encoding="utf-8")

            status, _, stderr = self.run_main(
                ["check", "--config", str(config_path), "--repo", "owner/repo"]
            )

        self.assertEqual(status, 2)
        self.assertIn("GITHUB_TOKEN", stderr)


if __name__ == "__main__":
    unittest.main()
