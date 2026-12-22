# rust-workspace preset

Preset for a workspace with Rust, Python and C/C++ tooling, shell helpers and an optional Nix dev shell.

Bootstrap detects languages from the repository's tracked and untracked non-ignored files, then renders the dev shell from that result. It adds:

- `tools/format.sh` and `tools/check.sh` wrappers that call the shared helpers;
- `.githooks/pre-commit` and `.githooks/pre-push`, including the blocking repo-kit pin check and the shared pre-push test runner;
- PR workflow callers for format, lint, tests and title validation plus the weekly outdated-pin and label-reconciliation callers;
- project OpenCode configuration that exposes the shared `skills/` directory, remote documentation MCP servers and local MCP servers whose commands exist during bootstrap;
- generic issue templates, formatter and editor configuration;
- a development shell with ruff, shellcheck and typos for shared static checks.

Language-specific files are added only when their markers are present:

- Rust (`Cargo.toml`): the Rust toolchain pin, strict `deny.toml`, `.cargo/config.toml` `xtask` alias and Linux GNU packed relative relocation and mold linker flags, `cargo-nextest`, `cargo-machete`, `cargo-llvm-cov` and `cargo-mutants` in the dev shell, starter `xtask` crate, expanded `tools/check-rust.sh` verification pipeline and the tests workflow. Add the workspace lint and Cargo profile blocks from `rules/rust/workspace.md` to the workspace `Cargo.toml`;
- Python: Python package tooling in the dev shell;
- C/C++: the C/C++ compiler, plus `cmake`, `gnumake` or `meson` and `ninja` when their build files exist.

The tests workflow is omitted for C/C++ and Python until the repository has a test command, because guessing one would document behaviour that does not exist.

Bootstrap records the preset, detected languages, generated files and local hook paths in `.repo-kit.toml`; generated files are handed over to repository ownership after creation. Preset wrappers such as `tools/check.sh`, `tools/format.sh`, `tools/check-rust.sh` and hooks are thin shims over `docs/repo-kit/helpers/...`; repository-specific steps belong in `.repo-kit/checks.d/*.sh` or the manifest configuration; optional custom pre-push tests belong in `.repo-kit/tests.d/*.sh`. Shared executable logic stays in the pinned submodule; `repo-kit update` advances the pin, updates reusable workflow refs and refreshes the managed `AGENTS.md` block. Legacy manifests may still list managed files for sync, but new bootstraps do not copy synchronized templates into the consumer.
