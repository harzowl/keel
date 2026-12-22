#!/usr/bin/env python3
"""Validate and reconcile GitHub repository labels against an allowlist."""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import tomllib
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

_REPO_RE = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$")
_EXTRA_NAME_RE = re.compile(r"^(?:type|scope):[a-z0-9][a-z0-9-]*$")
_COLOR_RE = re.compile(r"^[0-9a-fA-F]{6}$")
_MAX_NAME_LENGTH = 50
_MAX_DESCRIPTION_LENGTH = 100


@dataclass(frozen=True)
class Label:
    """One GitHub label definition."""

    name: str
    color: str
    description: str


SHARED_LABELS = (
    Label(
        "ci:run",
        "0e8a16",
        "Run the full hosted check on a maintainer pull request",
    ),
    Label("scope:build", "6c757d", "Scope: build"),
    Label("scope:documentation", "6c757d", "Scope: documentation"),
    Label("type:bug", "d73a4a", "Something is broken"),
    Label("type:enhancement", "0e8a16", "Improvement or new capability"),
    Label("wayfinder:grilling", "bfd4f2", "Wayfinder grilling ticket (HITL)"),
    Label("wayfinder:map", "5319e7", "Wayfinder map root"),
    Label("wayfinder:prototype", "d4c5f9", "Wayfinder prototype ticket (HITL)"),
    Label("wayfinder:research", "c5def5", "Wayfinder research ticket (AFK)"),
    Label("wayfinder:task", "fef2c0", "Wayfinder task ticket"),
)


class ConfigError(ValueError):
    """Raised when a repository label config file is invalid."""


class GitHubError(RuntimeError):
    """Raised when the GitHub labels API request fails."""


@dataclass(frozen=True)
class LabelConfig:
    """Repository-local label additions."""

    extras: tuple[Label, ...] = ()


@dataclass(frozen=True)
class Changes:
    """Planned label reconciliation changes."""

    create: tuple[Label, ...] = ()
    update: tuple[Label, ...] = ()
    delete: tuple[str, ...] = ()

    @property
    def has_changes(self) -> bool:
        """Return whether the plan contains any change."""
        return bool(self.create or self.update or self.delete)


Transport = Callable[[str, str, dict[str, str], bytes | None], tuple[int, Any]]


def _normalize_color(color: str) -> str:
    return color.strip().lstrip("#").lower()


def _validate_extra_label(raw: Any, index: int) -> Label:
    if not isinstance(raw, dict):
        raise ConfigError(f"extra[{index}] must be a table")

    allowed_keys = {"name", "color", "description"}
    unknown = sorted(set(raw) - allowed_keys)

    if unknown:
        raise ConfigError(f"extra[{index}] has unknown key(s): {', '.join(unknown)}")

    for key in allowed_keys:
        if key not in raw:
            raise ConfigError(f"extra[{index}] is missing '{key}'")

    name = raw["name"]
    color = raw["color"]
    description = raw["description"]

    if not isinstance(name, str) or not _EXTRA_NAME_RE.match(name):
        raise ConfigError(
            f"extra[{index}] name must match type:* or scope:* with a lowercase slug"
        )

    if len(name) > _MAX_NAME_LENGTH:
        raise ConfigError(f"extra[{index}] name exceeds {_MAX_NAME_LENGTH} characters")

    if name in {label.name for label in SHARED_LABELS}:
        raise ConfigError(f"extra[{index}] cannot override shared label '{name}'")

    if not isinstance(color, str) or not _COLOR_RE.match(color.strip()):
        raise ConfigError(f"extra[{index}] color must be a 6-digit hex value")

    if (
        not isinstance(description, str)
        or not description.strip()
        or len(description.strip()) > _MAX_DESCRIPTION_LENGTH
        or "\n" in description
        or "\r" in description
    ):
        raise ConfigError(
            f"extra[{index}] description must be a single non-empty line up to "
            f"{_MAX_DESCRIPTION_LENGTH} characters"
        )

    return Label(name, _normalize_color(color), description.strip())


def load_config(path: Path) -> LabelConfig:
    """Load and validate repository-local label additions."""
    if not path.exists():
        return LabelConfig()

    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise ConfigError(f"cannot read {path}: {error}") from None

    unknown_sections = sorted(set(data) - {"extra"})

    if unknown_sections:
        raise ConfigError(f"unknown config section(s): {', '.join(unknown_sections)}")

    raw_extras = data.get("extra", [])

    if not isinstance(raw_extras, list):
        raise ConfigError("extra must be an array of tables")

    extras: list[Label] = []
    seen: set[str] = set()

    for index, raw in enumerate(raw_extras):
        label = _validate_extra_label(raw, index)

        if label.name in seen:
            raise ConfigError(f"duplicate extra label '{label.name}'")

        seen.add(label.name)
        extras.append(label)

    return LabelConfig(tuple(extras))


def effective_labels(config: LabelConfig) -> tuple[Label, ...]:
    """Return the shared labels plus validated repository-local additions."""
    return SHARED_LABELS + config.extras


def _parse_existing(data: Any) -> list[Label]:
    if not isinstance(data, list):
        raise GitHubError("labels API returned an unexpected response")

    labels: list[Label] = []

    for item in data:
        if not isinstance(item, dict) or not isinstance(item.get("name"), str):
            continue

        color = item.get("color")
        description = item.get("description")

        labels.append(
            Label(
                item["name"],
                _normalize_color(color if isinstance(color, str) else ""),
                description.strip() if isinstance(description, str) else "",
            )
        )

    return labels


class GitHubClient:
    """Small standard-library GitHub labels API client."""

    def __init__(
        self,
        token: str,
        repo: str,
        api_url: str = "https://api.github.com",
        transport: Transport | None = None,
    ):
        self._token = token
        self.repo = repo
        self.api_url = api_url.rstrip("/")
        self._transport = transport

    def _request(self, method: str, path: str, body: Any = None) -> Any:
        url = f"{self.api_url}{path}"
        headers = {
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {self._token}",
            "User-Agent": "repo-kit-repo-labels",
            "X-GitHub-Api-Version": "2022-11-28",
        }
        payload = json.dumps(body).encode("utf-8") if body is not None else None

        if payload is not None:
            headers["Content-Type"] = "application/json"

        if self._transport is not None:
            status, data = self._transport(method, url, headers, payload)

            if status >= 400:
                detail = data.get("message") if isinstance(data, dict) else None

                raise GitHubError(
                    f"{method} {url} failed with HTTP {status}"
                    + (f": {detail}" if detail else "")
                )

            return data

        request = urllib.request.Request(
            url, data=payload, headers=headers, method=method
        )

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

            raise GitHubError(
                f"{method} {url} failed with HTTP {error.code}{detail}"
            ) from None
        except urllib.error.URLError as error:
            raise GitHubError(f"{method} {url} failed: {error.reason}") from None

    def list_labels(self) -> list[Label]:
        """Fetch all repository labels."""
        labels: list[Label] = []
        page = 1

        while True:
            path = f"/repos/{self.repo}/labels?per_page=100&page={page}"
            data = self._request("GET", path)
            page_labels = data if isinstance(data, list) else []

            labels.extend(_parse_existing(page_labels))

            if len(page_labels) < 100:
                break

            page += 1

        return labels

    def create_label(self, label: Label) -> None:
        """Create a repository label."""
        self._request(
            "POST",
            f"/repos/{self.repo}/labels",
            {
                "name": label.name,
                "color": label.color,
                "description": label.description,
            },
        )

    def update_label(self, label: Label) -> None:
        """Update the color and description of an existing label."""
        encoded = urllib.parse.quote(label.name, safe="")

        self._request(
            "PATCH",
            f"/repos/{self.repo}/labels/{encoded}",
            {
                "color": label.color,
                "description": label.description,
            },
        )

    def delete_label(self, name: str) -> None:
        """Delete a repository label."""
        encoded = urllib.parse.quote(name, safe="")

        self._request("DELETE", f"/repos/{self.repo}/labels/{encoded}")


def plan_changes(existing: list[Label], allowed: tuple[Label, ...]) -> Changes:
    """Compute create, update and delete actions for a repository."""
    existing_by_name = {label.name: label for label in existing}
    allowed_by_name = {label.name: label for label in allowed}

    create = tuple(
        label
        for name, label in sorted(allowed_by_name.items())
        if name not in existing_by_name
    )
    update = tuple(
        label
        for name, label in sorted(allowed_by_name.items())
        if name in existing_by_name
        and (
            _normalize_color(existing_by_name[name].color) != label.color
            or existing_by_name[name].description.strip() != label.description
        )
    )
    delete = tuple(
        sorted(name for name in existing_by_name if name not in allowed_by_name)
    )

    return Changes(create=create, update=update, delete=delete)


def _print_actions(changes: Changes) -> None:
    for label in changes.create:
        print(f"would create label '{label.name}'", file=sys.stderr)

    for label in changes.update:
        print(f"would update label '{label.name}' metadata", file=sys.stderr)

    for name in changes.delete:
        print(f"would delete label '{name}'", file=sys.stderr)


def _print_findings(changes: Changes) -> None:
    for label in changes.create:
        print(f"missing label '{label.name}'", file=sys.stderr)

    for label in changes.update:
        print(f"label '{label.name}' metadata differs", file=sys.stderr)

    for name in changes.delete:
        print(f"disallowed label '{name}'", file=sys.stderr)


def _resolve_repo(repo: str | None) -> str:
    value = repo or os.environ.get("GITHUB_REPOSITORY", "")

    if not _REPO_RE.match(value):
        raise ConfigError("use --repo OWNER/NAME or GITHUB_REPOSITORY")

    return value


def _resolve_token() -> str:
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN") or ""

    if not token:
        raise ConfigError("GITHUB_TOKEN or GH_TOKEN is required")

    return token


def main(argv: list[str] | None = None) -> int:
    """Run the label config validator or reconciler."""
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)

    validate_parser = subparsers.add_parser(
        "validate-config", help="validate the repository label additions"
    )

    validate_parser.add_argument(
        "--config",
        default=".github/labels.toml",
        help="path to the repository label config",
    )

    for name in ("check", "sync"):
        command_parser = subparsers.add_parser(
            name,
            help=(
                "report label drift"
                if name == "check"
                else "plan or apply label reconciliation"
            ),
        )

        command_parser.add_argument(
            "--repo",
            default=None,
            help="GitHub repository as OWNER/NAME",
        )
        command_parser.add_argument(
            "--config",
            default=".github/labels.toml",
            help="path to the repository label config",
        )
        command_parser.add_argument(
            "--api-url",
            default=None,
            help="GitHub API base URL",
        )

        if name == "sync":
            command_parser.add_argument(
                "--apply",
                action="store_true",
                help="apply planned changes instead of only reporting them",
            )

    args = parser.parse_args(argv)

    try:
        config = load_config(Path(args.config))
    except ConfigError as error:
        print(f"repo_labels: {error}", file=sys.stderr)

        return 1

    if args.command == "validate-config":
        print("labels config: ok")

        return 0

    try:
        repo = _resolve_repo(args.repo)
        token = _resolve_token()
    except ConfigError as error:
        print(f"repo_labels: {error}", file=sys.stderr)

        return 2

    api_url = (
        args.api_url or os.environ.get("GITHUB_API_URL") or "https://api.github.com"
    )
    client = GitHubClient(token, repo, api_url)

    try:
        existing = client.list_labels()
    except GitHubError as error:
        print(f"repo_labels: {error}", file=sys.stderr)

        return 1

    changes = plan_changes(existing, effective_labels(config))

    if not changes.has_changes:
        print("labels: in sync")

        return 0

    if args.command == "check":
        _print_findings(changes)
        print(
            f"labels: {len(changes.create) + len(changes.update) + len(changes.delete)} finding(s)",
            file=sys.stderr,
        )

        return 1

    if not args.apply:
        _print_actions(changes)

        return 1

    try:
        for label in changes.create:
            client.create_label(label)
            print(f"created label '{label.name}'")

        for label in changes.update:
            client.update_label(label)
            print(f"updated label '{label.name}'")

        for name in changes.delete:
            client.delete_label(name)
            print(f"deleted label '{name}'")
    except GitHubError as error:
        print(f"repo_labels: {error}", file=sys.stderr)

        return 1

    print(
        f"labels: applied {len(changes.create) + len(changes.update) + len(changes.delete)} change(s)"
    )

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
