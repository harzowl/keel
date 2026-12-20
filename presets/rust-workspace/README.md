# rust-workspace preset

Preset for a workspace with Rust, Python and C/C++ tooling, shell helpers and an optional Nix dev shell.

Bootstrap detects languages from the repository's tracked and untracked non-ignored files, then renders the dev shell from that result. It adds:

- `tools/format.sh` and `tools/check.sh` wrappers that call the shared helpers;
- `.githooks/pre-commit` and `.githooks/pre-push`, including the blocking repo-kit pin check;
- PR workflow callers for format, lint, tests and title validation plus the weekly outdated-pin and label-reconciliation callers;
- generic issue templates, formatter and editor configuration.

Language-specific files are added only when their markers are present:

- Rust (`Cargo.toml`): the Rust toolchain pin, strict `deny.toml`, `.cargo/config.toml` `xtask` alias and Linux GNU packed relative relocation flag, starter `xtask` crate, expanded `tools/check-rust.sh` verification pipeline and the tests workflow. Add the workspace lint and Cargo profile blocks from `rules/rust/workspace.md` to the workspace `Cargo.toml`;
- Python: the `ruff` formatter;
- C/C++: the C/C++ compiler, plus `cmake`, `gnumake` or `meson` and `ninja` when their build files exist.

The tests workflow is omitted for C/C++ and Python until the repository has a test command, because guessing one would document behaviour that does not exist. Templates are copied only when the target path does not already exist. Existing files are never overwritten. The managed block in `AGENTS.md` is replaced on re-runs.
