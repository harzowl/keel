#!/usr/bin/env python3
"""Shared tokenization and file scanning for C and C++ checks."""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

CPP_SUFFIXES = {".c", ".cc", ".cpp", ".cxx", ".h", ".hh", ".hpp", ".hxx"}
CXX_SUFFIXES = {".cc", ".cpp", ".cxx", ".hh", ".hpp", ".hxx"}
SKIPPED_DIRECTORIES = {".git", "target", "__pycache__", ".ruff_cache"}

_PUNCTUATORS = tuple(
    sorted(
        (
            ">>=",
            "<<=",
            "->*",
            "...",
            "::",
            "->",
            "++",
            "--",
            "<<",
            ">>",
            "<=",
            ">=",
            "==",
            "!=",
            "&&",
            "||",
            "+=",
            "-=",
            "*=",
            "/=",
            "%=",
            "&=",
            "|=",
            "^=",
            ".*",
        ),
        key=len,
        reverse=True,
    )
)
_RAW_PREFIXES = ('u8R"', 'uR"', 'UR"', 'LR"', 'R"')
_STRING_PREFIXES = ('u8"', 'u"', 'U"', 'L"', '"')
_CHAR_PREFIXES = ("u8'", "u'", "U'", "L'", "'")


@dataclass(frozen=True)
class Token:
    """One C or C++ lexical token with its source position."""

    kind: str
    text: str
    line: int
    column: int


@dataclass(frozen=True)
class Failure:
    """One check failure rendered as path:line: message."""

    path: str
    line: int
    message: str

    def render(self) -> str:
        """Format the failure for terminal output."""
        return f"{self.path}:{self.line}: {self.message}"


def _advance(text: str, line: int, column: int) -> tuple[int, int]:
    """Advance a line and column position across a source fragment."""
    newlines = text.count("\n")

    if newlines == 0:
        return line, column + len(text)

    last = text.rsplit("\n", 1)[1]

    return line + newlines, len(last) + 1


def _consume_quoted(
    source: str, start: int, quote: str, line: int, column: int
) -> tuple[int, int, int]:
    """Consume a quoted literal ending at an unescaped quote."""
    index = start + len(quote)
    length = len(source)

    while index < length:
        char = source[index]

        if char == "\\":
            line, column = _advance(source[index : index + 2], line, column)
            index += 2

            continue

        if char == quote[-1]:
            line, column = _advance(source[index], line, column)
            index += 1

            return index, line, column

        line, column = _advance(char, line, column)
        index += 1

    return length, line, column


def _consume_raw_string(
    source: str, start: int, prefix: str, line: int, column: int
) -> tuple[int, int, int]:
    """Consume a C++ raw string literal."""
    index = start + len(prefix)
    delimiter_start = index
    length = len(source)

    while index < length and source[index] != "(" and index - delimiter_start <= 16:
        line, column = _advance(source[index], line, column)
        index += 1

    delimiter = source[delimiter_start:index]

    if index >= length or source[index] != "(":
        return index, line, column

    terminator = ")" + delimiter + '"'
    end = source.find(terminator, index + 1)

    if end == -1:
        end = length
    else:
        end += len(terminator)

    line, column = _advance(source[index:end], line, column)

    return end, line, column


def _consume_literal_prefix(source: str, index: int) -> tuple[str, str] | None:
    """Return the literal prefix and delimiter at a position, if any."""
    for prefix in _RAW_PREFIXES:
        if source.startswith(prefix, index):
            return "raw", prefix

    for prefix in _STRING_PREFIXES:
        if source.startswith(prefix, index):
            return "string", prefix

    for prefix in _CHAR_PREFIXES:
        if source.startswith(prefix, index):
            return "char", prefix

    return None


def tokenize(source: str) -> list[Token]:
    """Tokenize C or C++ source, keeping comments and preprocessor lines."""
    tokens: list[Token] = []
    index = 0
    line = 1
    column = 1
    length = len(source)
    code_on_line = False

    while index < length:
        char = source[index]

        if char == "\n":
            line += 1
            column = 1
            code_on_line = False
            index += 1

            continue

        if char in " \t\r\f\v":
            column += 1
            index += 1

            continue

        if char == "#" and not code_on_line:
            start = index
            start_line = line
            start_column = column

            while index < length:
                current = source[index]

                if current == "\n":
                    previous = source[index - 1] if index > 0 else ""

                    if previous == "\\":
                        line += 1
                        column = 1
                        index += 1

                        continue

                    break

                line, column = _advance(current, line, column)
                index += 1

            tokens.append(
                Token(
                    "preprocessor",
                    source[start:index].rstrip(),
                    start_line,
                    start_column,
                )
            )
            continue

        if source.startswith("//", index):
            start = index
            start_line = line
            start_column = column

            while index < length and source[index] != "\n":
                line, column = _advance(source[index], line, column)
                index += 1

            tokens.append(
                Token("comment", source[start:index], start_line, start_column)
            )
            continue

        if source.startswith("/*", index):
            start = index
            start_line = line
            start_column = column
            end = source.find("*/", index + 2)
            end = length if end == -1 else end + 2
            line, column = _advance(source[start:end], line, column)
            index = end

            tokens.append(
                Token("comment", source[start:index], start_line, start_column)
            )
            continue

        literal = _consume_literal_prefix(source, index)

        if literal is not None:
            kind, prefix = literal
            start = index
            start_line = line
            start_column = column

            if kind == "raw":
                index, line, column = _consume_raw_string(
                    source, index, prefix, line, column
                )
            else:
                index, line, column = _consume_quoted(
                    source, index, prefix, line, column
                )

            tokens.append(
                Token(
                    "string" if kind != "char" else "char",
                    source[start:index],
                    start_line,
                    start_column,
                )
            )

            code_on_line = True

            continue

        if char.isdigit() or (
            char == "." and index + 1 < length and source[index + 1].isdigit()
        ):
            start = index
            start_line = line
            start_column = column

            while index < length:
                current = source[index]

                if current.isalnum() or current in "_.'":
                    index += 1
                    column += 1

                    continue

                if current in "+-" and index > start and source[index - 1] in "eEpP":
                    index += 1
                    column += 1

                    continue

                break

            tokens.append(
                Token("number", source[start:index], start_line, start_column)
            )

            code_on_line = True

            continue

        if char.isalpha() or char == "_":
            start = index
            start_line = line
            start_column = column

            while index < length and (source[index].isalnum() or source[index] == "_"):
                index += 1
                column += 1

            tokens.append(Token("ident", source[start:index], start_line, start_column))

            code_on_line = True

            continue

        punctuation = char

        for candidate in _PUNCTUATORS:
            if source.startswith(candidate, index):
                punctuation = candidate

                break

        tokens.append(Token("punct", punctuation, line, column))

        index += len(punctuation)
        column += len(punctuation)
        code_on_line = True

    return tokens


def code_tokens(tokens: list[Token]) -> list[Token]:
    """Return tokens that participate in code structure."""
    return [token for token in tokens if token.kind not in {"comment", "preprocessor"}]


def candidate_names(root: Path) -> list[str]:
    """Return C and C++ paths relative to root, preferring git's view."""
    try:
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
    except (OSError, subprocess.CalledProcessError):
        return _walk_names(root)

    names = result.stdout.decode("utf-8").split("\0")

    return sorted(name for name in names if Path(name).suffix.lower() in CPP_SUFFIXES)


def _walk_names(root: Path) -> list[str]:
    """Return C and C++ paths relative to root for a non-git tree."""
    names = []

    for path in root.rglob("*"):
        if not path.is_file() or path.suffix.lower() not in CPP_SUFFIXES:
            continue

        relative = path.relative_to(root)

        if any(part in SKIPPED_DIRECTORIES for part in relative.parts):
            continue

        names.append(relative.as_posix())

    return sorted(names)


def find_failures(
    root: Path, check_source: Callable[[str, str], list[Failure]]
) -> list[Failure]:
    """Check every C or C++ file under a root directory."""
    failures: list[Failure] = []

    for relative in candidate_names(root):
        path = root / relative

        try:
            source = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue

        failures.extend(check_source(relative, source))

    return failures


def run_cli(
    program: str,
    description: str,
    check_source: Callable[[str, str], list[Failure]],
    argv: list[str] | None = None,
) -> int:
    """Run one source checker from the command line."""
    parser = argparse.ArgumentParser(description=description)

    parser.add_argument("paths", nargs="*", help="files or directories to check")
    parser.add_argument("--root", default=".", help="repository root to scan")

    args = parser.parse_args(argv)
    failures: list[Failure] = []

    if args.paths:
        for raw in args.paths:
            target = Path(raw)

            if target.is_dir():
                failures.extend(find_failures(target, check_source))
                continue

            if not target.is_file():
                print(f"{program}: no such path: {raw}", file=sys.stderr)

                return 2

            source = target.read_text(encoding="utf-8")

            failures.extend(check_source(raw, source))
    else:
        failures = find_failures(Path(args.root), check_source)

    for failure in failures:
        print(failure.render(), file=sys.stderr)

    if failures:
        print(f"{program}: {len(failures)} finding(s)", file=sys.stderr)

        return 1

    print(f"{program}: ok")

    return 0


def matching_close(tokens: list[Token], open_index: int) -> int:
    """Return the index of the delimiter closing tokens[open_index]."""
    pairs = {"(": ")", "[": "]", "{": "}"}
    open_text = tokens[open_index].text
    close_text = pairs.get(open_text)

    if close_text is None:
        return open_index

    depth = 0

    for index in range(open_index, len(tokens)):
        text = tokens[index].text

        if text == open_text:
            depth += 1
        elif text == close_text:
            depth -= 1

            if depth == 0:
                return index

    return len(tokens) - 1


PARAM_QUALIFIERS = {
    "auto",
    "bool",
    "char",
    "char8_t",
    "char16_t",
    "char32_t",
    "class",
    "const",
    "constexpr",
    "double",
    "enum",
    "float",
    "int",
    "long",
    "mutable",
    "register",
    "restrict",
    "short",
    "signed",
    "struct",
    "typename",
    "union",
    "unsigned",
    "void",
    "volatile",
    "wchar_t",
}


def parameter_names(tokens: list[Token]) -> list[str]:
    """Extract named parameter identifiers from a function parameter list."""
    if not tokens:
        return []

    names: list[str] = []

    for part in split_top_level(tokens):
        compact = [token for token in part if token.text not in {"const", "volatile"}]

        if not compact:
            continue

        if len(compact) == 1 and compact[0].text == "void":
            continue

        equals_index = None

        for index, token in enumerate(compact):
            if token.text == "=":
                equals_index = index

                break

        if equals_index is not None:
            compact = compact[:equals_index]

        if not compact:
            continue

        function_pointer_name: str | None = None

        for index in range(1, len(compact) - 1):
            if (
                compact[index].text == "*"
                and compact[index + 1].kind == "ident"
                and compact[index - 1].text == "("
            ):
                function_pointer_name = compact[index + 1].text

                break

        if function_pointer_name is not None:
            names.append(function_pointer_name)
            continue

        identifiers = [token.text for token in compact if token.kind == "ident"]
        candidate = ""

        if identifiers:
            last_index = max(
                index for index, token in enumerate(compact) if token.kind == "ident"
            )
            last = compact[last_index]

            if last.text not in PARAM_QUALIFIERS:
                previous_type = [
                    token.text
                    for token in compact[:last_index]
                    if token.kind == "ident" and token.text not in PARAM_QUALIFIERS
                ]

                if previous_type or len(identifiers) >= 2:
                    candidate = last.text

        if candidate:
            names.append(candidate)

    return names


def split_top_level(tokens: list[Token], delimiter: str = ",") -> list[list[Token]]:
    """Split a token sequence on a delimiter outside nested brackets."""
    parts: list[list[Token]] = []
    current: list[Token] = []
    paren = 0
    bracket = 0
    brace = 0
    angle = 0

    for index, token in enumerate(tokens):
        text = token.text

        if text == "(":
            paren += 1
        elif text == ")":
            paren = max(0, paren - 1)
        elif text == "[":
            bracket += 1
        elif text == "]":
            bracket = max(0, bracket - 1)
        elif text == "{":
            brace += 1
        elif text == "}":
            brace = max(0, brace - 1)
        elif text == "<" and index > 0 and tokens[index - 1].kind == "ident":
            angle += 1
        elif text == ">" and angle > 0:
            angle -= 1
        elif text == ">>" and angle > 0:
            angle = max(0, angle - 2)
        elif (
            text == delimiter
            and paren == 0
            and bracket == 0
            and brace == 0
            and angle == 0
        ):
            parts.append(current)

            current = []

            continue

        current.append(token)

    if current or parts:
        parts.append(current)

    return parts


def is_cpp_file(path: str, source: str) -> bool:
    """Return whether a file uses C++ rather than C."""
    suffix = Path(path).suffix.lower()

    if suffix in CXX_SUFFIXES:
        return True

    if suffix != ".h":
        return False

    return bool(
        re.search(
            r"\b(?:namespace|class|template|typename|constexpr|nullptr|static_cast)\b|::",
            source,
        )
    )
