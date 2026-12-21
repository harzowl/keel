# Rust workspace checks

## Baseline `Cargo.toml`

Every workspace's root `Cargo.toml` includes these lint and profile blocks, and every workspace crate sets `[lints] workspace = true`:

```toml
[workspace.lints.rust]
unsafe_code = "deny"
missing_docs = "deny"

[workspace.lints.rustdoc]
broken_intra_doc_links = "deny"
private_intra_doc_links = "deny"
unescaped_backticks = "deny"

[workspace.lints.clippy]
all = "deny"
dbg_macro = "deny"
todo = "deny"
unwrap_used = "deny"

[profile.dev]
opt-level = 2
debug = "line-tables-only"
debug-assertions = false
overflow-checks = false

[profile.dev.package."*"]
opt-level = 3

[profile.release]
codegen-units = 1
lto = "thin"
panic = "abort"
strip = "symbols"
```

## Workspace checks

- The shared repository checks enable the mechanical function ownership rules from `rules/rust/function-ownership.md` by default through `check_function_ownership`; use narrow reviewed `ownership_exempt_prefixes` or an explicit temporary baseline during rollout instead of adding local scanners.
- The shared repository checks enforce the builder and explicit-default rules from [style](style.md#rust-style) by default (`check_builders = true`); use narrow reviewed `builder_exempt_prefixes` instead of disabling the check or adding local scanners.
- Run the shared repository check from a root `xtask` crate when the workspace needs project-local checks, generated-reference checks or multiple source roots. Keep project-local API rules there and delegate shared source, documentation and scalability rules to `repo-kit-checks`.
- Add `.cargo/config.toml` with an `xtask` alias for `cargo run --package xtask --` when the workspace uses an `xtask` runner.
- On Linux GNU targets, configure packed relative relocations in `.cargo/config.toml` with `rustflags = ["-C", "link-arg=-Wl,-z,pack-relative-relocs"]` under `cfg(all(target_os = "linux", target_env = "gnu"))`. Document the minimum glibc and binutils requirement; do not enable it for musl or non-GNU targets.
- Commit a `deny.toml` policy that denies wildcards and unknown registries or git sources, tracks advisories explicitly, and allows only licenses compatible with the repository license. Do not rely on per-developer cargo-deny defaults.
- The normal verification pipeline runs formatting, the shared or `xtask` checks, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo deny check`, workspace tests and `cargo test --workspace --doc`. `tools/check.sh` runs the same commands as CI so a local pass is meaningful.
- CI lint callers install `cargo-deny` when the check command runs `cargo deny check`; keep local and CI tool versions aligned.
- Generated reference files are checked with a stale check in `xtask check` or the shared repository check, not by hand-editing the generated file.
