#!/usr/bin/env python3
"""Discover consumer repositories and verify rule rollout coverage."""

from __future__ import annotations

import argparse
import base64
import fnmatch
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

DEFAULT_OWNER = "harzowl"
DEFAULT_SOURCE = "harzowl/repo-kit"
SUBMODULE_PATHS = ("docs/repo-kit", "docs/agent-rules")
SKIPPED_DIRECTORIES = {".git", "target", "__pycache__", ".ruff_cache", "node_modules"}
WORKFLOW_PATTERN = re.compile(
    r"harzowl/(?:repo-kit|agent-rules)/\.github/workflows/([^@\s]+)@([0-9a-f]{40})"
)
NOT_APPLICABLE_PATTERN = re.compile(r"not[- ]applicable", re.IGNORECASE)

Transport = Callable[[str, str, dict[str, str]], tuple[int, Any]]


class GitHubError(RuntimeError):
    """Raised when a GitHub API request fails."""

    def __init__(self, status: int, message: str):
        super().__init__(message)

        self.status = status


class GitHubClient:
    """Small read-only GitHub API client for discovery and rollout checks."""

    def __init__(
        self,
        token: str | None = None,
        api_url: str = "https://api.github.com",
        transport: Transport | None = None,
    ):
        self._token = token
        self._api_url = api_url.rstrip("/")
        self._transport = transport

    def get(self, path: str) -> Any:
        """Return the decoded response for one GET request."""
        url = f"{self._api_url}{path}"
        headers = {
            "Accept": "application/vnd.github+json",
            "User-Agent": "repo-kit-consumer-rollout",
            "X-GitHub-Api-Version": "2022-11-28",
        }

        if self._token:
            headers["Authorization"] = f"Bearer {self._token}"

        if self._transport is not None:
            status, data = self._transport("GET", url, headers)

            if status >= 400:
                detail = data.get("message") if isinstance(data, dict) else None

                raise GitHubError(
                    status,
                    f"GET {path} failed with HTTP {status}"
                    + (f": {detail}" if detail else ""),
                )

            return data

        request = urllib.request.Request(url, headers=headers, method="GET")

        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                raw = response.read()

                return json.loads(raw.decode("utf-8")) if raw else None
        except urllib.error.HTTPError as error:
            raw = error.read()
            detail = ""

            try:
                decoded = json.loads(raw.decode("utf-8"))

                if isinstance(decoded, dict) and isinstance(
                    decoded.get("message"), str
                ):
                    detail = f": {decoded['message']}"
            except (UnicodeDecodeError, json.JSONDecodeError):
                pass

            raise GitHubError(error.code, f"GET {path} failed: {detail}") from None
        except urllib.error.URLError as error:
            raise GitHubError(0, f"GET {path} failed: {error.reason}") from None


@dataclass(frozen=True)
class Consumer:
    """One repository that uses the shared submodule or caller workflows."""

    repository: str
    default_branch: str
    submodule: str | None
    pin: str | None
    workflows: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class RolloutStatus:
    """Rollout coverage status for one consumer."""

    consumer: str
    state: str
    detail: str


def _resolve_token() -> str | None:
    """Return an optional GitHub token from the environment."""

    return os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")


def _optional_get(client: GitHubClient, path: str) -> Any | None:
    """Return a response, or None when the path is absent."""

    try:
        return client.get(path)
    except GitHubError as error:
        if error.status == 404:
            return None

        raise


def _owner_repositories(client: GitHubClient, owner: str) -> list[dict[str, Any]]:
    """Return every public repository for a user or organization."""

    for kind in ("users", "orgs"):
        repositories: list[dict[str, Any]] = []
        page = 1

        try:
            while True:
                batch = client.get(f"/{kind}/{owner}/repos?per_page=100&page={page}")

                if not isinstance(batch, list):
                    raise GitHubError(500, "repository listing returned non-list")

                repositories.extend(batch)

                if len(batch) < 100:
                    return repositories

                page += 1
        except GitHubError as error:
            if kind == "users" and error.status == 404:
                continue

            raise

    raise GitHubError(404, f"no repositories found for owner {owner}")


def _contents(client: GitHubClient, repository: str, path: str, ref: str) -> Any | None:
    """Return one repository content entry at a branch."""

    encoded_ref = urllib.parse.quote(ref, safe="")

    return _optional_get(
        client,
        f"/repos/{repository}/contents/{path}?ref={encoded_ref}",
    )


def _workflow_refs(
    client: GitHubClient, repository: str, branch: str
) -> tuple[tuple[str, str], ...]:
    """Return every shared caller workflow and pin in a repository."""

    listing = _contents(client, repository, ".github/workflows", branch)

    if not isinstance(listing, list):
        return ()

    refs: set[tuple[str, str]] = set()

    for entry in listing:
        if not isinstance(entry, dict) or entry.get("type") != "file":
            continue

        name = entry.get("name")

        if not isinstance(name, str) or not name.endswith((".yml", ".yaml")):
            continue

        content = _contents(client, repository, f".github/workflows/{name}", branch)

        if not isinstance(content, dict) or not isinstance(content.get("content"), str):
            continue

        try:
            text = base64.b64decode(content["content"]).decode(
                "utf-8", errors="replace"
            )
        except (ValueError, TypeError):
            continue

        for match in WORKFLOW_PATTERN.finditer(text):
            refs.add((match.group(1), match.group(2)))

    return tuple(sorted(refs))


def discover_consumers(
    client: GitHubClient,
    owner: str = DEFAULT_OWNER,
    source: str = DEFAULT_SOURCE,
) -> list[Consumer]:
    """Discover active consumers from public repository records."""

    consumers: list[Consumer] = []

    for repo in sorted(
        _owner_repositories(client, owner),
        key=lambda item: str(item.get("full_name", "")),
    ):
        if repo.get("archived") is True:
            continue

        full_name = repo.get("full_name")

        if not isinstance(full_name, str) or full_name.lower() == source.lower():
            continue

        branch = repo.get("default_branch")

        if not isinstance(branch, str) or not branch:
            branch = "main"

        submodule: str | None = None
        pin: str | None = None

        for path in SUBMODULE_PATHS:
            entry = _contents(client, full_name, path, branch)

            if isinstance(entry, dict) and entry.get("type") == "submodule":
                submodule = path
                pin = entry.get("sha") if isinstance(entry.get("sha"), str) else None

                break

        workflows = _workflow_refs(client, full_name, branch)

        if submodule is None and not workflows:
            continue

        consumers.append(Consumer(full_name, branch, submodule, pin, workflows))

    return consumers


def upstream_main(client: GitHubClient, source: str = DEFAULT_SOURCE) -> str:
    """Return the current source repository main commit."""

    response = client.get(f"/repos/{source}/commits/main")
    sha = response.get("sha") if isinstance(response, dict) else None

    if not isinstance(sha, str) or not sha:
        raise GitHubError(500, f"could not resolve {source} main commit")

    return sha


def consumer_pin_status(consumer: Consumer, upstream: str) -> str:
    """Return current when every recorded consumer pin matches upstream main."""

    pins = {pin for _, pin in consumer.workflows}

    if consumer.pin is not None:
        pins.add(consumer.pin)

    if pins and pins == {upstream}:
        return "current"

    return "behind"


def _workflow_names(consumer: Consumer) -> list[str]:
    """Return unique shared workflow names without extensions."""

    names = {name.rsplit(".", 1)[0] for name, _ in consumer.workflows}

    return sorted(names)


def consumer_json(consumers: list[Consumer], upstream: str) -> list[dict[str, Any]]:
    """Return JSON-ready consumer rows."""

    return [
        {
            "repository": consumer.repository,
            "submodule": consumer.submodule,
            "pin": consumer.pin,
            "pin_status": consumer_pin_status(consumer, upstream),
            "workflows": _workflow_names(consumer),
        }
        for consumer in consumers
    ]


def format_consumers(consumers: list[Consumer], upstream: str) -> str:
    """Render the maintainer-facing consumer table."""

    headers = ("repository", "submodule", "pin", "pin-status", "workflows")
    rows = [list(headers)]

    for consumer in consumers:
        pin = consumer.pin or "-"

        rows.append(
            [
                consumer.repository,
                consumer.submodule or "-",
                pin[:7],
                consumer_pin_status(consumer, upstream),
                ", ".join(_workflow_names(consumer)) or "-",
            ]
        )

    widths = [max(len(row[index]) for row in rows) for index in range(len(headers))]

    return "\n".join(
        "  ".join(cell.ljust(widths[index]) for index, cell in enumerate(row)).rstrip()
        for row in rows
    )


def issue_text(client: GitHubClient, source: str, number: int) -> str:
    """Return the issue body and all comments as one text block."""

    issue = client.get(f"/repos/{source}/issues/{number}")
    parts = [issue.get("body") or ""] if isinstance(issue, dict) else []
    page = 1

    while True:
        comments = client.get(
            f"/repos/{source}/issues/{number}/comments?per_page=100&page={page}"
        )

        if not isinstance(comments, list):
            break

        for comment in comments:
            if isinstance(comment, dict):
                parts.append(comment.get("body") or "")

        if len(comments) < 100:
            break

        page += 1

    return "\n".join(part for part in parts if isinstance(part, str))


def linked_issue_numbers(text: str, repository: str) -> list[int]:
    """Return linked issue numbers for one consumer repository."""

    pattern = re.compile(rf"https?://github\.com/{re.escape(repository)}/issues/(\d+)")

    return sorted({int(match.group(1)) for match in pattern.finditer(text)})


def has_not_applicable(text: str, repository: str) -> bool:
    """Return whether text records an explicit not-applicable note."""

    name = repository.split("/", 1)[-1].lower()
    name_pattern = re.compile(rf"(?<![A-Za-z0-9_-]){re.escape(name)}(?![A-Za-z0-9_-])")

    for line in text.splitlines():
        lowered = line.lower()

        if NOT_APPLICABLE_PATTERN.search(line) and name_pattern.search(lowered):
            return True

    return False


def rollout_statuses(
    client: GitHubClient,
    consumers: list[Consumer],
    issue_number: int,
    source: str = DEFAULT_SOURCE,
) -> list[RolloutStatus]:
    """Verify every consumer has a closed rollout issue or not-applicable note."""

    text = issue_text(client, source, issue_number)
    statuses: list[RolloutStatus] = []

    for consumer in consumers:
        links = linked_issue_numbers(text, consumer.repository)

        if links:
            states: list[tuple[int, str]] = []

            for number in links:
                issue = _optional_get(
                    client,
                    f"/repos/{consumer.repository}/issues/{number}",
                )
                state = (
                    issue.get("state", "unknown")
                    if isinstance(issue, dict)
                    else "missing"
                )

                states.append((number, state))

            if all(state == "closed" for _, state in states):
                joined = ", ".join(f"#{number}" for number, _ in states)

                statuses.append(
                    RolloutStatus(
                        consumer.repository,
                        "covered",
                        f"rollout issue {joined} closed",
                    )
                )
            else:
                joined = ", ".join(
                    f"#{number}" for number, state in states if state != "closed"
                )

                statuses.append(
                    RolloutStatus(
                        consumer.repository,
                        "pending",
                        f"rollout issue {joined} is not closed",
                    )
                )

            continue

        if has_not_applicable(text, consumer.repository):
            statuses.append(
                RolloutStatus(
                    consumer.repository,
                    "covered",
                    "not-applicable note recorded",
                )
            )
            continue

        statuses.append(
            RolloutStatus(
                consumer.repository,
                "missing",
                "no linked rollout issue or not-applicable note",
            )
        )

    return statuses


def rollout_draft(
    rule: str,
    issue: str,
    examples: list[str],
    consumer: str | None = None,
) -> str:
    """Render a linked consumer rollout issue draft."""

    target = f" for `{consumer}`" if consumer else ""
    lines = [
        "## What problem does this solve?",
        "",
        f"The shared rule `{rule}` changed in {issue}; this repository must adopt it{target} or record that it is not applicable.",
        "",
        f"Canonical rule: {rule}",
        f"Canonical issue: {issue}",
        "",
        "Examples captured when this issue was written (illustrative, not exhaustive):",
    ]

    if examples:
        lines.extend(f"- {example}" for example in examples)
    else:
        lines.append(
            "- <add repository-specific before/after or proposed-change examples>"
        )

    lines.extend(
        [
            "",
            "Before implementation, scan the entire repository for all occurrences of this rule violation and re-check the examples because the codebase may have changed since the issue was created.",
            "",
            "If the repository has no matching surface, add an explicit not-applicable note and link it from the canonical issue instead of silently skipping it.",
            "",
            "Done when:",
            "- [ ] affected surfaces fixed or explicit not-applicable record added",
            "- [ ] completeness tests added",
            "- [ ] repository checks pass",
            "",
            "Not applicable record (when no matching surface exists):",
            "- `<repository>` not applicable: <reason>",
        ]
    )

    return "\n".join(lines)


def _candidate_files(root: Path) -> list[str]:
    """Return repository-relative candidate files in stable order."""

    try:
        result = subprocess.run(
            ["git", "-C", str(root), "ls-files", "-z"],
            capture_output=True,
            check=True,
        )
        names = [name for name in result.stdout.decode("utf-8").split("\0") if name]

        return sorted(names)
    except (OSError, subprocess.CalledProcessError):
        names = []

        for path in root.rglob("*"):
            if not path.is_file():
                continue

            relative = path.relative_to(root)

            if any(part in SKIPPED_DIRECTORIES for part in relative.parts):
                continue

            names.append(relative.as_posix())

        return sorted(names)


def scan_repository(
    root: Path,
    patterns: list[re.Pattern[str]],
    globs: list[str] | None = None,
) -> list[str]:
    """Return example inventory lines matching the supplied patterns."""

    matches: list[str] = []

    for relative in _candidate_files(root):
        if globs and not any(fnmatch.fnmatch(relative, glob) for glob in globs):
            continue

        path = root / relative

        try:
            lines = path.read_text(encoding="utf-8").splitlines()
        except (OSError, UnicodeDecodeError):
            continue

        for number, line in enumerate(lines, start=1):
            if any(pattern.search(line) for pattern in patterns):
                matches.append(f"- {relative}:{number} - {line.strip()}")

    return matches


def format_statuses(statuses: list[RolloutStatus]) -> str:
    """Render rollout coverage status lines."""

    return "\n".join(
        f"{status.consumer}: {status.state} ({status.detail})" for status in statuses
    )


def _client_from_args(args: argparse.Namespace) -> GitHubClient:
    """Create an API client from common CLI arguments."""

    api_url = (
        args.api_url or os.environ.get("GITHUB_API_URL") or "https://api.github.com"
    )

    return GitHubClient(_resolve_token(), api_url=api_url)


def main(argv: list[str] | None = None) -> int:
    """Run consumer discovery, rollout checks, drafts or local scans."""

    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)

    consumers_parser = subparsers.add_parser(
        "consumers", help="discover active consumers and their pins"
    )

    consumers_parser.add_argument(
        "--owner", default=os.environ.get("REPO_KIT_OWNER", DEFAULT_OWNER)
    )
    consumers_parser.add_argument("--source", default=DEFAULT_SOURCE)
    consumers_parser.add_argument("--api-url", default=None)
    consumers_parser.add_argument("--json", action="store_true")

    rollout_parser = subparsers.add_parser(
        "rollout", help="check, draft or scan rule rollout work"
    )
    rollout_subparsers = rollout_parser.add_subparsers(
        dest="rollout_command", required=True
    )

    check_parser = rollout_subparsers.add_parser(
        "check", help="verify every consumer has rollout coverage"
    )

    check_parser.add_argument("--issue", type=int, required=True)
    check_parser.add_argument(
        "--owner", default=os.environ.get("REPO_KIT_OWNER", DEFAULT_OWNER)
    )
    check_parser.add_argument("--source", default=DEFAULT_SOURCE)
    check_parser.add_argument("--api-url", default=None)
    check_parser.add_argument("--json", action="store_true")

    draft_parser = rollout_subparsers.add_parser(
        "draft", help="render a linked consumer rollout issue draft"
    )

    draft_parser.add_argument("--rule", required=True)
    draft_parser.add_argument("--issue", required=True)
    draft_parser.add_argument("--example", action="append", default=[])
    draft_parser.add_argument("--consumer", default=None)

    scan_parser = rollout_subparsers.add_parser(
        "scan", help="scan a consumer checkout for likely matching surfaces"
    )

    scan_parser.add_argument("--root", type=Path, default=Path("."))
    scan_parser.add_argument("--pattern", action="append", required=True)
    scan_parser.add_argument("--glob", action="append", default=[])

    args = parser.parse_args(argv)

    if args.command == "consumers":
        try:
            client = _client_from_args(args)
            consumers = discover_consumers(client, args.owner, args.source)
            upstream = upstream_main(client, args.source)
        except GitHubError as error:
            print(f"repo-kit: {error}", file=sys.stderr)

            return 2

        if args.json:
            print(json.dumps(consumer_json(consumers, upstream), indent=2))
        else:
            print(format_consumers(consumers, upstream))

        return 0

    if args.rollout_command == "draft":
        print(
            rollout_draft(
                args.rule,
                args.issue,
                args.example,
                consumer=args.consumer,
            )
        )

        return 0

    if args.rollout_command == "scan":
        try:
            patterns = [re.compile(pattern) for pattern in args.pattern]
        except re.error as error:
            print(f"repo-kit: invalid pattern: {error}", file=sys.stderr)

            return 2

        for line in scan_repository(args.root, patterns, args.glob):
            print(line)

        return 0

    try:
        client = _client_from_args(args)
        consumers = discover_consumers(client, args.owner, args.source)
        statuses = rollout_statuses(client, consumers, args.issue, args.source)
    except GitHubError as error:
        print(f"repo-kit: {error}", file=sys.stderr)

        return 2

    if args.json:
        print(
            json.dumps(
                [
                    {
                        "consumer": status.consumer,
                        "state": status.state,
                        "detail": status.detail,
                    }
                    for status in statuses
                ],
                indent=2,
            )
        )
    else:
        print(format_statuses(statuses))

    return 0 if all(status.state == "covered" for status in statuses) else 1


if __name__ == "__main__":
    raise SystemExit(main())
