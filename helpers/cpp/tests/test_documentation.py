#!/usr/bin/env python3
"""Tests for the C and C++ Doxygen documentation checker."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from documentation import check_source


def messages(source: str, path: str = "sample.cpp") -> list[str]:
    """Return failure messages for one source snippet."""
    return [failure.message for failure in check_source(path, source)]


class DocumentationTests(unittest.TestCase):
    """Check Doxygen presence, tag structure and quality."""

    def test_valid_function_documentation_passes(self) -> None:
        source = """\
/// @brief Read one chunk header at `offset`.
///
/// Validates that the header fits in the container before writing `out`.
///
/// @param[in] reader Bounds-checked view over the input bytes.
/// @param[in] offset Position from the start of `reader`.
/// @param[out] out Receives the parsed header on success.
/// @return `true` when a header was read; `false` when the input is truncated.
/// @pre `offset` is within `reader`.
/// @post On failure `out` is not modified.
/// @see Container::parse
bool readChunkHeader(const ByteReader &reader, size_t offset, ChunkHeader &out);
"""

        self.assertEqual(messages(source), [])

    def test_header_requires_file_documentation(self) -> None:
        failures = check_source("sample.hpp", "int value;\n")
        rendered = "\n".join(failure.render() for failure in failures)

        self.assertIn("header file needs a Doxygen file comment", rendered)

        documented = """\
/// @brief Shared container helpers.
/// @file sample.hpp
#ifndef SAMPLE_HPP
#define SAMPLE_HPP

int value;
#endif
"""
        failures = check_source("sample.hpp", documented)
        rendered = "\n".join(failure.render() for failure in failures)

        self.assertNotIn("header file needs a Doxygen file comment", rendered)
        self.assertIn("missing Doxygen documentation for declaration 'value'", rendered)

    def test_missing_documentation_is_reported_for_declarations(self) -> None:
        source = """\
int missingFunction(int value);
"""

        self.assertTrue(
            any(
                "missing Doxygen documentation" in message
                for message in messages(source)
            )
        )

    def test_type_field_namespace_and_enumerator_need_docs(self) -> None:
        source = """\
/// @brief Shared example declarations.
namespace example {
/// @brief Holds a sample value.
struct Sample {
    int missingField;
};

/// @brief Available modes for the sample.
enum class Mode {
    /// @brief Selects the default operating mode.
    First,
    MissingValue,
};
}
"""
        found = messages(source, "sample.hpp")

        self.assertTrue(any("missingField" in message for message in found))
        self.assertTrue(any("MissingValue" in message for message in found))

    def test_enum_trailing_doc_is_accepted(self) -> None:
        source = """\
/// @brief Available modes.
enum class Mode {
    /// @brief Selects the default operating mode.
    First,
    Second, ///< @brief Selects the alternate operating mode.
};
"""

        self.assertEqual(messages(source), [])

    def test_block_comments_and_special_members_pass(self) -> None:
        source = """\
/** @brief Shared guard types. */
namespace sample {
/** @brief Owns the validated resource during a scope. */
class Guard {
public:
    /** @brief Construct an empty guard. */
    Guard();

    /** @brief Destroy the guard and release its resource. */
    ~Guard();
};
}
"""

        self.assertEqual(messages(source), [])

    def test_anonymous_namespace_needs_no_namespace_doc(self) -> None:
        source = """\
namespace {
/// @brief Compute the fixed unit value.
/// @return Always returns one.
int one() { return 1; }
}
"""

        self.assertEqual(messages(source), [])

    def test_malformed_tags_and_unknown_commands_fail(self) -> None:
        source = """\
/// @brief Parse input safely.
/// @param[sideways] value Input value.
/// @param[in] other
/// @bogus tag
/// @retval true
/// \\brief Legacy command.
/// @code
/// int value = 1;
bool parse(int value);
"""
        found = messages(source)

        self.assertTrue(any("needs [in|out|in,out]" in message for message in found))
        self.assertTrue(any("unknown Doxygen tag" in message for message in found))
        self.assertTrue(any("@retval needs" in message for message in found))
        self.assertTrue(any("use @ Doxygen commands" in message for message in found))
        self.assertTrue(any("unclosed @code" in message for message in found))

    def test_missing_brief_and_empty_tags_fail(self) -> None:
        source = """\
/// @details Extra context.
/// @param[in] value Input value.
int parse(int value);
"""
        found = messages(source)

        self.assertTrue(any("non-empty @brief" in message for message in found))

    def test_parameter_names_must_match(self) -> None:
        source = """\
/// @brief Parse a chunk with bounds.
/// @param[in] wrong Input bytes.
/// @return true on success.
bool parse(const ByteReader &reader, size_t offset);
"""
        found = messages(source)

        self.assertTrue(any("'wrong' does not match" in message for message in found))
        self.assertTrue(any("'reader' needs a @param" in message for message in found))
        self.assertTrue(any("'offset' needs a @param" in message for message in found))

    def test_duplicate_and_unexpected_param_tags_fail(self) -> None:
        source = """\
/// @brief Parse a chunk with bounds.
/// @param[in] value Input value.
/// @param[in] value Duplicate tag.
/// @return true on success.
bool parse(int value);

/// @brief A documented value.
/// @param[in] value Not a function.
int count;
"""
        found = messages(source)

        self.assertTrue(any("duplicate @param" in message for message in found))
        self.assertTrue(
            any("@param is only valid on functions" in message for message in found)
        )

    def test_return_tags_match_voidness(self) -> None:
        missing = """\
/// @brief Parse a chunk with bounds.
/// @param[in] value Input value.
int parse(int value);
"""

        self.assertTrue(
            any("needs @return or @retval" in message for message in messages(missing))
        )

        on_void = """\
/// @brief Reset the current state.
/// @return nothing useful.
void reset();
"""

        self.assertTrue(
            any(
                "not valid for a void function" in message
                for message in messages(on_void)
            )
        )

        retval = """\
/// @brief Parse a chunk with bounds.
/// @param[in] value Input value.
/// @retval true The chunk is valid.
/// @retval false The chunk is truncated.
bool parse(int value);
"""

        self.assertEqual(messages(retval), [])

    def test_restatement_and_label_only_docs_are_rejected(self) -> None:
        source = """\
/// @brief Retry limit.
int retry_limit;

/// @brief Stored path.
std::string path;

/// @brief Count.
int count;

/// @brief Byte count.
int bytes;
"""
        found = messages(source)

        self.assertEqual(
            found.count("documentation restates the declaration; add context"), 4
        )

    def test_detailed_docs_pass_restatement_check(self) -> None:
        source = """\
/// @brief Maximum retry count for transient failures.
///
/// Zero disables retries.
int retry_limit;
"""

        self.assertEqual(messages(source), [])

    def test_full_documentation_tag_set_passes(self) -> None:
        source = """\
/// @brief Parse a request.
/// @details Validates headers before reading the payload.
/// @tparam T Value type stored in the request.
/// @param[in] input Raw request bytes.
/// @param[out] output Parsed value on success.
/// @throws ParseError When the request is malformed.
/// @pre `input` is not empty.
/// @post `output` is only changed on success.
/// @invariant The parser does not retain references to `input`.
/// @note The caller owns the input buffer.
/// @warning Malformed input is rejected.
/// @see Request::parse
/// @deprecated Use Request::read instead.
/// @since 1.2
/// @code
/// value = parse(input, output);
/// @endcode
/// @return true on success.
template <typename T>
bool parseRequest(const Bytes &input, T &output);
"""

        self.assertEqual(messages(source), [])


if __name__ == "__main__":
    unittest.main()
