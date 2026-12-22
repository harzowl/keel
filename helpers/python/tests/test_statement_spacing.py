#!/usr/bin/env python3
"""Tests for the Python statement spacing checker."""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from statement_spacing import check_source, find_failures, main


def failure_lines(source: str) -> list[int]:
    """Return reported line numbers for one source snippet."""
    return [failure.line for failure in check_source("sample.py", source)]


class AssignmentSpacingTest(unittest.TestCase):
    """Check grouping of assignments and other statements."""

    def test_consecutive_assignments_stay_together(self) -> None:
        source = """\
def sample():
    result = 0
    result += 1
    other: int = 2
    other: int
"""

        self.assertEqual(failure_lines(source), [])

    def test_assignment_next_to_call_needs_a_blank_line(self) -> None:
        source = """\
def sample():
    result = 0
    print(result)
"""

        self.assertEqual(failure_lines(source), [3])

    def test_call_next_to_assignment_needs_a_blank_line(self) -> None:
        source = """\
def sample():
    print("start")
    result = 0
"""

        self.assertEqual(failure_lines(source), [3])

    def test_consecutive_plain_statements_stay_together(self) -> None:
        source = """\
def sample():
    print("one")
    print("two")
"""

        self.assertEqual(failure_lines(source), [])

    def test_raise_is_not_treated_as_return(self) -> None:
        source = """\
def sample():
    print("start")
    raise RuntimeError("stop")
"""

        self.assertEqual(failure_lines(source), [])


class CompoundBlockSpacingTest(unittest.TestCase):
    """Check spacing around compound statements."""

    def test_issue_example_fails_without_blanks(self) -> None:
        source = """\
def total(values):
    result = 0
    for value in values:
        result += value
    return result
"""

        self.assertEqual(failure_lines(source), [3, 5])

    def test_issue_example_passes_with_blanks(self) -> None:
        source = """\
def total(values):
    result = 0

    for value in values:
        result += value

    return result
"""

        self.assertEqual(failure_lines(source), [])

    def test_compound_blocks_need_blanks_before_and_after(self) -> None:
        source = """\
def sample(flag):
    if flag:
        print("yes")
    print("done")

    while flag:
        flag = False
    print("after")
"""

        self.assertEqual(failure_lines(source), [4, 8])

    def test_compound_forms_are_all_blocks(self) -> None:
        source = """\
def sample(value):
    match value:
        case 1:
            print("one")
    print("done")

    try:
        print("try")
    except ValueError:
        print("error")
    print("after")

    with open("file", encoding="utf-8"):
        print("with")
    print("done")

    def nested():
        pass
    print("after")
"""

        self.assertEqual(failure_lines(source), [5, 11, 15, 19])

    def test_async_forms_are_blocks(self) -> None:
        source = """\
async def sample(items):
    print("start")
    async with lock:
        pass
    async for item in items:
        print(item)
    return items
"""

        self.assertEqual(failure_lines(source), [3, 5, 7])

    def test_clause_chains_count_as_one_block(self) -> None:
        source = """\
def sample(value):
    result = 0

    if value > 0:
        result = 1
    elif value < 0:
        result = -1
    else:
        result = 0

    for item in [value]:
        result += item
    else:
        result += 1

    try:
        result += 1
    except ValueError:
        result = 0
    else:
        result += 2
    finally:
        result += 3

    return result
"""

        self.assertEqual(failure_lines(source), [])

    def test_statements_inside_clauses_are_checked(self) -> None:
        source = """\
def sample(flag):
    if flag:
        result = 1
        print(result)
"""

        self.assertEqual(failure_lines(source), [4])


class SpanSpacingTest(unittest.TestCase):
    """Check statement line spans for decorators and multiline statements."""

    def test_decorator_line_starts_the_statement(self) -> None:
        source = """\
def outer():
    result = 1
    @decorator
    def inner():
        pass

    return result
"""

        self.assertEqual(failure_lines(source), [3])

    def test_decorated_statement_with_blank_line_passes(self) -> None:
        source = """\
def outer():
    result = 1

    @decorator(
        value=1
    )
    def inner():
        pass

    return result
"""

        self.assertEqual(failure_lines(source), [])

    def test_multiline_assignment_uses_its_end_line(self) -> None:
        source = """\
def sample():
    result = (
        1
        + 2
    )
    print(result)
"""

        self.assertEqual(failure_lines(source), [6])

    def test_multiline_assignment_with_blank_line_passes(self) -> None:
        source = """\
def sample():
    result = (
        1
        + 2
    )

    print(result)
"""

        self.assertEqual(failure_lines(source), [])

    def test_multiline_call_next_to_assignment_fails_at_next_line(self) -> None:
        source = """\
def sample():
    print(
        "value"
    )
    result = 1
"""

        self.assertEqual(failure_lines(source), [5])


class DocstringSpacingTest(unittest.TestCase):
    """Check leading docstring exemptions."""

    def test_leading_docstrings_do_not_force_blank_lines(self) -> None:
        source = '''\
"""Module docstring."""
VALUE = 1


def sample():
    """Function docstring."""
    return VALUE


class Sample:
    """Class docstring."""
    def method(self):
        pass
'''

        self.assertEqual(failure_lines(source), [])

    def test_non_leading_string_is_not_a_docstring(self) -> None:
        source = """\
def sample():
    result = 1

    "not a docstring"
    return result
"""

        self.assertEqual(failure_lines(source), [5])

    def test_spacing_after_docstring_is_still_checked(self) -> None:
        source = """\
def sample():
    \"\"\"Docstring.\"\"\"
    result = 1
    print(result)
"""

        self.assertEqual(failure_lines(source), [4])


class RepositoryScanTest(unittest.TestCase):
    """Check path reporting and directory scanning."""

    def test_reports_file_path_and_line_number(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            (root / "bad.py").write_text(
                "result = 1\nprint(result)\n", encoding="utf-8"
            )
            (root / "good.py").write_text(
                "result = 1\n\nprint(result)\n", encoding="utf-8"
            )

            failures = find_failures(root)

            self.assertEqual(len(failures), 1)
            self.assertEqual(failures[0].path, "bad.py")
            self.assertEqual(failures[0].line, 2)
            self.assertIn("bad.py:2:", failures[0].render())
            self.assertIn("blank line", failures[0].render())

    def test_command_line_returns_failure_and_prints_location(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            (root / "bad.py").write_text(
                "result = 1\nprint(result)\n", encoding="utf-8"
            )

            stderr = io.StringIO()

            with contextlib.redirect_stderr(stderr):
                status = main(["--root", str(root)])

            self.assertEqual(status, 1)

            output = stderr.getvalue()

            self.assertIn("bad.py:2:", output)
            self.assertIn("blank line", output)

    def test_command_line_accepts_clean_directory(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            (root / "good.py").write_text(
                "result = 1\n\nprint(result)\n", encoding="utf-8"
            )

            stdout = io.StringIO()

            with contextlib.redirect_stdout(stdout):
                status = main(["--root", str(root)])

            self.assertEqual(status, 0)
            self.assertEqual(stdout.getvalue(), "statement_spacing: ok\n")

    def test_syntax_error_is_reported_as_failure(self) -> None:
        failures = check_source("broken.py", "def sample(:\n    pass\n")

        self.assertEqual(len(failures), 1)
        self.assertEqual(failures[0].path, "broken.py")
        self.assertGreaterEqual(failures[0].line, 1)
        self.assertIn("could not parse", failures[0].render())


if __name__ == "__main__":
    unittest.main()
