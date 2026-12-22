#!/usr/bin/env python3
"""Validate pull request titles against the Conventional Commit header form."""

from __future__ import annotations

import argparse
import os
import re
import sys

ALLOWED_TYPES = (
    "build",
    "chore",
    "ci",
    "docs",
    "feat",
    "fix",
    "perf",
    "refactor",
    "research",
    "style",
    "test",
)
MAX_TITLE_LENGTH = 72
_SCOPE_RE = re.compile(r"^[a-z][a-z0-9-]*$")
_DESCRIPTION_START_RE = re.compile(r"^[a-z]")
_WHITESPACE_RE = re.compile(r"[\s]")


def validate_title(title: str) -> list[str]:
    """Return human-readable validation errors for one pull request title."""

    errors: list[str] = []

    if not title:
        return ["title is empty"]

    if "\n" in title or "\r" in title or "\t" in title:
        errors.append("title must be a single line without tabs")

    if title != title.strip():
        errors.append("title must not have leading or trailing whitespace")

    if len(title) > MAX_TITLE_LENGTH:
        errors.append(
            f"title is {len(title)} characters; the limit is {MAX_TITLE_LENGTH}"
        )

    if ": " not in title:
        errors.append("title must use the form type(scope): description")

        return errors

    header, description = title.split(": ", 1)
    scope: str | None = None
    header_error = False

    if "(" in header or ")" in header:
        if header.count("(") != 1 or header.count(")") != 1 or not header.endswith(")"):
            errors.append("scope must be written as (scope) after the type")

            header_error = True
            type_name = header.split("(", 1)[0]
        else:
            type_name, raw_scope = header.split("(", 1)

            scope = raw_scope[:-1]
    else:
        type_name = header

    if not type_name:
        errors.append("type is missing")
    elif type_name not in ALLOWED_TYPES:
        allowed = ", ".join(ALLOWED_TYPES)

        errors.append(f"type '{type_name}' must be one of: {allowed}")
    elif scope is not None and not header_error:
        if not scope:
            errors.append("scope must not be empty")
        elif not _SCOPE_RE.fullmatch(scope):
            errors.append(
                "scope must be a lowercase slug of letters, digits and hyphens"
            )

    if not description:
        errors.append("description is empty")
    elif _WHITESPACE_RE.match(description) or not _DESCRIPTION_START_RE.match(
        description
    ):
        errors.append("description must start with a lowercase letter")

    return errors


def render_errors(title: str, errors: list[str]) -> str:
    """Format validation errors for a pull request title."""

    lines = [
        f"pr_title: invalid pull request title: {title!r}",
        *(f"pr_title: {error}" for error in errors),
        "pr_title: expected type(scope): description, with an optional scope",
    ]

    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    """Validate the given title or the PR_TITLE environment variable."""

    parser = argparse.ArgumentParser(description=__doc__)

    parser.add_argument(
        "title",
        nargs="?",
        help="pull request title to validate; defaults to the PR_TITLE environment variable",
    )

    args = parser.parse_args(argv)
    title = args.title if args.title is not None else os.environ.get("PR_TITLE", "")
    errors = validate_title(title)

    if errors:
        print(render_errors(title, errors), file=sys.stderr)

        return 1

    print("pr_title: ok")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
