#!/usr/bin/env python3
"""Generate a deterministic checklist from rule document headings."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path
from typing import Any

import mistune

_MARKDOWN = mistune.create_markdown(renderer="ast")
_RULE_GLOBS = (
    "rules/**/*.md",
    "docs/repo-kit/rules/**/*.md",
    "docs/agent-rules/rules/**/*.md",
)


def _token_text(token: dict[str, Any]) -> str:
    """Return the plain text carried by one inline token."""

    kind = token.get("type")

    if kind in ("text", "codespan", "inline_html"):
        raw = token.get("raw")

        return raw if isinstance(raw, str) else ""

    children = token.get("children")

    if isinstance(children, list):
        return "".join(
            _token_text(child) for child in children if isinstance(child, dict)
        )

    return ""


def _collect_headings(tokens: list[dict[str, Any]], headings: list[str]) -> None:
    """Append heading texts from one token list in document order."""

    for token in tokens:
        if token.get("type") == "heading":
            text = " ".join(_token_text(token).split())

            if text:
                headings.append(text)

        children = token.get("children")

        if isinstance(children, list):
            _collect_headings(
                [child for child in children if isinstance(child, dict)], headings
            )


def headings(path: Path) -> list[str]:
    """Return the heading texts of one Markdown file in document order."""

    tokens = _MARKDOWN(path.read_text(encoding="utf-8"))

    result: list[str] = []

    _collect_headings(tokens, result)

    return result


def _display_path(root: Path, path: Path) -> str:
    """Return a path relative to root when possible."""

    try:
        return path.relative_to(root).as_posix()
    except ValueError:
        return path.as_posix()


def discover_documents(root: Path, extra: list[Path]) -> list[Path]:
    """Return the sorted rule documents covered by the checklist."""

    documents: set[Path] = set()
    agents = root / "AGENTS.md"

    if agents.is_file():
        documents.add(agents.resolve())

    for pattern in _RULE_GLOBS:
        for path in root.glob(pattern):
            if path.is_file():
                documents.add(path.resolve())

    for path in extra:
        candidate = path if path.is_absolute() else root / path

        if not candidate.is_file():
            raise FileNotFoundError(f"rule document not found: {path}")

        documents.add(candidate.resolve())

    return sorted(documents, key=lambda path: _display_path(root, path))


def checklist(root: Path, extra: list[Path]) -> list[str]:
    """Return one checklist line per rule document heading."""

    lines: list[str] = []
    resolved_root = root.resolve()

    for path in discover_documents(resolved_root, extra):
        display = _display_path(resolved_root, path)

        for heading in headings(path):
            lines.append(f"- [ ] {display}: {heading}")

    return lines


def render(root: Path, extra: list[Path]) -> str:
    """Render the checklist for a root and explicit documents."""

    return "\n".join(checklist(root, extra))


def main(argv: list[str] | None = None) -> int:
    """Print the checklist for a repository root."""

    parser = argparse.ArgumentParser(description=__doc__)

    parser.add_argument(
        "--root",
        type=Path,
        default=Path("."),
        help="repository root containing AGENTS.md and rule directories",
    )
    parser.add_argument(
        "documents",
        nargs="*",
        type=Path,
        help="additional repository-local rule documents",
    )

    args = parser.parse_args(argv)

    try:
        output = render(args.root, args.documents)
    except FileNotFoundError as error:
        print(f"rule_checklist: {error}", file=sys.stderr)

        return 2

    print(output)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
