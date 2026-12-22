#!/usr/bin/env python3
"""Render the preset flake from detected language markers."""

from __future__ import annotations

import sys
from pathlib import Path

BASE_PACKAGES = [
    "nixfmt",
    "prettier",
    "(python3.withPackages (ps: [ ps.mistune ]))",
    "ruff",
    "shellcheck",
    "shfmt",
    "taplo",
    "typos",
]


def description(languages: set[str]) -> str:
    """Return the flake description for the detected languages."""
    names = []

    if "rust" in languages:
        names.append("Rust")

    if "python" in languages:
        names.append("Python")

    if "c" in languages:
        names.append("C/C++")

    if not names:
        return "Development shell"

    if len(names) == 1:
        return f"{names[0]} development shell"

    return f"{', '.join(names[:-1])} and {names[-1]} development shell"


def packages(languages: set[str]) -> list[str]:
    """Return the dev shell packages for the detected languages."""
    result = list(BASE_PACKAGES)

    if "c" in languages:
        result.append("stdenv.cc")

    if "cmake" in languages:
        result.append("cmake")

    if "make" in languages:
        result.append("gnumake")

    if "meson" in languages:
        result.extend(["meson", "ninja"])

    if "rust" in languages:
        result.extend(
            [
                "cargo-llvm-cov",
                "cargo-machete",
                "cargo-mutants",
                "cargo-nextest",
                "mold",
                'rust-bin.stable."1.100.1".default',
            ]
        )

    return result


def marker_lines(name: str, languages: set[str]) -> list[str]:
    """Return the lines that replace a template marker."""
    if name == "FLAKE_INPUTS":
        if "rust" not in languages:
            return []

        return [
            "rust-overlay = {",
            '  url = "github:oxalica/rust-overlay";',
            '  inputs.nixpkgs.follows = "nixpkgs";',
            "};",
        ]

    if name == "FLAKE_OVERLAYS":
        if "rust" not in languages:
            return []

        return ["overlays = [ (import inputs.rust-overlay) ];"]

    if name == "FLAKE_PACKAGES":
        return packages(languages)

    raise ValueError(f"unknown marker {name}")


def render(text: str, languages: set[str]) -> str:
    """Replace the language markers in the flake template."""
    output = []

    for line in text.splitlines(keepends=True):
        stripped = line.strip()

        if stripped.startswith("# {{") and stripped.endswith("}}"):
            name = stripped[4:-2]
            indent = line[: len(line) - len(line.lstrip())]
            marker = marker_lines(name, languages)

            output.extend(f"{indent}{part}\n" for part in marker)
            continue

        output.append(line)

    return "".join(output).replace("{{FLAKE_DESCRIPTION}}", description(languages))


def main(argv: list[str]) -> int:
    """Render TEMPLATE to DEST using the detected markers."""
    if len(argv) < 3:
        print("usage: render_flake.py TEMPLATE DEST [MARKER...]", file=sys.stderr)

        return 2

    template = Path(argv[1])
    dest = Path(argv[2])

    dest.write_text(
        render(template.read_text(encoding="utf-8"), set(argv[3:])),
        encoding="utf-8",
    )

    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
