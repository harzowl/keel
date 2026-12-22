#!/usr/bin/env python3
"""Report Python statements that lack a required blank line."""

from __future__ import annotations

import argparse
import ast
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

_ASSIGNMENT_TYPES = (ast.Assign, ast.AnnAssign, ast.AugAssign)
_COMPOUND_TYPES = (
    ast.If,
    ast.For,
    ast.AsyncFor,
    ast.While,
    ast.Try,
    ast.TryStar,
    ast.With,
    ast.AsyncWith,
    ast.Match,
    ast.FunctionDef,
    ast.AsyncFunctionDef,
    ast.ClassDef,
)
_DOCSTRING_TYPES = (ast.Module, ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)
_SKIPPED_DIRECTORIES = {".git", "target", "__pycache__", ".ruff_cache"}
_MESSAGE = "missing blank line before this statement"


@dataclass(frozen=True)
class Failure:
    """One statement-spacing failure."""

    path: str
    line: int
    message: str = _MESSAGE

    def render(self) -> str:
        """Format the failure as path:line: message."""
        return f"{self.path}:{self.line}: {self.message}"


def _is_docstring(statement: ast.stmt) -> bool:
    """Return whether a statement is a string expression."""

    return (
        isinstance(statement, ast.Expr)
        and isinstance(statement.value, ast.Constant)
        and isinstance(statement.value.value, str)
    )


def _statement_start_line(statement: ast.stmt, lines: list[str]) -> int:
    """Return the first source line of a statement, including decorators."""

    if not isinstance(statement, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
        return statement.lineno

    if not statement.decorator_list:
        return statement.lineno

    start = min(decorator.lineno for decorator in statement.decorator_list)

    while start > 1 and lines[start - 2].strip().startswith("@"):
        start -= 1

    return start


def _needs_blank_line(previous: ast.stmt, following: ast.stmt) -> bool:
    """Return whether a blank line is required between two statements."""

    if isinstance(previous, _COMPOUND_TYPES) or isinstance(following, _COMPOUND_TYPES):
        return True

    previous_assignment = isinstance(previous, _ASSIGNMENT_TYPES)
    following_assignment = isinstance(following, _ASSIGNMENT_TYPES)

    if previous_assignment != following_assignment:
        return True

    previous_return = isinstance(previous, ast.Return)
    following_return = isinstance(following, ast.Return)

    return previous_return != following_return


def _has_blank_line(lines: list[str], previous_end: int, next_start: int) -> bool:
    """Return whether a blank line separates two source lines."""

    if next_start <= previous_end + 1:
        return False

    return any(not line.strip() for line in lines[previous_end : next_start - 1])


def _check_body(
    owner: ast.AST,
    field_name: str,
    statements: list[ast.stmt],
    lines: list[str],
    path: str,
) -> list[Failure]:
    """Check adjacent statements in one statement list."""

    failures: list[Failure] = []
    leading_docstring = isinstance(owner, _DOCSTRING_TYPES) and field_name == "body"

    for index in range(len(statements) - 1):
        previous = statements[index]
        following = statements[index + 1]

        if leading_docstring and index == 0 and _is_docstring(previous):
            continue

        if not _needs_blank_line(previous, following):
            continue

        previous_end = previous.end_lineno or previous.lineno
        next_start = _statement_start_line(following, lines)

        if not _has_blank_line(lines, previous_end, next_start):
            failures.append(Failure(path, next_start))

    return failures


def check_source(path: str, source: str) -> list[Failure]:
    """Return spacing failures for one Python source file."""

    try:
        tree = ast.parse(source, filename=path)
    except SyntaxError as error:
        line = error.lineno or 1

        return [Failure(path, line, f"could not parse Python source: {error.msg}")]

    lines = source.splitlines()
    failures: list[Failure] = []

    for node in ast.walk(tree):
        for field_name, value in ast.iter_fields(node):
            if (
                isinstance(value, list)
                and value
                and all(isinstance(item, ast.stmt) for item in value)
            ):
                failures.extend(_check_body(node, field_name, value, lines, path))

    failures.sort(key=lambda failure: failure.line)

    return failures


def _walk_names(root: Path) -> list[str]:
    """Return Python paths relative to root for a non-git tree."""

    names = []

    for path in root.rglob("*.py"):
        relative = path.relative_to(root)

        if any(part in _SKIPPED_DIRECTORIES for part in relative.parts):
            continue

        names.append(relative.as_posix())

    return sorted(names)


def _candidate_names(root: Path) -> list[str]:
    """Return Python paths relative to root, preferring git's view."""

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

    return sorted(name for name in names if name.endswith(".py"))


def find_failures(root: Path) -> list[Failure]:
    """Check every Python file under a root directory."""

    failures: list[Failure] = []

    for relative in _candidate_names(root):
        path = root / relative

        try:
            source = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue

        failures.extend(check_source(relative, source))

    return failures


def main(argv: list[str] | None = None) -> int:
    """Run the statement spacing check and return an exit code."""

    parser = argparse.ArgumentParser(description=__doc__)

    parser.add_argument("paths", nargs="*", help="files or directories to check")
    parser.add_argument("--root", default=".", help="repository root to scan")

    args = parser.parse_args(argv)

    failures: list[Failure] = []

    if args.paths:
        for raw in args.paths:
            target = Path(raw)

            if target.is_dir():
                failures.extend(find_failures(target))
                continue

            if not target.is_file():
                print(f"statement_spacing: no such path: {raw}", file=sys.stderr)

                return 2

            source = target.read_text(encoding="utf-8")

            failures.extend(check_source(raw, source))
    else:
        failures = find_failures(Path(args.root))

    for failure in failures:
        print(failure.render(), file=sys.stderr)

    if failures:
        print(f"statement_spacing: {len(failures)} finding(s)", file=sys.stderr)

        return 1

    print("statement_spacing: ok")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
