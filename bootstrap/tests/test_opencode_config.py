#!/usr/bin/env python3
"""Tests for rendered project OpenCode MCP configuration."""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import render_opencode

REPO_ROOT = Path(__file__).resolve().parents[2]
TEMPLATE = (
    REPO_ROOT
    / "presets"
    / "rust-workspace"
    / "templates"
    / ".opencode"
    / "opencode.json"
)
LOCAL_COMMANDS = {
    "audio-mcp",
    "bevy-fairy",
    "bevy_brp_mcp",
    "codebase-memory-mcp",
    "dap-mcp-server",
    "mcp-nixos",
    "talkthrough-mcp",
}


class OpenCodeConfigTest(unittest.TestCase):
    """Check portable MCP server rendering."""

    def render_servers(self, available: set[str]) -> dict:
        """Render the template with the requested local commands available."""
        rendered = render_opencode.render(
            TEMPLATE.read_text(encoding="utf-8"),
            "docs/repo-kit",
            available,
        )
        config = json.loads(rendered)

        return config["mcp"]["servers"]

    def test_remote_servers_are_always_present(self) -> None:
        servers = self.render_servers(set())

        self.assertEqual(set(servers), {"context7", "cratesio-mcp", "deepwiki"})

    def test_available_local_servers_are_included_without_markers(self) -> None:
        servers = self.render_servers(LOCAL_COMMANDS)

        self.assertEqual(
            set(servers),
            {
                "audio-intelligence",
                "bevy-brp",
                "bevy-fairy",
                "codebase-memory",
                "context7",
                "cratesio-mcp",
                "dap",
                "deepwiki",
                "nixos",
                "talkthrough",
            },
        )
        self.assertEqual(servers["audio-intelligence"]["command"], ["audio-mcp"])
        self.assertEqual(servers["bevy-brp"]["command"], ["bevy_brp_mcp"])
        self.assertEqual(servers["dap"]["command"], ["dap-mcp-server"])
        self.assertEqual(servers["talkthrough"]["command"], ["talkthrough-mcp"])
        self.assertNotIn("memory", servers)
        self.assertNotIn("x-repo-kit-requires", json.dumps(servers))

    def test_rendered_file_uses_inline_arrays(self) -> None:
        rendered = render_opencode.render(
            TEMPLATE.read_text(encoding="utf-8"),
            "docs/repo-kit",
            LOCAL_COMMANDS,
        )

        self.assertIn('  "skills": ["docs/repo-kit/skills"],', rendered)
        self.assertIn('        "command": ["audio-mcp"]', rendered)
        self.assertIn('        "command": ["dap-mcp-server"]', rendered)
        self.assertIn('        "command": ["talkthrough-mcp"]', rendered)

    def test_missing_local_servers_are_omitted(self) -> None:
        servers = self.render_servers({"codebase-memory-mcp"})

        self.assertIn("codebase-memory", servers)
        self.assertNotIn("audio-intelligence", servers)
        self.assertNotIn("bevy-brp", servers)
        self.assertNotIn("bevy-fairy", servers)
        self.assertNotIn("dap", servers)
        self.assertNotIn("nixos", servers)
        self.assertNotIn("talkthrough", servers)


if __name__ == "__main__":
    unittest.main()
