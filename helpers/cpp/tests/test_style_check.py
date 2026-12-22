#!/usr/bin/env python3
"""Tests for the C and C++ token-level style checker."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from style_check import check_source


def messages(source: str, path: str = "sample.cpp") -> list[str]:
    """Return failure messages for one source snippet."""
    return [failure.message for failure in check_source(path, source)]


class WarningSuppressionTests(unittest.TestCase):
    """Check suppression comment and pragma detection."""

    def test_nolint_comments_are_rejected(self) -> None:
        source = """\
// NOLINT
int value = 1; // NOLINTNEXTLINE
"""
        found = messages(source)

        self.assertEqual(found.count("remove the NOLINT suppression"), 2)

    def test_warning_pragmas_and_wno_flags_are_rejected(self) -> None:
        source = """\
#pragma warning(disable: 4996)
#pragma GCC diagnostic ignored "-Wunused"
// Build with -Wno-unused-variable if needed.
int value = 1;
"""
        found = messages(source)

        self.assertTrue(
            any("warning suppression pragma" in message for message in found)
        )
        self.assertTrue(any("-Wno-*" in message for message in found))

    def test_clean_preprocessor_lines_pass(self) -> None:
        source = """\
#pragma once
#define VALUE 1
int value = VALUE;
"""

        self.assertEqual(messages(source), [])


class CastTests(unittest.TestCase):
    """Check C-style cast detection in C++."""

    def test_c_style_casts_in_cpp_are_rejected(self) -> None:
        source = """\
int convert(void *pointer, double value) {
    int *typed = (int *)pointer;
    auto reference = (const Foo &)value;
    return (int)value + static_cast<int>(value);
}
"""
        found = messages(source)

        self.assertEqual(found.count("use a named cast instead of a C-style cast"), 3)

    def test_c_style_casts_are_allowed_in_c(self) -> None:
        source = """\
int convert(void *pointer) {
    int *typed = (int *)pointer;
    return *typed;
}
"""

        self.assertEqual(messages(source, "sample.c"), [])

    def test_named_casts_calls_and_declarations_pass(self) -> None:
        source = """\
void parse(const ByteReader &reader, int value);
bool sample(bool Ready, int value) {
    if (Ready)
        return static_cast<bool>(value);

    return parse(reader, value);
}
"""

        self.assertEqual(messages(source), [])


class NamingTests(unittest.TestCase):
    """Check banned generic and numbered names."""

    def test_generic_component_type_names_are_rejected(self) -> None:
        source = """\
struct Vector2 { int x; int y; };
Matrix4 transform;
Position offset;
"""
        found = messages(source)

        self.assertTrue(any("Vector2" in message for message in found))
        self.assertTrue(any("Matrix4" in message for message in found))

    def test_numbered_field_and_parameter_names_are_rejected(self) -> None:
        source = """\
struct Sample {
    int row0;
    int width;
};
void sample(int parameter_2, int height);
"""
        found = messages(source)

        self.assertTrue(any("row0" in message for message in found))
        self.assertTrue(any("parameter_2" in message for message in found))
        self.assertEqual(len(found), 2)

    def test_function_calls_with_numbered_arguments_pass(self) -> None:
        source = """\
int sample(int value) {
    int value2 = value;
    std::memcpy(destination, source, value2);

    return static_cast<int>(std::floor(value2) + values2[0] * scale2);
}
"""

        self.assertEqual(messages(source), [])


class LayoutTests(unittest.TestCase):
    """Check duplicate structure layout detection."""

    def test_duplicate_layouts_are_rejected(self) -> None:
        source = """\
struct FirstColor {
    unsigned char red;
    unsigned char green;
    unsigned char blue;
    unsigned char alpha;
};

struct SecondColor {
    unsigned char red;
    unsigned char green;
    unsigned char blue;
    unsigned char alpha;
};
"""
        found = messages(source)

        self.assertTrue(
            any("duplicate layout of 'FirstColor'" in message for message in found)
        )

    def test_distinct_layouts_pass(self) -> None:
        source = """\
struct Point {
    int x;
    int y;
};

struct Extents {
    int width;
    int height;
};
"""

        self.assertEqual(messages(source), [])


if __name__ == "__main__":
    unittest.main()
