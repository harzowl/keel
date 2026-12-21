# Rust module layout

- Follow the shared [directory layout](../general/layout.md) rule for grouping files by subsystem and splitting flat directories or numbered chunks.

- Group related source files into a subdirectory or module when they form a family or subsystem. For example, put a family of `precipitation*.rs` files and their shader under a `precipitation/` module instead of beside unrelated modules. Audit the whole crate when organizing so related families are grouped consistently, not just one prefix.
- Modules that exist only for tests must live under a `tests/` subdirectory: use `src/tests/mod.rs`, never `src/tests.rs` or a sibling `tests.rs`, and extract inline `#[cfg(test)] mod tests` blocks into a `tests/` module file. Test support helpers follow the same rule.
- Tests under a `tests/` path are test support and are exempt from production documentation and scalability checks.
- Workspace crate and application layout, facade placement, non-empty crate content and re-export-only facade contents are enforced mechanically through the workspace checks in [workspace](workspace.md#enforced-workspace-checks); choose the crate and application roots in `xtask.toml` rather than encoding them in local scanners.
