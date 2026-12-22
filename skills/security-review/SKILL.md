---
name: Security Review
description: Review input handling, file access, parsing, boundaries and secrets for realistic security failures.
---

# Security Review

Use this skill when code parses external data, opens files, runs processes, handles configuration or crosses trust boundaries.

## Checklist

1. **Input bounds**: reject oversized, truncated, negative and mismatched lengths before allocating or indexing.
2. **Paths**: keep file access inside the configured root; reject absolute paths, traversal segments and unexpected symlink escapes.
3. **Parsers**: treat every external field as hostile; check arithmetic overflow and integer conversions.
4. **Processes and shell**: prefer argument arrays over shell strings; never interpolate untrusted input into commands.
5. **Secrets and logs**: do not print credentials, tokens or private paths; redact sensitive values in diagnostics.
6. **Dependencies**: keep lockfiles reproducible and review new crates for necessity and maintenance.
7. **Artifacts**: keep private corpora, captures and generated dumps out of tracked content.

## Workflow

- Add a failing boundary test for each confirmed flaw.
- Prefer validation at the parser boundary with typed results over scattered checks.
- Run the repository security and dependency checks, and report anything not verified.
