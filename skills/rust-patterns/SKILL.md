---
name: Rust Patterns
description: Idiomatic Rust ownership, APIs, errors, traits and module boundaries for writing or reviewing Rust code.
---

# Rust Patterns

Use this skill when writing or reviewing Rust code, especially when ownership, public APIs, error handling or module boundaries are in question.

## Workflow

1. Read `../../rules/rust/style.md`, `../../rules/rust/workspace.md` and any local ADRs for the area.
2. Keep ownership explicit: borrow when data is only read, take ownership only when storing or consuming, and prefer slices or references in function inputs.
3. Make invalid states hard to represent with enums and typed records; avoid stringly typed business state or loose primitive bags.
4. Keep public surfaces small. Put behavior behind its owning type and keep module internals private unless another crate needs them.
5. Propagate errors with `Result`; add context at the boundary where the operation is understood. Avoid `unwrap()` and `expect()` in production paths.
6. Keep `unsafe` out of the codebase; when it is unavoidable, isolate it and document the invariant in the same file.
7. Check builder and configuration shapes against the repository rules instead of adding ad hoc constructors or conditional builder call chains.

## Review checklist

- Borrowing and lifetimes are driven by the data flow, not by cloning to silence the compiler.
- New public types and functions follow the naming, ownership and struct-budget rules.
- Error paths name what failed and preserve the lower-level cause.
- Workspace dependency direction and restricted dependency ownership still hold.
