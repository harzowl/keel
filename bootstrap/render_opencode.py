#!/usr/bin/env python3
"""Render the preset OpenCode config with available local MCP servers."""

from __future__ import annotations

import json
import shutil
import sys
from pathlib import Path
from typing import Any


def format_json(value: Any, indent: int = 0) -> str:
    """Format JSON with inline arrays to match Prettier output."""
    if isinstance(value, dict):
        if not value:
            return "{}"

        lines = ["{"]
        entries = list(value.items())

        for index, (key, item) in enumerate(entries):
            comma = "," if index + 1 < len(entries) else ""

            lines.append(
                f"{' ' * (indent + 2)}{json.dumps(key)}: "
                f"{format_json(item, indent + 2)}{comma}"
            )

        lines.append(f"{' ' * indent}}}")

        return "\n".join(lines)

    if isinstance(value, list):
        return json.dumps(value)

    return json.dumps(value)


def render(
    text: str,
    submodule_path: str,
    available: set[str] | None = None,
) -> str:
    """Filter unavailable local MCP servers and replace the submodule path."""
    config: dict[str, Any] = json.loads(text)
    servers = config.get("mcp", {}).get("servers", {})

    for name, server in list(servers.items()):
        requirement = server.pop("x-repo-kit-requires", None)

        if requirement is None and server.get("type") == "local":
            command = server.get("command") or []
            requirement = command[0] if command else None

        if requirement is None:
            continue

        installed = (
            requirement in available
            if available is not None
            else shutil.which(requirement) is not None
        )

        if not installed:
            del servers[name]

    rendered = format_json(config) + "\n"

    return rendered.replace("{{REPO_KIT_PATH}}", submodule_path)


def main(argv: list[str]) -> int:
    """Render TEMPLATE to DEST with the consumer submodule path."""
    if len(argv) != 4:
        print(
            "usage: render_opencode.py TEMPLATE DEST SUBMODULE_PATH",
            file=sys.stderr,
        )

        return 2

    template = Path(argv[1])
    dest = Path(argv[2])

    dest.write_text(
        render(template.read_text(encoding="utf-8"), argv[3]),
        encoding="utf-8",
    )

    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
