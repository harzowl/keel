#!/usr/bin/env python3
"""Tests for bootstrap language detection and flake rendering."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import detect_languages
import render_flake

TEMPLATE = (
    Path(__file__).resolve().parents[2]
    / "presets"
    / "rust-workspace"
    / "templates"
    / "flake.nix"
)


class DetectLanguagesTest(unittest.TestCase):
    """Check marker detection."""

    def test_empty_repository(self) -> None:
        self.assertEqual(detect_languages.detect([]), [])

    def test_detects_all_supported_markers(self) -> None:
        paths = [
            "Cargo.toml",
            "pyproject.toml",
            "src/main.cpp",
            "CMakeLists.txt",
            "Makefile",
            "meson.build",
        ]

        self.assertEqual(
            detect_languages.detect(paths),
            ["c", "cmake", "make", "meson", "python", "rust"],
        )

    def test_python_markers(self) -> None:
        self.assertIn("python", detect_languages.detect(["requirements-dev.txt"]))
        self.assertIn("python", detect_languages.detect(["tools/run.py"]))
        self.assertNotIn("python", detect_languages.detect(["README.md"]))


class RenderFlakeTest(unittest.TestCase):
    """Check rendered dev shell contents."""

    def setUp(self) -> None:
        self.template = TEMPLATE.read_text(encoding="utf-8")

    def test_no_languages_has_no_rust(self) -> None:
        result = render_flake.render(self.template, set())

        self.assertIn('description = "Development shell";', result)
        self.assertIn("taplo", result)
        self.assertIn("mistune", result)
        self.assertIn("ruff", result)
        self.assertIn("shellcheck", result)
        self.assertIn("typos", result)
        self.assertNotIn("cargo-nextest", result)
        self.assertNotIn("mold", result)
        self.assertNotIn("rust", result)
        self.assertNotIn("stdenv.cc", result)
        self.assertNotIn("{{", result)

    def test_rust_and_python(self) -> None:
        result = render_flake.render(self.template, {"rust", "python"})

        self.assertIn('description = "Rust and Python development shell";', result)
        self.assertIn("rust-overlay", result)
        self.assertIn('rust-bin.stable."1.100.1".default', result)
        self.assertIn("cargo-llvm-cov", result)
        self.assertIn("cargo-machete", result)
        self.assertIn("cargo-mutants", result)
        self.assertIn("cargo-nextest", result)
        self.assertIn("mold", result)
        self.assertIn("ruff", result)
        self.assertNotIn("{{", result)

    def test_cpp_build_markers(self) -> None:
        result = render_flake.render(self.template, {"c", "cmake", "make", "meson"})

        self.assertIn('description = "C/C++ development shell";', result)
        self.assertIn("stdenv.cc", result)
        self.assertIn("cmake", result)
        self.assertIn("gnumake", result)
        self.assertIn("meson", result)
        self.assertIn("ninja", result)
        self.assertNotIn("rust", result)
        self.assertNotIn("{{", result)


if __name__ == "__main__":
    unittest.main()
