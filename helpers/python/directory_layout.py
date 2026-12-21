#!/usr/bin/env python3
"""Check repository directories for flat file piles and numbered chunks."""

from __future__ import annotations

import argparse
import fnmatch
import os
import re
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

DEFAULT_BUDGET = 12
DEFAULT_EXTENSIONS: tuple[str, ...] = (
    ".rs",
    ".py",
    ".sh",
    ".ts",
    ".tsx",
    ".js",
    ".jsx",
    ".c",
    ".cc",
    ".cpp",
    ".h",
    ".hpp",
)
NUMBERED_SIBLING_LIMIT = 4
SKIPPED_DIRECTORIES = {
    ".git",
    "target",
    "node_modules",
    "__pycache__",
    ".ruff_cache",
    ".mypy_cache",
    ".pytest_cache",
    ".venv",
    "venv",
    "dist",
    "build",
}
_NUMBERED_STEM = re.compile(r"^(?P<stem>.+)_(?P<number>\d+)$")


@dataclass(frozen=True)
class Config:
    """Directory layout settings loaded from a consumer configuration file."""

    budget: int = DEFAULT_BUDGET
    extensions: tuple[str, ...] = DEFAULT_EXTENSIONS
    roots: tuple[str, ...] = ("src",)
    exemptions: tuple[str, ...] = ()


@dataclass(frozen=True)
class Failure:
    """One failing layout finding for a directory."""

    path: str
    message: str

    def render(self) -> str:
        """Format the finding in deterministic path-first form."""

        return f"{self.path}: {self.message}"


@dataclass(frozen=True)
class Warning:
    """One non-fatal directory layout warning."""

    path: str
    message: str

    def render(self) -> str:
        """Format the warning in deterministic path-first form."""

        return f"{self.path}: warning: {self.message}"


def load_config(path: Path) -> Config:
    """Load directory layout settings from a TOML file."""

    if not path.exists():
        return Config()

    data = tomllib.loads(path.read_text(encoding="utf-8"))
    section = data.get("layout", {})

    if not isinstance(section, dict):
        raise ValueError("layout must be a TOML table")

    budget = section.get("budget", DEFAULT_BUDGET)

    if not isinstance(budget, int) or isinstance(budget, bool) or budget < 1:
        raise ValueError("layout.budget must be a positive integer")

    extensions = section.get("extensions", DEFAULT_EXTENSIONS)
    roots = section.get("roots", Config.roots)
    exemptions = section.get("exemptions", Config.exemptions)

    return Config(
        budget=budget,
        extensions=tuple(str(item) for item in extensions),
        roots=tuple(str(item) for item in roots),
        exemptions=tuple(str(item) for item in exemptions),
    )


def is_exempt(relative: str, config: Config) -> bool:
    """Return whether a repository-relative directory matches an exemption."""

    normalized = relative.strip("/")

    for raw in config.exemptions:
        pattern = raw.strip("/")

        if fnmatch.fnmatch(normalized, pattern):
            return True

        if pattern.endswith("/**") and fnmatch.fnmatch(normalized, pattern[:-3]):
            return True

    return False


def scan_layout(root: Path, config: Config) -> tuple[list[Failure], list[Warning]]:
    """Walk configured roots and return sorted failures and warnings."""

    failures: list[Failure] = []
    warnings: list[Warning] = []

    for raw_root in config.roots:
        target = root / raw_root

        if target.is_dir():
            walk_root(root, target, config, failures, warnings)

    failures.sort(key=lambda failure: (failure.path, failure.message))
    warnings.sort(key=lambda warning: (warning.path, warning.message))

    return failures, warnings


def find_failures(root: Path, config: Config) -> list[Failure]:
    """Walk configured roots and return sorted failing layout findings."""

    return scan_layout(root, config)[0]


def find_warnings(root: Path, config: Config) -> list[Warning]:
    """Walk configured roots and return sorted non-fatal layout warnings."""

    return scan_layout(root, config)[1]


def walk_root(
    root: Path,
    target: Path,
    config: Config,
    failures: list[Failure],
    warnings: list[Warning],
) -> None:
    """Check every non-exempt directory under one configured root."""

    for current, directories, files in os.walk(target):
        current_path = Path(current)
        relative = current_path.relative_to(root).as_posix()
        directories[:] = sorted(
            directory
            for directory in directories
            if directory not in SKIPPED_DIRECTORIES
        )

        if relative != "." and is_exempt(relative, config):
            directories[:] = []

            continue

        source_files = sorted(
            name for name in files if Path(name).suffix in config.extensions
        )

        check_directory(relative, source_files, config, failures, warnings)


def check_directory(
    relative: str,
    files: list[str],
    config: Config,
    failures: list[Failure],
    warnings: list[Warning],
) -> None:
    """Check one directory's direct source files."""

    label = relative or "."
    count = len(files)

    if count > config.budget:
        warnings.append(
            Warning(
                label,
                f"{count} source files exceed recommended limit {config.budget}; consider splitting by subsystem/domain",
            )
        )

    for stem, extension, names in numbered_siblings(files):
        failures.append(
            Failure(
                label,
                f"numbered sibling chunks {stem}{extension}: "
                f"{', '.join(names)}; group by subsystem/domain instead",
            )
        )


def numbered_siblings(files: list[str]) -> list[tuple[str, str, list[str]]]:
    """Group direct files sharing a numbered stem and extension."""

    groups: dict[tuple[str, str], list[str]] = {}

    for name in files:
        path = Path(name)
        match = _NUMBERED_STEM.match(path.stem)

        if match is None:
            continue

        key = (match.group("stem"), path.suffix)

        groups.setdefault(key, []).append(name)

    groups_found = [
        (stem, extension, sorted(names))
        for (stem, extension), names in groups.items()
        if len(names) >= NUMBERED_SIBLING_LIMIT
    ]

    groups_found.sort(key=lambda entry: (entry[0], entry[1]))

    return groups_found


def main(argv: list[str] | None = None) -> int:
    """Run the directory layout check and return a process exit code."""

    parser = argparse.ArgumentParser(description=__doc__)

    parser.add_argument("--root", default=".", help="repository root to scan")
    parser.add_argument(
        "--config",
        default="directory_layout.toml",
        help="directory layout config path",
    )

    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    config_path = Path(args.config)

    if not config_path.is_absolute():
        config_path = root / config_path

    config = load_config(config_path)
    failures, warnings = scan_layout(root, config)

    for warning in warnings:
        print(warning.render(), file=sys.stderr)

    for failure in failures:
        print(failure.render(), file=sys.stderr)

    if failures:
        print(f"directory_layout: {len(failures)} finding(s)", file=sys.stderr)

        return 1

    print("directory_layout: ok")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
