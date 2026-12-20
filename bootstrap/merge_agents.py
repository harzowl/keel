#!/usr/bin/env python3
"""Merge the managed repo-kit block into AGENTS.md."""

from __future__ import annotations

import sys
from pathlib import Path

START = "<!-- repo-kit:start -->"
END = "<!-- repo-kit:end -->"


def main(argv: list[str]) -> int:
    """Update the target file between the managed markers."""
    if len(argv) != 3:
        print("usage: merge_agents.py AGENTS.md SECTION.md", file=sys.stderr)

        return 2

    target = Path(argv[1])
    block = Path(argv[2]).read_text(encoding="utf-8").strip()

    if not block.startswith(START) or not block.endswith(END):
        print("section must start and end with the managed markers", file=sys.stderr)

        return 1

    if not target.exists():
        target.write_text("# Agent entry point\n\n" + block + "\n", encoding="utf-8")

        return 0

    text = target.read_text(encoding="utf-8")

    if START in text and END in text:
        before = text.split(START, 1)[0]
        after = text.split(END, 1)[1]

        target.write_text(before + block + after, encoding="utf-8")

        return 0

    target.write_text(text.rstrip("\n") + "\n\n" + block + "\n", encoding="utf-8")

    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
