#!/usr/bin/env python3
"""Check C and C++ source for warning suppressions, casts and banned names."""

from __future__ import annotations

import re

try:
    from .cpp_common import (
        Failure,
        Token,
        code_tokens,
        is_cpp_file,
        matching_close,
        parameter_names,
        run_cli,
        split_top_level,
        tokenize,
    )
except ImportError:
    from cpp_common import (
        Failure,
        Token,
        code_tokens,
        is_cpp_file,
        matching_close,
        parameter_names,
        run_cli,
        split_top_level,
        tokenize,
    )

_BANNED_GENERIC_TYPES = {
    "Vector2",
    "Vector3",
    "Vector4",
    "Matrix3",
    "Matrix4",
}
_NUMBERED_NAME_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*[0-9]+$")
_WNO_RE = re.compile(r"(?<![\w-])-Wno-[A-Za-z0-9_-]+")
_PRAGMA_SUPPRESSION_RE = re.compile(
    r"^\s*#\s*pragma\s+(?:warning\s*\([^)]*disable|"
    r"(?:GCC|clang)\s+diagnostic\s+ignored)\b",
    re.IGNORECASE,
)
_CONTROL_CALL_NAMES = {
    "alignas",
    "alignof",
    "catch",
    "decltype",
    "for",
    "if",
    "noexcept",
    "sizeof",
    "static_assert",
    "switch",
    "typeid",
    "while",
}
_CAST_TYPE_KEYWORDS = {
    "auto",
    "bool",
    "char",
    "char8_t",
    "char16_t",
    "char32_t",
    "class",
    "const",
    "double",
    "enum",
    "float",
    "int",
    "long",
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
_CAST_ALLOWED_PUNCT = {
    "::",
    "*",
    "&",
    "&&",
    "<",
    ">",
    ">>",
}
_CAST_DISALLOWED_PREV = _CONTROL_CALL_NAMES | {"return", "throw", "co_return"}
_CAST_ALLOWED_PREV_KEYWORDS = {"return", "throw", "co_return", "case", "else", "do"}
_CAST_EXPRESSION_START_PUNCT = {
    "(",
    "!",
    "~",
    "*",
    "&",
    "+",
    "-",
    "++",
    "--",
}
_FIELD_QUALIFIERS = {
    "class",
    "const",
    "constexpr",
    "enum",
    "extern",
    "friend",
    "inline",
    "mutable",
    "register",
    "static",
    "struct",
    "thread_local",
    "typename",
    "typedef",
    "union",
    "using",
    "virtual",
    "volatile",
}
_FIELD_TYPE_WORDS = {
    "auto",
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


def _line_of_name(tokens: list[Token], name: str) -> int:
    for token in tokens:
        if token.kind == "ident" and token.text == name:
            return token.line

    return tokens[0].line if tokens else 1


def _looks_like_type(tokens: list[Token]) -> bool:
    if not tokens:
        return False

    for token in tokens:
        if token.kind == "ident":
            continue

        if token.kind == "punct" and token.text in _CAST_ALLOWED_PUNCT:
            continue

        return False

    identifiers = [token.text for token in tokens if token.kind == "ident"]

    if not identifiers:
        return False

    texts = [token.text for token in tokens]

    for index, token in enumerate(tokens):
        if token.text not in {"*", "&", "&&"}:
            continue

        if (
            index + 1 < len(tokens)
            and tokens[index + 1].kind == "ident"
            and tokens[index + 1].text not in _CAST_TYPE_KEYWORDS
        ):
            return False

    if any(text in _CAST_TYPE_KEYWORDS for text in identifiers):
        return True

    first = identifiers[0]

    if first[0].isupper() or first.endswith("_t") or "::" in texts:
        return True

    return len(texts) > 1 and any(
        text in {"*", "&", "&&", "::", "<", ">", ">>"} for text in texts
    )


def _is_c_style_cast(tokens: list[Token], open_index: int) -> bool:
    close = matching_close(tokens, open_index)

    if close <= open_index + 1:
        return False

    inside = tokens[open_index + 1 : close]

    if not _looks_like_type(inside):
        return False

    if open_index > 0:
        previous = tokens[open_index - 1]

        if (
            previous.kind == "ident"
            and previous.text not in _CAST_ALLOWED_PREV_KEYWORDS
        ):
            return False

        if previous.kind in {"number", "string", "char"}:
            return False

        if previous.text in {")", "]", "}"}:
            return False

        if (
            previous.text in _CAST_DISALLOWED_PREV
            and previous.text not in _CAST_ALLOWED_PREV_KEYWORDS
        ):
            return False

        if previous.text in {".", "->"}:
            return False

    if close + 1 >= len(tokens):
        return False

    following = tokens[close + 1]

    if following.kind in {"ident", "number", "string", "char"}:
        return True

    return following.text in _CAST_EXPRESSION_START_PUNCT


def _warning_suppressions(
    path: str, all_tokens: list[Token], source: str
) -> list[Failure]:
    failures: list[Failure] = []

    for token in all_tokens:
        if token.kind == "comment" and "NOLINT" in token.text:
            failures.append(Failure(path, token.line, "remove the NOLINT suppression"))

        if token.kind == "preprocessor" and _PRAGMA_SUPPRESSION_RE.search(token.text):
            failures.append(
                Failure(
                    path,
                    token.line,
                    "remove the warning suppression pragma",
                )
            )

    for number, line in enumerate(source.splitlines(), start=1):
        if _WNO_RE.search(line):
            failures.append(
                Failure(
                    path,
                    number,
                    "remove the source-level -Wno-* suppression",
                )
            )

    return failures


def _banned_names(path: str, tokens: list[Token]) -> list[Failure]:
    failures: list[Failure] = []

    for token in tokens:
        if token.kind != "ident":
            continue

        if token.text in _BANNED_GENERIC_TYPES:
            failures.append(
                Failure(
                    path,
                    token.line,
                    f"'{token.text}' is a generic component type; use a role name",
                )
            )

    return failures


def _previous_allows_function_name(previous: Token | None) -> bool:
    if previous is None:
        return False

    if previous.kind == "ident":
        return previous.text not in {
            "return",
            "throw",
            "delete",
            "new",
            "case",
            "else",
            "do",
            "goto",
            "sizeof",
            "alignof",
            "decltype",
            "typeid",
            "static_assert",
            "if",
            "for",
            "while",
            "switch",
            "catch",
        }

    return previous.text in {"*", "&", "&&", ">", ">>", "~"}


def _function_declaration_context(tokens: list[Token], name_index: int) -> bool:
    chain_start = name_index
    qualified = False

    while (
        chain_start >= 2
        and tokens[chain_start - 1].text == "::"
        and tokens[chain_start - 2].kind == "ident"
    ):
        chain_start -= 2
        qualified = True

    previous = tokens[chain_start - 1] if chain_start > 0 else None

    if not _previous_allows_function_name(previous):
        return False

    return not (qualified and previous is not None and previous.kind == "punct")


def _numbered_parameter_names(path: str, tokens: list[Token]) -> list[Failure]:
    failures: list[Failure] = []

    for index, token in enumerate(tokens):
        if token.text != "(" or index == 0:
            continue

        name_token = tokens[index - 1]

        if name_token.kind != "ident":
            continue

        if name_token.text in _CONTROL_CALL_NAMES:
            continue

        if not _function_declaration_context(tokens, index - 1):
            continue

        close = matching_close(tokens, index)
        params = tokens[index + 1 : close]

        for param_name in parameter_names(params):
            if not _NUMBERED_NAME_RE.match(param_name):
                continue

            failures.append(
                Failure(
                    path,
                    _line_of_name(params, param_name),
                    f"numbered parameter name '{param_name}'; use a role name",
                )
            )

    return failures


def _field_statement_names(tokens: list[Token]) -> list[tuple[str, Token]]:
    if any(token.text == "(" for token in tokens):
        return []

    segments = split_top_level(tokens)
    fields: list[tuple[str, Token]] = []
    current_type = ""

    for segment in segments:
        compact = [token for token in segment if token.text != "="]
        equals_index = None

        for index, token in enumerate(segment):
            if token.text == "=":
                equals_index = index

                break

        if equals_index is not None:
            compact = segment[:equals_index]

        if not compact:
            continue

        name_index = len(compact) - 1

        while name_index >= 0 and compact[name_index].text in {"]", "["}:
            name_index -= 1

        if name_index < 0 or compact[name_index].kind != "ident":
            continue

        name_token = compact[name_index]
        before = compact[:name_index]
        type_tokens = [
            token.text
            for token in before
            if token.kind == "ident"
            and token.text not in _FIELD_TYPE_WORDS
            and token.text not in _FIELD_QUALIFIERS
            and token.text not in {"struct", "class", "enum", "union"}
        ]
        type_keywords = [
            token.text
            for token in before
            if token.kind == "ident"
            and (token.text in _FIELD_TYPE_WORDS or token.text in _FIELD_QUALIFIERS)
        ]

        if before:
            current_type = " ".join(
                type_keywords
                + type_tokens
                + [
                    token.text
                    for token in before
                    if token.kind == "punct" and token.text in {"*", "&", "&&"}
                ]
            ).strip()

        if not current_type:
            continue

        fields.append((current_type, name_token))

    return fields


def _struct_layouts(
    path: str, tokens: list[Token]
) -> tuple[list[Failure], list[tuple[str, Token]]]:
    failures: list[Failure] = []
    numbered_fields: list[tuple[str, Token]] = []
    seen_layouts: dict[tuple[tuple[str, str], ...], tuple[str, int]] = {}
    index = 0

    while index < len(tokens):
        token = tokens[index]

        if token.text not in {"struct", "class"}:
            index += 1

            continue

        if index > 0 and tokens[index - 1].text == "enum":
            index += 1

            continue

        name_index = index + 1

        while name_index < len(tokens) and tokens[name_index].kind != "ident":
            if tokens[name_index].text == "{":
                break

            name_index += 1

        struct_name = (
            tokens[name_index].text
            if name_index < len(tokens) and tokens[name_index].kind == "ident"
            else "<anonymous>"
        )
        brace = name_index

        while brace < len(tokens) and tokens[brace].text not in {"{", ";"}:
            brace += 1

        if brace >= len(tokens) or tokens[brace].text != "{":
            index = max(index + 1, name_index)

            continue

        close = matching_close(tokens, brace)
        cursor = brace + 1
        fields: list[tuple[str, Token]] = []

        while cursor < close:
            if tokens[cursor].text in {"(", "{"}:
                end = matching_close(tokens, cursor)
                cursor = end + 1

                continue

            if tokens[cursor].text == ";":
                cursor += 1

                continue

            statement_start = cursor
            bare = 0
            bracket = 0

            while cursor < close:
                text = tokens[cursor].text

                if text == "[":
                    bracket += 1
                elif text == "]":
                    bracket = max(0, bracket - 1)
                elif (
                    text in {"(", "{"}
                    and bare == 0
                    and bracket == 0
                    or text == ";"
                    and bare == 0
                    and bracket == 0
                ):
                    break

                cursor += 1

            if cursor < close and tokens[cursor].text == ";":
                statement = tokens[statement_start:cursor]

                fields.extend(_field_statement_names(statement))

                cursor += 1

                continue

            if cursor < close and tokens[cursor].text in {"(", "{"}:
                cursor = matching_close(tokens, cursor) + 1

                while cursor < close and tokens[cursor].text != ";":
                    cursor += 1

                if cursor < close:
                    cursor += 1

                continue

            break

        for _, field_token in fields:
            if _NUMBERED_NAME_RE.match(field_token.text):
                numbered_fields.append((struct_name, field_token))

        if len(fields) >= 2:
            layout = tuple((field_type, field.text) for field_type, field in fields)

            if layout in seen_layouts:
                first_name, first_line = seen_layouts[layout]

                if first_name != struct_name:
                    failures.append(
                        Failure(
                            path,
                            token.line,
                            f"duplicate layout of '{first_name}' declared at line {first_line}",
                        )
                    )
            else:
                seen_layouts[layout] = (struct_name, token.line)

        index = close + 1

    return failures, numbered_fields


def _numbered_field_names(path: str, tokens: list[Token]) -> list[Failure]:
    failures: list[Failure] = []
    _, numbered_fields = _struct_layouts(path, tokens)

    for struct_name, token in numbered_fields:
        failures.append(
            Failure(
                path,
                token.line,
                f"numbered field name '{token.text}' in '{struct_name}'; use a role name",
            )
        )

    return failures


def _duplicate_layout_failures(path: str, tokens: list[Token]) -> list[Failure]:
    failures, _ = _struct_layouts(path, tokens)

    return failures


def check_source(path: str, source: str) -> list[Failure]:
    """Return token-level style failures for one C or C++ file."""
    all_tokens = tokenize(source)
    tokens = code_tokens(all_tokens)
    failures: list[Failure] = []

    failures.extend(_warning_suppressions(path, all_tokens, source))

    if is_cpp_file(path, source):
        for index, token in enumerate(tokens):
            if token.text != "(":
                continue

            if _is_c_style_cast(tokens, index):
                failures.append(
                    Failure(
                        path,
                        token.line,
                        "use a named cast instead of a C-style cast",
                    )
                )

    failures.extend(_banned_names(path, tokens))
    failures.extend(_numbered_parameter_names(path, tokens))
    failures.extend(_numbered_field_names(path, tokens))
    failures.extend(_duplicate_layout_failures(path, tokens))

    failures.sort(key=lambda failure: (failure.line, failure.message))

    return failures


def main(argv: list[str] | None = None) -> int:
    """Run the token-level style check and return a process exit code."""
    return run_cli(
        "style_check",
        __doc__ or "",
        check_source,
        argv,
    )


if __name__ == "__main__":
    raise SystemExit(main())
