#!/usr/bin/env python3
"""Check Markdown documentation for short one-fact bullet lines."""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

MAX_LINE_LENGTH = 100
DEFAULT_SCOPE = "docs/design"
GENERATED_PATTERN = re.compile(
    r"^<!--\s*generated\b.*\bdo not edit\.?\s*-->$",
    re.IGNORECASE,
)
FENCE_PATTERN = re.compile(r"^\s*(`{3,}|~{3,})")
HEADING_PATTERN = re.compile(r"^\s{0,3}#{1,6}(?:\s|$)")
TABLE_PATTERN = re.compile(r"^\s*\|")
LIST_PATTERN = re.compile(r"^\s*(?:[-*+]|\d+[.)])\s+\S")
LINK_DEFINITION_PATTERN = re.compile(r"^\s*\[[^\]]+\]:\s+\S")
THEMATIC_PATTERN = re.compile(r"^\s*([-*_])(?:\s*\1){2,}\s*$")
HUNK_PATTERN = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@")
SKIPPED_DIRECTORIES = {".git", "target", "__pycache__", ".ruff_cache", "node_modules"}


@dataclass(frozen=True)
class Failure:
    """One Markdown style failure."""

    path: str
    line: int
    message: str

    def render(self) -> str:
        """Format the failure as path:line: message."""
        return f"{self.path}:{self.line}: {self.message}"


def is_generated(source: str) -> bool:
    """Return whether the first non-empty line has a generated-file marker."""
    for line in source.splitlines():
        text = line.lstrip("\ufeff").strip()

        if not text:
            continue

        return GENERATED_PATTERN.match(text) is not None

    return False


def _is_structural(line: str) -> bool:
    """Return whether a line uses structural Markdown instead of prose."""
    return bool(
        HEADING_PATTERN.match(line)
        or TABLE_PATTERN.match(line)
        or LINK_DEFINITION_PATTERN.match(line)
        or THEMATIC_PATTERN.match(line)
    )


def _frontmatter_end(lines: list[str]) -> int:
    """Return the number of leading frontmatter lines to skip."""
    if not lines or lines[0].strip() != "---":
        return 0

    for index in range(1, len(lines)):
        if lines[index].strip() in {"---", "..."}:
            return index + 1

    return 0


def _fence_marker(line: str) -> tuple[str, int] | None:
    """Return the fence character and length for a fence line."""
    match = FENCE_PATTERN.match(line)

    if match is None:
        return None

    marker = match.group(1)

    return marker[0], len(marker)


def _closes_fence(line: str, fence: tuple[str, int]) -> bool:
    """Return whether a line closes the active code fence."""
    marker = _fence_marker(line)

    if marker is None:
        return False

    char, length = marker

    return char == fence[0] and length >= fence[1] and line.strip() == char * length


def _length_failure(path: str, number: int, line: str) -> Failure | None:
    """Return a failure when one line exceeds the maximum length."""
    if len(line) <= MAX_LINE_LENGTH:
        return None

    return Failure(
        path,
        number,
        f"line is {len(line)} characters; maximum is {MAX_LINE_LENGTH}",
    )


def _check_line(path: str, number: int, line: str) -> list[Failure]:
    """Check one non-structural filtering candidate line."""
    failures = []
    failure = _length_failure(path, number, line)

    if failure is not None:
        failures.append(failure)

    if not _is_structural(line) and not LIST_PATTERN.match(line):
        failures.append(
            Failure(
                path,
                number,
                "prose line must be a bullet point with one fact",
            )
        )

    return failures


def check_source(
    path: str,
    source: str,
    changed_lines: set[int] | None = None,
) -> list[Failure]:
    """Return Markdown style failures for one source file."""
    if is_generated(source):
        return []

    lines = source.splitlines()
    skip_until = _frontmatter_end(lines)
    failures = []
    fence: tuple[str, int] | None = None
    in_comment = False

    for number, raw_line in enumerate(lines, start=1):
        if number <= skip_until:
            continue

        line = raw_line.rstrip("\r")
        stripped = line.strip()

        if fence is not None:
            if _closes_fence(line, fence):
                fence = None

            continue

        marker = _fence_marker(line)

        if marker is not None:
            fence = marker

            continue

        if in_comment:
            if "-->" in line:
                in_comment = False

            if changed_lines is None or number in changed_lines:
                failure = _length_failure(path, number, line)

                if failure is not None:
                    failures.append(failure)

            continue

        if stripped.startswith("<!--"):
            if "-->" not in stripped:
                in_comment = True

            if changed_lines is None or number in changed_lines:
                failure = _length_failure(path, number, line)

                if failure is not None:
                    failures.append(failure)

            continue

        if TABLE_PATTERN.match(line):
            continue

        if changed_lines is not None and number not in changed_lines:
            continue

        if not stripped:
            continue

        failures.extend(_check_line(path, number, line))

    return failures


def _walk_names(root: Path) -> list[str]:
    """Return Markdown paths relative to root for a non-git tree."""
    names = []

    for path in root.rglob("*.md"):
        relative = path.relative_to(root)

        if any(part in SKIPPED_DIRECTORIES for part in relative.parts):
            continue

        names.append(relative.as_posix())

    return sorted(names)


def _candidate_names(root: Path) -> list[str]:
    """Return Markdown paths relative to root, preferring git's view."""
    try:
        result = subprocess.run(
            [
                "git",
                "-C",
                str(root),
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "-z",
            ],
            check=True,
            capture_output=True,
        )
    except (OSError, subprocess.CalledProcessError):
        return _walk_names(root)

    names = result.stdout.decode("utf-8").split("\0")

    return sorted(name for name in names if name.endswith(".md"))


def _in_scope(relative: str, scope: str) -> bool:
    """Return whether a relative path is inside the configured scope."""
    scope = scope.strip("/")

    if not scope or scope == ".":
        return True

    return relative == scope or relative.startswith(scope + "/")


def find_failures(
    root: Path,
    changed: dict[str, set[int] | None] | None = None,
    scope: str = DEFAULT_SCOPE,
) -> list[Failure]:
    """Check Markdown files under a root directory."""
    failures = []

    for relative in _candidate_names(root):
        if not _in_scope(relative, scope):
            continue

        if changed is not None and relative not in changed:
            continue

        path = root / relative

        try:
            source = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue

        allowed = None if changed is None else changed[relative]

        failures.extend(check_source(relative, source, allowed))

    return failures


def _git_output(root: Path, arguments: list[str]) -> str:
    """Run one git query and return stdout or raise a clear error."""
    try:
        result = subprocess.run(
            ["git", "-C", str(root), *arguments],
            text=True,
            capture_output=True,
            check=False,
        )
    except OSError as error:
        raise RuntimeError(f"cannot run git: {error}") from error

    if result.returncode != 0:
        detail = result.stderr.strip() or "git command failed"

        raise RuntimeError(detail)

    return result.stdout


def _diff_added_lines(root: Path, diff_args: list[str]) -> dict[str, set[int]]:
    """Return added line numbers keyed by Markdown path from git diff."""
    output = _git_output(root, diff_args)
    changed: dict[str, set[int]] = {}
    current: str | None = None

    for line in output.splitlines():
        if line.startswith("+++ b/"):
            current = line[6:]

            if not current.endswith(".md"):
                current = None

            continue

        if line.startswith("+++ /dev/null"):
            current = None

            continue

        if current is None or not line.startswith("@@"):
            continue

        match = HUNK_PATTERN.match(line)

        if match is None:
            continue

        start = int(match.group(1))
        count = int(match.group(2) or "1")

        if count:
            changed.setdefault(current, set()).update(range(start, start + count))

    return changed


def changed_lines(
    root: Path,
    *,
    staged: bool,
) -> dict[str, set[int] | None]:
    """Return changed Markdown lines from the index or working tree."""
    arguments = [
        "diff",
        "--unified=0",
        "--no-color",
        "--no-ext-diff",
        "--no-renames",
    ]

    if staged:
        arguments.append("--cached")
    else:
        arguments.append("HEAD")

    changed: dict[str, set[int] | None] = _diff_added_lines(root, arguments)

    if not staged:
        untracked = _git_output(
            root, ["ls-files", "--others", "--exclude-standard", "-z"]
        )

        for name in untracked.split("\0"):
            if name.endswith(".md"):
                changed[name] = None

    return changed


def _check_paths(paths: list[str]) -> tuple[int, list[Failure]]:
    """Check explicit files or directories."""
    failures: list[Failure] = []

    for raw in paths:
        target = Path(raw)

        if target.is_dir():
            failures.extend(find_failures(target))
            continue

        if not target.is_file():
            print(f"markdown_style: no such path: {raw}", file=sys.stderr)

            return 2, []

        source = target.read_text(encoding="utf-8")

        failures.extend(check_source(raw, source))

    return 0, failures


def main(argv: list[str] | None = None) -> int:
    """Run the Markdown style check and return a process exit code."""
    parser = argparse.ArgumentParser(description=__doc__)

    parser.add_argument("paths", nargs="*", help="files or directories to check")
    parser.add_argument("--root", default=".", help="repository root to scan")
    parser.add_argument(
        "--scope",
        default=DEFAULT_SCOPE,
        help="repository-relative directory to scan",
    )

    mode = parser.add_mutually_exclusive_group()

    mode.add_argument("--staged", action="store_true", help="check staged lines")
    mode.add_argument("--changed", action="store_true", help="check changed lines")

    args = parser.parse_args(argv)

    if args.paths:
        status, failures = _check_paths(args.paths)

        if status != 0:
            return status
    else:
        root = Path(args.root).resolve()
        changed = None

        if args.staged or args.changed:
            try:
                changed = changed_lines(root, staged=args.staged)
            except RuntimeError as error:
                print(f"markdown_style: {error}", file=sys.stderr)

                return 2

        failures = find_failures(root, changed, args.scope)

    for failure in failures:
        print(failure.render(), file=sys.stderr)

    if failures:
        print(f"markdown_style: {len(failures)} finding(s)", file=sys.stderr)

        return 1

    print("markdown_style: ok")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
