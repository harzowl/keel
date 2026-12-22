#!/usr/bin/env python3
"""Report C and C++ statements that lack a required blank line."""

from __future__ import annotations

from dataclasses import dataclass

try:
    from .cpp_common import (
        Failure,
        Token,
        code_tokens,
        run_cli,
        tokenize,
    )
except ImportError:
    from cpp_common import (
        Failure,
        Token,
        code_tokens,
        run_cli,
        tokenize,
    )

_ASSIGNMENT_OPS = {
    "=",
    "+=",
    "-=",
    "*=",
    "/=",
    "%=",
    "<<=",
    ">>=",
    "&=",
    "|=",
    "^=",
    "++",
    "--",
}
_DECL_KEYWORDS = {
    "auto",
    "bool",
    "char",
    "char8_t",
    "char16_t",
    "char32_t",
    "class",
    "const",
    "consteval",
    "constexpr",
    "constinit",
    "double",
    "enum",
    "explicit",
    "extern",
    "float",
    "friend",
    "inline",
    "int",
    "long",
    "mutable",
    "register",
    "short",
    "signed",
    "static",
    "struct",
    "template",
    "thread_local",
    "typedef",
    "typename",
    "union",
    "unsigned",
    "using",
    "virtual",
    "void",
    "volatile",
    "wchar_t",
}
_TYPE_SUFFIXES = ("_t",)
_TYPE_KEYWORDS = {
    "bool",
    "char",
    "char8_t",
    "char16_t",
    "char32_t",
    "double",
    "float",
    "int",
    "long",
    "short",
    "signed",
    "unsigned",
    "void",
    "wchar_t",
}
_DISALLOWED_TOP_LEVEL = {
    "+",
    "-",
    "/",
    "%",
    "==",
    "!=",
    "<=",
    ">=",
    "&&",
    "||",
    "<<",
    "|",
    "^",
    "!",
    "~",
    ".",
    "->",
    "?",
    ":",
}


@dataclass(frozen=True)
class Statement:
    """One statement's category and source line span."""

    kind: str
    start_line: int
    end_line: int


class _Parser:
    def __init__(self, path: str, tokens: list[Token], lines: list[str]):
        self.path = path
        self.tokens = tokens
        self.lines = lines
        self.index = 0
        self.failures: list[Failure] = []

    def peek(self, offset: int = 0) -> Token | None:
        index = self.index + offset

        if index >= len(self.tokens):
            return None

        return self.tokens[index]

    def text(self, offset: int = 0) -> str:
        token = self.peek(offset)

        return "" if token is None else token.text

    def parse(self) -> list[Failure]:
        self.parse_body(stop_at_closing_brace=False)

        return self.failures

    def parse_body(self, stop_at_closing_brace: bool) -> None:
        group: list[Statement] = []

        while self.index < len(self.tokens):
            token = self.peek()

            if token is None:
                break

            if stop_at_closing_brace and token.text == "}":
                break

            if token.text == ";":
                self.index += 1

                continue

            if self._is_label_start():
                self._flush_group(group)

                group = []

                self._consume_label()
                continue

            statement = self.parse_statement()

            if statement is None:
                self.index += 1

                continue

            group.append(statement)

        self._flush_group(group)

    def _flush_group(self, group: list[Statement]) -> None:
        for index in range(len(group) - 1):
            previous = group[index]
            following = group[index + 1]

            if not _needs_blank_line(previous.kind, following.kind):
                continue

            if not _has_blank_line(self.lines, previous.end_line, following.start_line):
                self.failures.append(
                    Failure(
                        self.path,
                        following.start_line,
                        "missing blank line before this statement",
                    )
                )

    def _is_label_start(self) -> bool:
        token = self.peek()

        if token is None:
            return False

        if token.text in {"case", "default"}:
            return True

        if token.kind != "ident":
            return False

        return self.text(1) == ":" and self.text(2) != ":"

    def _consume_label(self) -> None:
        token = self.peek()

        if token is None:
            return

        if token.kind == "ident" and token.text not in {"case", "default"}:
            self.index += 2

            return

        self.index += 1
        paren = 0
        bracket = 0
        ternary = 0

        while self.index < len(self.tokens):
            text = self.text()

            if text == "(":
                paren += 1
            elif text == ")":
                paren = max(0, paren - 1)
            elif text == "[":
                bracket += 1
            elif text == "]":
                bracket = max(0, bracket - 1)
            elif text == "?" and paren == 0 and bracket == 0:
                ternary += 1
            elif text == ":" and paren == 0 and bracket == 0 and self.text(1) != ":":
                if ternary > 0:
                    ternary -= 1
                else:
                    self.index += 1

                    return

            self.index += 1

    def _skip_parens(self) -> None:
        if self.text() != "(":
            return

        depth = 0

        while self.index < len(self.tokens):
            text = self.text()

            if text == "(":
                depth += 1
            elif text == ")":
                depth -= 1

                if depth == 0:
                    self.index += 1

                    return

            self.index += 1

    def _skip_balanced_braces(self) -> None:
        if self.text() != "{":
            return

        depth = 0

        while self.index < len(self.tokens):
            text = self.text()

            if text == "{":
                depth += 1
            elif text == "}":
                depth -= 1

                if depth == 0:
                    self.index += 1

                    return

            self.index += 1

    def parse_statement(self) -> Statement | None:
        token = self.peek()

        if token is None:
            return None

        if token.text == ";":
            self.index += 1

            return Statement("plain", token.line, token.line)

        if token.text == "{":
            return self._parse_braced_block()

        if token.text == "if":
            return self._parse_if()

        if token.text in {"for", "while", "switch"}:
            return self._parse_control()

        if token.text == "do":
            return self._parse_do()

        if token.text == "try":
            return self._parse_try()

        if token.text == "catch":
            return self._parse_control()

        if token.text in {"class", "struct", "union", "namespace", "enum", "extern"}:
            block = self._parse_type_or_namespace()

            if block is not None:
                return block

        return self._parse_general()

    def _parse_braced_block(self) -> Statement:
        start_line = self.peek().line
        self.index += 1

        self.parse_body(stop_at_closing_brace=True)

        end_line = self._finish_closing_brace(start_line)

        return Statement("compound", start_line, end_line)

    def _finish_closing_brace(self, fallback_line: int) -> int:
        token = self.peek()

        if token is not None and token.text == "}":
            self.index += 1

            return token.line

        return fallback_line

    def _parse_if(self) -> Statement:
        start_line = self.peek().line
        self.index += 1

        self._skip_control_clause()

        body = self.parse_statement()
        end_line = start_line if body is None else body.end_line

        if self.text() == "else":
            else_token = self.peek()
            self.index += 1
            else_body = self.parse_statement()

            if else_body is not None:
                end_line = else_body.end_line
            elif else_token is not None:
                end_line = else_token.line

        return Statement("compound", start_line, end_line)

    def _skip_control_clause(self) -> None:
        while self.index < len(self.tokens) and self.text() not in {"(", "{", ";"}:
            self.index += 1

        if self.text() == "(":
            self._skip_parens()

    def _parse_control(self) -> Statement:
        start_line = self.peek().line
        self.index += 1

        if self.text() == "(":
            self._skip_parens()

        body = self.parse_statement()
        end_line = start_line if body is None else body.end_line

        return Statement("compound", start_line, end_line)

    def _parse_do(self) -> Statement:
        start_line = self.peek().line
        self.index += 1
        body = self.parse_statement()
        end_line = start_line if body is None else body.end_line

        if self.text() == "while":
            self.index += 1

            if self.text() == "(":
                self._skip_parens()

            if self.text() == ";":
                end_line = self.peek().line
                self.index += 1

        return Statement("compound", start_line, end_line)

    def _parse_try(self) -> Statement:
        start_line = self.peek().line
        self.index += 1
        body = self.parse_statement()
        end_line = start_line if body is None else body.end_line

        while self.text() == "catch":
            self.index += 1

            if self.text() == "(":
                self._skip_parens()

            catch_body = self.parse_statement()

            if catch_body is not None:
                end_line = catch_body.end_line

        return Statement("compound", start_line, end_line)

    def _parse_type_or_namespace(self) -> Statement | None:
        start_index = self.index
        start_line = self.peek().line
        keyword = self.text()
        brace_index = self._find_block_brace(start_index)

        if brace_index is None:
            return None

        self.index = brace_index

        if keyword == "enum":
            self._skip_balanced_braces()
            self._consume_declaration_tail()

            end_line = self._last_line(start_line)

            return Statement("decl_assignment", start_line, end_line)

        self.index += 1

        self.parse_body(stop_at_closing_brace=True)
        self._finish_closing_brace(start_line)

        if keyword in {"class", "struct", "union", "enum"}:
            self._consume_declaration_tail()

        end_line = self._last_line(start_line)

        return Statement("decl_assignment", start_line, end_line)

    def _consume_declaration_tail(self) -> None:
        paren = 0
        bracket = 0
        brace = 0

        while self.index < len(self.tokens):
            text = self.text()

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
            elif paren == 0 and bracket == 0 and brace == 0 and text == ";":
                self.index += 1

                return

            self.index += 1

    def _consume_optional_semicolon(self) -> None:
        if self.text() == ";":
            self.index += 1

    def _last_line(self, fallback: int) -> int:
        if self.index <= 0 or self.index > len(self.tokens):
            return fallback

        return self.tokens[self.index - 1].line

    def _find_block_brace(self, start_index: int) -> int | None:
        paren = 0
        bracket = 0
        index = start_index

        while index < len(self.tokens):
            text = self.tokens[index].text

            if text == "(":
                paren += 1
            elif text == ")":
                paren = max(0, paren - 1)
            elif text == "[":
                bracket += 1
            elif text == "]":
                bracket = max(0, bracket - 1)
            elif paren == 0 and bracket == 0:
                if text == "{":
                    return index

                if text == ";":
                    return None

            index += 1

        return None

    def _parse_general(self) -> Statement:
        start_token = self.peek()
        start_line = start_token.line
        start_index = self.index
        paren = 0
        bracket = 0
        index = start_index

        while index < len(self.tokens):
            token = self.tokens[index]
            text = token.text

            if text == "(":
                paren += 1
                index += 1

                continue

            if text == ")":
                paren = max(0, paren - 1)
                index += 1

                continue

            if text == "[":
                bracket += 1
                index += 1

                continue

            if text == "]":
                bracket = max(0, bracket - 1)
                index += 1

                continue

            if paren == 0 and bracket == 0 and text == "{":
                close_index = _matching_brace(self.tokens, index)
                before = self.tokens[start_index:index]
                after = (
                    self.tokens[close_index + 1].text
                    if close_index + 1 < len(self.tokens)
                    else ""
                )

                if _is_function_body(before, after):
                    self.index = index + 1

                    self.parse_body(stop_at_closing_brace=True)

                    end_line = self._last_line(start_line)

                    self._finish_closing_brace(end_line)
                    self._consume_optional_semicolon()

                    end_line = self._last_line(start_line)

                    return Statement("decl_assignment", start_line, end_line)

                index = close_index + 1

                continue

            if paren == 0 and bracket == 0 and text == ";":
                statement_tokens = self.tokens[start_index:index]
                self.index = index + 1

                return Statement(_classify(statement_tokens), start_line, token.line)

            index += 1

        statement_tokens = self.tokens[start_index:index]
        self.index = index
        end_line = self.tokens[-1].line if self.tokens else start_line

        return Statement(_classify(statement_tokens), start_line, end_line)


def _matching_brace(tokens: list[Token], open_index: int) -> int:
    depth = 0

    for index in range(open_index, len(tokens)):
        text = tokens[index].text

        if text == "{":
            depth += 1
        elif text == "}":
            depth -= 1

            if depth == 0:
                return index

    return len(tokens) - 1


def _has_top_level(tokens: list[Token], target: str) -> bool:
    paren = 0
    bracket = 0
    brace = 0

    for token in tokens:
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
        elif paren == 0 and bracket == 0 and brace == 0 and text == target:
            return True

    return False


def _top_level_tokens(tokens: list[Token]) -> list[Token]:
    result: list[Token] = []
    paren = 0
    bracket = 0
    brace = 0

    for token in tokens:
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
        elif paren == 0 and bracket == 0 and brace == 0:
            result.append(token)

    return result


def _is_function_body(before: list[Token], after: str) -> bool:
    if not before:
        return False

    if after in {",", ";", ")", "]"}:
        return False

    if _has_top_level(before, "="):
        return False

    return any(token.text == ")" for token in before)


def _looks_like_declaration(tokens: list[Token]) -> bool:
    if not tokens:
        return False

    if any(token.text in {".", "->"} for token in tokens):
        return False

    if any(token.text in _DISALLOWED_TOP_LEVEL for token in tokens):
        return False

    texts = [token.text for token in tokens]

    if texts.count("<") > texts.count(">") + 2 * texts.count(">>"):
        return False

    if "<" in texts and texts[-1] in {">", ">>"}:
        return False

    first_paren = texts.index("(") if "(" in texts else -1
    head = tokens[:first_paren] if first_paren != -1 else tokens
    identifiers = [token for token in head if token.kind == "ident"]

    if first_paren != -1:
        return len(identifiers) >= 2

    if len(identifiers) < 2:
        return False

    if identifiers[0].text in _TYPE_KEYWORDS:
        return True

    return identifiers[-1].text not in _TYPE_KEYWORDS


def _classify(tokens: list[Token]) -> str:
    if not tokens:
        return "plain"

    if tokens[0].text == "return":
        return "return"

    top = _top_level_tokens(tokens)
    texts = [token.text for token in top]

    if any(text in _ASSIGNMENT_OPS for text in texts):
        return "decl_assignment"

    if texts and texts[0] in _DECL_KEYWORDS:
        return "decl_assignment"

    if _looks_like_declaration(top):
        return "decl_assignment"

    return "plain"


def _needs_blank_line(previous: str, following: str) -> bool:
    if previous == "compound" or following == "compound":
        return True

    if (previous == "decl_assignment") != (following == "decl_assignment"):
        return True

    return (previous == "return") != (following == "return")


def _has_blank_line(lines: list[str], previous_end: int, next_start: int) -> bool:
    if next_start <= previous_end + 1:
        return False

    return any(not line.strip() for line in lines[previous_end : next_start - 1])


def check_source(path: str, source: str) -> list[Failure]:
    """Return statement-spacing failures for one C or C++ file."""
    tokens = code_tokens(tokenize(source))

    if not tokens:
        return []

    lines = source.splitlines()
    parser = _Parser(path, tokens, lines)
    failures = parser.parse()

    failures.sort(key=lambda failure: failure.line)

    return failures


def main(argv: list[str] | None = None) -> int:
    """Run the statement-spacing check and return a process exit code."""
    return run_cli(
        "statement_spacing",
        __doc__ or "",
        check_source,
        argv,
    )


if __name__ == "__main__":
    raise SystemExit(main())
