#!/usr/bin/env python3
"""Check C and C++ Doxygen documentation for declarations and fields."""

from __future__ import annotations

import re
from dataclasses import dataclass

try:
    from .cpp_common import (
        Failure,
        Token,
        code_tokens,
        matching_close,
        parameter_names,
        run_cli,
        tokenize,
    )
except ImportError:
    from cpp_common import (
        Failure,
        Token,
        code_tokens,
        matching_close,
        parameter_names,
        run_cli,
        tokenize,
    )

_DOC_TAGS = {
    "brief",
    "details",
    "param",
    "return",
    "retval",
    "throws",
    "pre",
    "post",
    "invariant",
    "note",
    "warning",
    "see",
    "copydoc",
    "tparam",
    "code",
    "endcode",
    "deprecated",
    "since",
    "file",
}
_TEXT_REQUIRED_TAGS = {
    "brief",
    "details",
    "return",
    "throws",
    "pre",
    "post",
    "invariant",
    "note",
    "warning",
    "see",
    "copydoc",
    "deprecated",
    "since",
}
_PARAM_RE = re.compile(
    r"^\[(in|out|in,\s*out)\]\s+([A-Za-z_]\w*)\s+(.+)$", re.IGNORECASE
)
_TAG_RE = re.compile(r"^@([A-Za-z]+)(.*)$")
_BACKSLASH_TAG_RE = re.compile(r"^\\[A-Za-z]+")
_TYPE_KEYWORDS = {
    "class",
    "const",
    "constexpr",
    "consteval",
    "constinit",
    "enum",
    "extern",
    "friend",
    "inline",
    "mutable",
    "register",
    "static",
    "struct",
    "thread_local",
    "typedef",
    "typename",
    "union",
    "virtual",
    "volatile",
}
_HEADER_SUFFIXES = {".h", ".hh", ".hpp", ".hxx"}
_FILLER_WORDS = {
    "a",
    "an",
    "the",
    "of",
    "for",
    "in",
    "on",
    "to",
    "with",
    "from",
    "by",
    "or",
    "and",
    "as",
    "at",
    "is",
    "are",
    "its",
    "this",
    "that",
    "when",
    "which",
    "if",
    "between",
    "into",
    "not",
    "no",
    "be",
    "has",
    "have",
    "after",
    "before",
    "per",
    "within",
    "one",
    "two",
    "three",
    "four",
    "first",
    "second",
    "third",
    "last",
    "all",
    "any",
    "each",
    "every",
    "only",
    "than",
    "then",
    "so",
    "used",
    "use",
    "uses",
    "returns",
    "return",
    "builds",
    "build",
    "reads",
    "read",
    "parses",
    "parse",
    "creates",
    "create",
    "makes",
    "make",
    "gets",
    "get",
    "sets",
    "set",
    "keeps",
    "keep",
    "holds",
    "hold",
    "stores",
    "store",
    "contains",
    "contain",
    "represents",
    "represent",
    "describes",
    "describe",
    "converts",
    "convert",
    "maps",
    "map",
    "checks",
    "check",
    "finds",
    "find",
    "resolves",
    "resolve",
    "loads",
    "load",
    "adds",
    "add",
    "applies",
    "apply",
    "computes",
    "compute",
    "calculates",
    "calculate",
    "yields",
    "yield",
    "takes",
    "take",
    "writes",
    "write",
    "decodes",
    "decode",
    "encodes",
    "encode",
    "lists",
    "list",
    "provides",
    "provide",
    "allows",
    "allow",
    "supports",
    "support",
    "also",
    "more",
    "most",
    "other",
    "such",
    "same",
    "new",
    "old",
}
_GENERIC_WORDS = {
    "static",
    "raw",
    "parsed",
    "stored",
    "current",
    "configured",
    "optional",
    "value",
    "values",
    "weight",
    "weights",
    "count",
    "counts",
    "flag",
    "flags",
    "data",
    "state",
    "mode",
    "type",
    "types",
    "index",
    "amount",
    "level",
    "total",
    "entry",
    "result",
    "record",
    "block",
    "blocks",
    "field",
    "fields",
    "item",
    "items",
    "path",
    "name",
    "names",
    "id",
    "ids",
    "code",
    "codes",
    "string",
    "strings",
    "byte",
    "bytes",
    "length",
    "size",
    "number",
    "numbers",
    "position",
    "positions",
    "offset",
    "offsets",
    "radius",
    "height",
    "width",
    "depth",
    "color",
    "colour",
    "colors",
    "colours",
    "point",
    "points",
    "vector",
    "vectors",
    "matrix",
    "matrices",
    "transform",
    "transforms",
    "rotation",
    "rotations",
    "scale",
    "factor",
    "multiplier",
    "maximum",
    "minimum",
    "default",
    "unit",
    "units",
    "version",
    "kind",
    "form",
    "forms",
    "property",
    "properties",
    "reference",
    "references",
    "bit",
    "bits",
    "mask",
    "masks",
    "shift",
    "shifts",
    "section",
    "sections",
    "table",
    "tables",
    "array",
    "arrays",
    "group",
    "groups",
    "file",
    "files",
    "line",
    "lines",
    "word",
    "words",
    "text",
    "texts",
    "char",
    "chars",
    "function",
    "functions",
    "method",
    "methods",
    "variable",
    "variables",
    "struct",
    "class",
    "object",
    "objects",
    "element",
    "elements",
    "limit",
    "limits",
}


@dataclass(frozen=True)
class _DocLine:
    line: int
    text: str


@dataclass(frozen=True)
class _DocComment:
    start_line: int
    end_line: int
    lines: tuple[_DocLine, ...]


@dataclass(frozen=True)
class _FunctionInfo:
    name: str
    params: tuple[str, ...]
    returns_void: bool


def _token_end_line(token: Token) -> int:
    return token.line + token.text.count("\n")


def _is_doc_comment(text: str) -> bool:
    if text.startswith(("///<", "//!<")):
        return False

    if text.startswith(("/**<", "/*!<")):
        return False

    if text.startswith("///"):
        return not text.startswith("////")

    if text.startswith("//!"):
        return True

    if text.startswith("/**"):
        return not text.startswith("/***")

    return text.startswith("/*!")


def _is_trailing_doc(text: str) -> bool:
    return text.startswith(("///<", "//!<", "/**<", "/*!<"))


def _comment_lines(token: Token) -> list[_DocLine]:
    text = token.text

    if text.startswith(("///", "//!")):
        marker_len = 4 if text.startswith(("///<", "//!<")) else 3
        content = text[marker_len:]

        content = content.removeprefix(" ")

        return [_DocLine(token.line, content)]

    if text.startswith(("/**", "/*!")):
        marker_len = 4 if text.startswith(("/**<", "/*!<")) else 3
        body = text[marker_len:]

        body = body.removesuffix("*/")

        result: list[_DocLine] = []

        for offset, raw in enumerate(body.splitlines()):
            line = raw.strip()

            if line.startswith("*"):
                line = line[1:]

                line = line.removeprefix(" ")

            result.append(_DocLine(token.line + offset, line))

        return result

    return []


def _make_doc(tokens: list[Token]) -> _DocComment:
    lines: list[_DocLine] = []

    for token in tokens:
        lines.extend(_comment_lines(token))

    start_line = tokens[0].line
    end_line = max(_token_end_line(token) for token in tokens)

    return _DocComment(start_line, end_line, tuple(lines))


@dataclass
class _Docs:
    before: dict[int, _DocComment]
    trailing: dict[int, _DocComment]
    comments: list[_DocComment]


def _collect_docs(tokens: list[Token]) -> _Docs:
    before: dict[int, _DocComment] = {}
    trailing: dict[int, _DocComment] = {}
    comments: list[_DocComment] = []
    pending: list[Token] = []
    code_index = -1

    for token in tokens:
        if token.kind == "comment":
            if _is_trailing_doc(token.text):
                doc = _make_doc([token])
                trailing[token.line] = doc

                comments.append(doc)
                continue

            if _is_doc_comment(token.text):
                if pending and token.line > _token_end_line(pending[-1]) + 1:
                    comments.append(_make_doc(pending))

                    pending = []

                pending.append(token)
                continue

            if pending:
                comments.append(_make_doc(pending))

                pending = []

            continue

        if token.kind == "preprocessor":
            if pending:
                comments.append(_make_doc(pending))

                pending = []

            continue

        code_index += 1

        if pending and token.line <= _token_end_line(pending[-1]) + 1:
            doc = _make_doc(pending)
            before[code_index] = doc

            comments.append(doc)
        elif pending:
            comments.append(_make_doc(pending))

        pending = []

    if pending:
        comments.append(_make_doc(pending))

    return _Docs(before, trailing, comments)


def _identifier_words(name: str) -> set[str]:
    words: set[str] = set()

    for part in name.split("_"):
        current = ""

        for char in part:
            if char.isupper() and current:
                words.add(current.lower())

                current = ""

            current += char

        if current:
            words.add(current.lower())

    return words


def _text_words(text: str) -> list[str]:
    return re.findall(r"[A-Za-z0-9]+", text.lower())


def _restates_name(name: str | None, text: str) -> bool:
    if not name:
        return False

    name_words = _identifier_words(name)
    doc_words = _text_words(text)
    content = [
        word
        for word in doc_words
        if word not in _FILLER_WORDS
        and word not in _GENERIC_WORDS
        and word not in name_words
        and not word.isdigit()
    ]

    return not content and len(doc_words) <= 8


def _parse_tags(
    doc: _DocComment,
) -> tuple[list[tuple[str, str, int]], list[str], list[tuple[int, str]]]:
    tags: list[tuple[str, str, int]] = []
    preamble: list[str] = []
    errors: list[tuple[int, str]] = []
    current_tag: str | None = None
    current_text: list[str] = []
    current_line = doc.start_line
    in_code = False
    code_line = doc.start_line

    for entry in doc.lines:
        text = entry.text.strip()

        if in_code:
            if text.startswith("@endcode"):
                in_code = False

            continue

        if _BACKSLASH_TAG_RE.match(text):
            errors.append((entry.line, "use @ Doxygen commands"))
            continue

        match = _TAG_RE.match(text)

        if match:
            tag = match.group(1)
            rest = (match.group(2) or "").strip()

            if rest and match.group(2).startswith("["):
                rest = match.group(2).strip()

            if current_tag is not None:
                tags.append((current_tag, " ".join(current_text).strip(), current_line))

                current_tag = None
                current_text = []

            if tag == "code":
                in_code = True
                code_line = entry.line

                continue

            if tag == "endcode":
                errors.append((entry.line, "@endcode without a matching @code"))
                continue

            if tag not in _DOC_TAGS:
                errors.append((entry.line, f"unknown Doxygen tag @{tag}"))

                current_tag = None
                current_text = []

                continue

            current_tag = tag
            current_line = entry.line

            if rest:
                current_text = [rest]

            continue

        if current_tag is not None:
            if text:
                current_text.append(text)

            continue

        if text:
            preamble.append(text)

    if in_code:
        errors.append((code_line, "unclosed @code block"))

    if current_tag is not None:
        tags.append((current_tag, " ".join(current_text).strip(), current_line))

    return tags, preamble, errors


def _validate_doc(
    doc: _DocComment,
    kind: str,
    name: str | None,
    function: _FunctionInfo | None,
) -> list[tuple[int, str]]:
    tags, preamble, errors = _parse_tags(doc)
    by_name: dict[str, list[tuple[str, int]]] = {}

    for tag, text, line in tags:
        by_name.setdefault(tag, []).append((text, line))

    if "copydoc" not in by_name:
        briefs = by_name.get("brief", [])

        if not briefs or not briefs[0][0].strip():
            errors.append((doc.start_line, "documentation needs a non-empty @brief"))

            brief_line = doc.start_line
        else:
            brief_line = briefs[0][1]
    else:
        brief_line = doc.start_line

    for tag, text, line in tags:
        if tag in _TEXT_REQUIRED_TAGS and not text.strip():
            errors.append((line, f"@{tag} needs text"))

        if tag == "param":
            match = _PARAM_RE.match(text)

            if match is None:
                errors.append(
                    (
                        line,
                        "@param needs [in|out|in,out], a name and a description",
                    )
                )

        if tag == "retval":
            parts = text.split(None, 1)

            if len(parts) < 2 or not parts[1].strip():
                errors.append((line, "@retval needs a value and a description"))

        if tag == "tparam":
            parts = text.split(None, 1)

            if len(parts) < 2 or not parts[1].strip():
                errors.append((line, "@tparam needs a name and a description"))

    doc_params: list[tuple[str, int]] = []

    for text, line in by_name.get("param", []):
        match = _PARAM_RE.match(text)

        if match is not None:
            doc_params.append((match.group(2), line))

    seen_params: set[str] = set()

    for param_name, line in doc_params:
        if param_name in seen_params:
            errors.append((line, f"duplicate @param for '{param_name}'"))

        seen_params.add(param_name)

    return_tags = by_name.get("return", []) + by_name.get("retval", [])

    if function is None:
        if doc_params:
            errors.append((doc.start_line, "@param is only valid on functions"))

        if return_tags:
            errors.append((doc.start_line, "@return is only valid on functions"))
    else:
        actual_params = set(function.params)
        doc_param_names = {name for name, _ in doc_params}

        for param_name, line in doc_params:
            if param_name not in actual_params:
                errors.append(
                    (
                        line,
                        f"@param '{param_name}' does not match a function parameter",
                    )
                )

        for param_name in function.params:
            if param_name not in doc_param_names:
                errors.append(
                    (
                        doc.start_line,
                        f"function parameter '{param_name}' needs a @param tag",
                    )
                )

        if function.returns_void:
            if return_tags:
                line = return_tags[0][1]

                errors.append((line, "@return is not valid for a void function"))
        elif not return_tags:
            errors.append(
                (
                    doc.start_line,
                    "non-void function needs @return or @retval",
                )
            )

    summary_text = " ".join(
        text for tag in ("brief", "details") for text, _ in by_name.get(tag, [])
    )

    if not summary_text.strip():
        summary_text = " ".join(preamble)

    if _restates_name(name, summary_text):
        errors.append(
            (
                brief_line,
                "documentation restates the declaration; add context",
            )
        )

    return errors


def _split_template_head(tokens: list[Token], index: int) -> int:
    if tokens[index].text != "template":
        return index

    index += 1

    if index >= len(tokens) or tokens[index].text != "<":
        return index

    depth = 0

    while index < len(tokens):
        text = tokens[index].text

        if text == "<":
            depth += 1
        elif text == ">":
            depth -= 1
        elif text == ">>":
            depth -= 2

        index += 1

        if depth <= 0:
            break

    return index


def _skip_attributes(tokens: list[Token], index: int, end: int) -> int:
    while index < end and tokens[index].text == "[":
        close = matching_close(tokens, index)
        index = close + 1

    return index


def _find_top_level(
    tokens: list[Token], start: int, end: int, targets: set[str]
) -> tuple[int | None, str | None]:
    paren = 0
    bracket = 0
    brace = 0

    for index in range(start, end):
        text = tokens[index].text

        if paren == 0 and bracket == 0 and brace == 0 and text in targets:
            return index, text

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

    return None, None


def _function_name_index(header: list[Token]) -> int | None:
    paren_index: int | None = None

    for index, token in enumerate(header):
        if token.text == "(":
            before = header[index - 1] if index > 0 else None

            if (
                before is not None
                and (
                    before.kind == "ident"
                    or before.text in {"~"}
                    or header[max(0, index - 2)].text == "operator"
                )
                and before.text not in _TYPE_KEYWORDS
                and before.text
                not in {
                    "alignas",
                    "decltype",
                    "noexcept",
                    "sizeof",
                    "static_assert",
                    "typeof",
                }
            ):
                paren_index = index

                break

    if paren_index is None:
        return None

    return paren_index - 1


def _returns_void(header: list[Token], name_index: int, class_name: str | None) -> bool:
    name = header[name_index].text

    if name_index > 0 and header[name_index - 1].text == "~":
        return True

    if class_name is not None and name == class_name:
        return True

    if (
        name_index >= 2
        and header[name_index - 1].text == "::"
        and header[name_index - 2].text == name
    ):
        return True

    before = header[:name_index]
    type_tokens = [
        token
        for token in before
        if token.text not in _TYPE_KEYWORDS
        and token.text not in {"*", "&", "&&", "::"}
        and token.kind == "ident"
    ]

    if not type_tokens:
        return True

    if name_index > 0 and header[name_index - 1].text == ":":
        return False

    return (
        len(type_tokens) == 1
        and type_tokens[0].text == "void"
        and not any(token.text in {"*", "&"} for token in before)
    )


def _function_info(header: list[Token], class_name: str | None) -> _FunctionInfo | None:
    name_index = _function_name_index(header)

    if name_index is None:
        return None

    paren_index = name_index + 1

    while paren_index < len(header) and header[paren_index].text != "(":
        paren_index += 1

    if paren_index >= len(header):
        return None

    close_index = matching_close(header, paren_index)
    param_tokens = header[paren_index + 1 : close_index]
    name = header[name_index].text

    return _FunctionInfo(
        name=name,
        params=tuple(parameter_names(param_tokens)),
        returns_void=_returns_void(header, name_index, class_name),
    )


class _Checker:
    def __init__(
        self,
        path: str,
        tokens: list[Token],
        docs: _Docs,
        all_tokens: list[Token],
    ):
        self.path = path
        self.tokens = tokens
        self.docs = docs
        self.all_tokens = all_tokens
        self.failures: list[Failure] = []

    def run(self) -> list[Failure]:
        if self.path.lower().endswith(tuple(_HEADER_SUFFIXES)):
            self._check_header_file_doc()

        if not self.tokens:
            return self.failures

        self._scan_scope(0, len(self.tokens), None, None)

        return self.failures

    def _check_header_file_doc(self) -> None:
        if self.tokens:
            first_line = self.tokens[0].line
            has_doc = any(doc.start_line < first_line for doc in self.docs.comments)
        else:
            has_doc = bool(self.docs.comments)

        if not has_doc:
            self.failures.append(
                Failure(self.path, 1, "header file needs a Doxygen file comment")
            )

    def _doc_for(self, index: int) -> _DocComment | None:
        doc = self.docs.before.get(index)

        if doc is not None:
            return doc

        return None

    def _validate_item(
        self,
        doc: _DocComment | None,
        line: int,
        kind: str,
        name: str | None,
        function: _FunctionInfo | None = None,
    ) -> None:
        if doc is None:
            label = name or kind

            self.failures.append(
                Failure(
                    self.path,
                    line,
                    f"missing Doxygen documentation for {kind} '{label}'",
                )
            )

            return

        for error_line, message in _validate_doc(doc, kind, name, function):
            self.failures.append(Failure(self.path, error_line, message))

    def _scan_scope(
        self,
        start: int,
        end: int,
        class_name: str | None,
        scope_name: str | None,
    ) -> None:
        index = start

        if scope_name == "enum":
            self._scan_enum_body(index, end)

            return

        while index < end:
            token = self.tokens[index]

            if token.text in {";", "}"}:
                index += 1

                continue

            if (
                token.kind == "ident"
                and index + 1 < end
                and self.tokens[index + 1].text == ":"
                and self.tokens[index + 1].text != "::"
            ):
                index += 2

                continue

            decl_start = index
            index = _skip_attributes(self.tokens, index, end)

            if index >= end:
                break

            index = _split_template_head(self.tokens, index)

            if index >= end:
                break

            token = self.tokens[index]

            if (
                token.text in {"inline", "constexpr", "consteval"}
                and index + 1 < end
                and self.tokens[index + 1].text == "namespace"
            ):
                index += 1
                token = self.tokens[index]

            if token.text == "namespace":
                index = self._scan_namespace(decl_start, index, end)

                continue

            if (
                token.text == "extern"
                and index + 1 < end
                and self.tokens[index + 1].kind == "string"
            ):
                brace, _ = _find_top_level(self.tokens, index, end, {"{"})

                if brace is not None:
                    close = matching_close(self.tokens, brace)

                    self._scan_scope(brace + 1, close, class_name, None)

                    index = close + 1

                    if index < end and self.tokens[index].text == ";":
                        index += 1

                    continue

            if token.text == "static_assert":
                semicolon, _ = _find_top_level(self.tokens, index, end, {";"})
                index = end if semicolon is None else semicolon + 1

                continue

            if (
                token.text == "using"
                and index + 1 < end
                and self.tokens[index + 1].text == "namespace"
            ):
                semicolon, _ = _find_top_level(self.tokens, index, end, {";"})
                index = end if semicolon is None else semicolon + 1

                continue

            if token.text in {"class", "struct", "union", "enum"}:
                next_index = self._scan_type(decl_start, index, end, class_name)

                if next_index is not None:
                    index = next_index

                    continue

            next_index = self._scan_general_declaration(
                decl_start, index, end, class_name
            )
            index = next_index if next_index > index else index + 1

    def _scan_namespace(self, decl_start: int, index: int, end: int) -> int:
        brace, _ = _find_top_level(self.tokens, index, end, {"{", ";"})

        if brace is None or self.tokens[brace].text == ";":
            semicolon, _ = _find_top_level(self.tokens, index, end, {";"})
            stop = end if semicolon is None else semicolon
            doc = self._doc_for(decl_start)
            name = self._first_identifier(index + 1, stop)

            self._validate_item(doc, self.tokens[decl_start].line, "namespace", name)

            return stop + 1 if semicolon is not None else end

        name = self._first_identifier(index + 1, brace)
        doc = self._doc_for(decl_start)

        if name is not None:
            self._validate_item(doc, self.tokens[decl_start].line, "namespace", name)

        close = matching_close(self.tokens, brace)

        self._scan_scope(brace + 1, close, None, None)

        next_index = close + 1

        if next_index < end and self.tokens[next_index].text == ";":
            next_index += 1

        return next_index

    def _first_identifier(self, start: int, end: int) -> str | None:
        for index in range(start, min(end, len(self.tokens))):
            token = self.tokens[index]

            if token.kind == "ident" and token.text not in _TYPE_KEYWORDS:
                return token.text

        return None

    def _scan_type(
        self, decl_start: int, keyword_index: int, end: int, class_name: str | None
    ) -> int | None:
        keyword = self.tokens[keyword_index].text
        brace, _ = _find_top_level(self.tokens, keyword_index, end, {"{", ";"})

        if brace is None:
            return None

        if self.tokens[brace].text == ";":
            doc = self._doc_for(decl_start)
            name = self._first_identifier(keyword_index + 1, brace)

            self._validate_item(doc, self.tokens[decl_start].line, "type", name)

            return brace + 1

        name = self._first_identifier(keyword_index + 1, brace)
        doc = self._doc_for(decl_start)

        self._validate_item(
            doc,
            self.tokens[decl_start].line,
            "enum" if keyword == "enum" else "type",
            name,
        )

        close = matching_close(self.tokens, brace)

        if keyword == "enum":
            self._scan_enum_body(brace + 1, close)
        else:
            self._scan_scope(brace + 1, close, name, None)

        next_index = close + 1
        semicolon, _ = _find_top_level(self.tokens, next_index, end, {";"})

        if semicolon is not None and not any(
            token.text in {"(", "{"} for token in self.tokens[next_index:semicolon]
        ):
            next_index = semicolon + 1

        return next_index

    def _scan_enum_body(self, start: int, end: int) -> None:
        index = start

        while index < end:
            if self.tokens[index].text == ",":
                index += 1

                continue

            item_start = index
            depth = 0

            while index < end:
                text = self.tokens[index].text

                if text in {"(", "[", "{"}:
                    depth += 1
                elif text in {")", "]", "}"}:
                    depth = max(0, depth - 1)
                elif text == "," and depth == 0:
                    break

                index += 1

            item_tokens = self.tokens[item_start:index]

            if item_tokens:
                name = self._first_identifier(item_start, index)
                doc = self._doc_for(item_start)

                if doc is None:
                    trailing = self.docs.trailing.get(item_tokens[-1].line)

                    if trailing is not None:
                        doc = trailing

                self._validate_item(
                    doc,
                    self.tokens[item_start].line,
                    "enumerator",
                    name,
                )

            if index < end and self.tokens[index].text == ",":
                index += 1

    def _scan_general_declaration(
        self, decl_start: int, index: int, end: int, class_name: str | None
    ) -> int:
        paren = 0
        bracket = 0
        cursor = index

        while cursor < end:
            token = self.tokens[cursor]
            text = token.text

            if text == "(":
                paren += 1
                cursor += 1

                continue

            if text == ")":
                paren = max(0, paren - 1)
                cursor += 1

                continue

            if text == "[":
                bracket += 1
                cursor += 1

                continue

            if text == "]":
                bracket = max(0, bracket - 1)
                cursor += 1

                continue

            if paren == 0 and bracket == 0 and text == "{":
                close = matching_close(self.tokens, cursor)
                header = self.tokens[index:cursor]
                after = self.tokens[close + 1].text if close + 1 < end else ""
                function = _function_info(header, class_name)
                before_brace = header
                is_function_body = (
                    function is not None
                    and after not in {",", ";"}
                    and not _header_has_assignment(before_brace)
                    and any(t.text == ")" for t in header)
                )

                if is_function_body:
                    doc = self._doc_for(decl_start)

                    if doc is None:
                        doc = self.docs.trailing.get(self.tokens[close].line)

                    self._validate_item(
                        doc,
                        self.tokens[decl_start].line,
                        "function",
                        function.name,
                        function,
                    )

                    next_index = close + 1

                    if next_index < end and self.tokens[next_index].text == ";":
                        next_index += 1

                    return next_index

                cursor = close + 1

                continue

            if paren == 0 and bracket == 0 and text == ";":
                header = self.tokens[index:cursor]
                function = _function_info(header, class_name)
                doc = self._doc_for(decl_start)

                if doc is None:
                    doc = self.docs.trailing.get(token.line)

                if function is not None:
                    self._validate_item(
                        doc,
                        self.tokens[decl_start].line,
                        "function",
                        function.name,
                        function,
                    )
                else:
                    name = self._declaration_name(header)

                    self._validate_item(
                        doc,
                        self.tokens[decl_start].line,
                        "declaration",
                        name,
                    )

                return cursor + 1

            cursor += 1

        return end

    def _declaration_name(self, header: list[Token]) -> str | None:
        for token in reversed(header):
            if token.kind == "ident" and token.text not in _TYPE_KEYWORDS:
                return token.text

        return None


def _header_has_assignment(header: list[Token]) -> bool:
    paren = 0
    bracket = 0

    for token in header:
        text = token.text

        if text == "(":
            paren += 1
        elif text == ")":
            paren = max(0, paren - 1)
        elif text == "[":
            bracket += 1
        elif text == "]":
            bracket = max(0, bracket - 1)
        elif paren == 0 and bracket == 0 and text == "=":
            return True

    return False


def check_source(path: str, source: str) -> list[Failure]:
    """Return Doxygen documentation failures for one C or C++ file."""
    all_tokens = tokenize(source)
    tokens = code_tokens(all_tokens)
    docs = _collect_docs(all_tokens)
    checker = _Checker(path, tokens, docs, all_tokens)

    return checker.run()


def main(argv: list[str] | None = None) -> int:
    """Run the Doxygen documentation check and return a process exit code."""
    return run_cli(
        "documentation",
        __doc__ or "",
        check_source,
        argv,
    )


if __name__ == "__main__":
    raise SystemExit(main())
