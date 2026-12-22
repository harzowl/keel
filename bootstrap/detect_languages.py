#!/usr/bin/env python3
"""Print the language and build markers found in a repository."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

PYTHON_MARKERS = {"pyproject.toml", "setup.py", "setup.cfg"}
CPP_MARKERS = {"CMakeLists.txt", "Makefile", "meson.build"}
CPP_SUFFIXES = {".c", ".cc", ".cpp", ".cxx", ".h", ".hh", ".hpp", ".hxx"}


def files(root: Path) -> list[str]:
    """Return tracked and untracked non-ignored paths."""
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

    return [path for path in result.stdout.decode("utf-8").split("\0") if path]


def detect(paths: list[str]) -> list[str]:
    """Return the detected language and build markers."""
    names = {Path(path).name for path in paths}
    suffixes = {Path(path).suffix for path in paths}
    found = set()

    if "Cargo.toml" in names:
        found.add("rust")

    if (
        names & PYTHON_MARKERS
        or any(
            name.startswith("requirements") and name.endswith(".txt") for name in names
        )
        or ".py" in suffixes
    ):
        found.add("python")

    if names & CPP_MARKERS or suffixes & CPP_SUFFIXES:
        found.add("c")

    if "CMakeLists.txt" in names:
        found.add("cmake")

    if "Makefile" in names:
        found.add("make")

    if "meson.build" in names:
        found.add("meson")

    return sorted(found)


def main(argv: list[str]) -> int:
    """Print the detected markers separated by spaces."""
    if len(argv) != 2:
        print("usage: detect_languages.py ROOT", file=sys.stderr)

        return 2

    print(" ".join(detect(files(Path(argv[1])))))

    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
