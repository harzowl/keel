#!/usr/bin/env python3
"""Tests for the C and C++ statement spacing checker."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from statement_spacing import check_source


def failure_lines(source: str, path: str = "sample.cpp") -> list[int]:
    """Return reported line numbers for a source snippet."""
    return [failure.line for failure in check_source(path, source)]


class StatementSpacingTests(unittest.TestCase):
    """Check statement grouping and line reporting."""

    def test_assignment_groups_need_blank_lines_around_other_statements(self) -> None:
        failing = """\
void sample(int n) {
    int result = 0;
    print(result);
    result += n;
    print(result);
}
"""

        self.assertEqual(failure_lines(failing), [3, 4, 5])

        passing = """\
void sample(int n) {
    int result = 0;
    int other = n;
    result += other;

    print(result);
    print(n);
}
"""

        self.assertEqual(failure_lines(passing), [])

    def test_compound_block_fails_between_assignment_and_return(self) -> None:
        source = """\
int total(int n) {
    int result = 0;
    for (int i = 0; i < n; ++i) {
        result += i;
    }
    return result;
}
"""

        self.assertEqual(failure_lines(source), [3, 6])

    def test_compound_block_passes_with_blank_lines(self) -> None:
        source = """\
int total(int n) {
    int result = 0;

    for (int i = 0; i < n; ++i) {
        result += i;
    }

    return result;
}
"""

        self.assertEqual(failure_lines(source), [])

    def test_single_statement_bodies_do_not_need_blank_lines(self) -> None:
        source = """\
void sample(int flag) {
    if (flag)
        flag = 1;

    return;
}
"""

        self.assertEqual(failure_lines(source), [])

    def test_single_statement_body_still_requires_block_separation(self) -> None:
        source = """\
void sample(int flag) {
    if (flag)
        flag = 1;
    return;
}
"""

        self.assertEqual(failure_lines(source), [4])

    def test_standalone_braced_block_is_compound(self) -> None:
        source = """\
void sample() {
    int value = 1;
    {
        value = 2;
    }
    return;
}
"""

        self.assertEqual(failure_lines(source), [3, 6])

    def test_do_while_and_try_catch_are_single_compounds(self) -> None:
        source = """\
void sample() {
    int value = 0;

    do {
        --value;
    } while (value > 0);

    try {
        throw value;
    } catch (...) {
        value = 1;
    }

    return;
}
"""

        self.assertEqual(failure_lines(source), [])

    def test_compound_clause_chains_need_no_extra_blanks(self) -> None:
        source = """\
void sample(int value) {
    int result = 0;

    if (value > 0) {
        result = 1;
    } else if (value < 0) {
        result = -1;
    } else {
        result = 0;
    }

    switch (result) {
    case 1:
        result = 2;

        break;
    default:
        result = 3;

        break;
    }

    return;
}
"""

        self.assertEqual(failure_lines(source), [])

    def test_labels_are_not_compound_blocks(self) -> None:
        source = """\
void sample(int value) {
    int result = 0;

    if (value) {
        result = 1;
    }

    goto done;

done:
    result += 1;
    result += 2;
}
"""

        self.assertEqual(failure_lines(source), [])

    def test_single_statement_control_body_does_not_check_clauses(self) -> None:
        source = """\
void sample(int flag) {
    if (flag)
        if (flag > 1)
            flag = 2;

    return;
}
"""

        self.assertEqual(failure_lines(source), [])

    def test_multiline_statements_use_end_line(self) -> None:
        source = """\
void sample() {
    int value =
        1 + 2;
    if (value) {
        value += 1;
    }
    return;
}
"""

        self.assertEqual(failure_lines(source), [4, 7])

    def test_multiline_statements_pass_with_blank_lines(self) -> None:
        source = """\
void sample() {
    int value =
        1 + 2;

    if (value) {
        value += 1;
    }

    return;
}
"""

        self.assertEqual(failure_lines(source), [])

    def test_local_union_declaration_is_one_statement(self) -> None:
        source = """\
void sample(int value) {
    union { int number; float real; } converted;
    print(converted.number);
}
"""

        self.assertEqual(failure_lines(source), [3])

    def test_parenthesized_expressions_stay_together(self) -> None:
        source = """\
void sample(int left, int right) {
    left < right;
    static_cast<int>(right);
    sample(left, right);
}
"""

        self.assertEqual(failure_lines(source), [])

    def test_template_declaration_is_still_a_declaration(self) -> None:
        source = """\
void sample() {
    std::vector<int> values;
    print(values);
}
"""

        self.assertEqual(failure_lines(source), [3])

    def test_comments_literals_and_preprocessor_lines_are_ignored(self) -> None:
        source = """\
#define BLOCK(x) do { x; } while (0)
#define MULTI(x) \\
    if (x) { \\
        x; \\
    }

const char *text = "if (x) { ; }";

// int fake = 1;
void sample() {
    const char *value = "return;";
    /* } ; */

    print(value);
}
"""

        self.assertEqual(failure_lines(source), [])

    def test_reports_path_and_line(self) -> None:
        failures = check_source(
            "source.cpp",
            "void sample() {\n    int value = 1;\n    print(value);\n}\n",
        )

        self.assertEqual(len(failures), 1)
        self.assertEqual(failures[0].path, "source.cpp")
        self.assertEqual(failures[0].line, 3)
        self.assertIn("source.cpp:3:", failures[0].render())

    def test_c_source_uses_the_same_spacing_rule(self) -> None:
        source = """\
static int sample(int value) {
    int result = value;
    return result;
}
"""

        self.assertEqual(failure_lines(source, "sample.c"), [3])


if __name__ == "__main__":
    unittest.main()
