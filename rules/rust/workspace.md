# Rust workspace checks

## Baseline `Cargo.toml`

Every workspace's root `Cargo.toml` includes these lint and profile blocks, and every non-exempt workspace crate sets `[lints] workspace = true`:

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

## Enforced workspace checks

`keel-checks` enables workspace manifest and source checks by default through `config.workspace` (`[workspace]` in `xtask.toml`). The root defaults to `.` and checks skip cleanly when that directory has no workspace `Cargo.toml`. `check = false` or `--no-workspace` disables the workspace pass. The lint and profile baseline above is a shared constant in the check, not consumer configuration; names, paths, dependency patterns, license metadata and exemptions are consumer policy:

```toml
[workspace]
root = "."
check = true
check_test_sources = true

[workspace.package]
package_name_prefixes = ["your-family"]
facade_package = "your-family"
facade_path = "crates/your-family"
crate_root = "crates"
application_root = "apps"
exempt_packages = ["xtask"]

[[workspace.dependencies.rules]]
source_path_prefixes = ["apps"]
dependency_kinds = ["normal", "build"]
target_origin = "workspace"
target_patterns = ["your-family"]
action = "allow"

[[workspace.dependencies.restricted_dependencies]]
crate_patterns = ["bevy", "wgpu"]
allowed_paths = ["crates/your-render"]

[workspace.baseline]
expected_license = "MIT"
license_file = "LICENSE"
required_inherited_fields = ["version", "edition", "rust-version", "license", "repository"]

[workspace.facade]
packages = ["your-family"]
check_reexports = true
require_reexports = true
```

- **Package policy** (`workspace.package`): non-exempt packages must start with a configured `package_name_prefixes` entry, live under `crate_root` or `application_root` when configured, and the configured `facade_package` must exist at `facade_path` under `crate_root`. `exempt_packages` covers reviewed tools such as dev-only `xtask` packages and skips package layout, naming, lint-inheritance and metadata checks. The check is mechanical; naming a package or choosing a facade boundary remains review.
- **Dependency policy** (`workspace.dependencies.rules`): rules select source packages by name prefix or path (`source_path_prefixes`), dependency table kinds (`dependency_kinds`: `normal`, `build`, `dev`; empty means all), and target origin (`target_origin`: `workspace`, `external`, `any`; defaults to `any`). `target_patterns` match exact package or crate names and prefixes when ending in `*`; `target_path_prefixes` match workspace package paths. `action = "allow"` rejects selected edges matching none of the rule's targets, and `action = "forbid"` rejects selected edges matching a target. Renamed dependencies and path dependencies are resolved to their real workspace package or external crate before matching, and `check_dev_dependencies = false` omits dev tables from manifest scans. The check enforces the configured graph; whether new edges fit the architecture beyond these rules remains review.
- **Restricted dependency ownership** (`workspace.dependencies.restricted_dependencies`): each rule lists external crate `crate_patterns` by name or normalized prefix and the workspace package `allowed_paths` permitted to declare or import them. Every package manifest dependency table is inspected, including target-specific tables and dev-dependencies by default, and Rust source imports are checked through `use` trees, path roots, and `extern crate` items across `src`, tests, benches, examples and `build.rs`. Renamed dependencies map their source aliases back to the restricted crate. Tests and `#[cfg(test)]` items are included unless `check_test_sources = false`; dev-dependencies are included unless `check_dev_dependencies = false`. The check does not replace cargo-deny or review of transitive dependency provenance.
- **Non-empty crates**: every workspace package needs production content in its source tree after ignoring crate attributes, docs, comments, empty external or inline module declarations, test directories and `#[cfg(test)]` items. A facade containing `pub use` re-exports counts as content. The check proves only that production items exist; whether new code is substantive remains manual review.
- **Baseline and inheritance** (`workspace.baseline`): the shared lint and profile values above must match exactly, every non-exempt package sets `[lints] workspace = true`, `expected_license` checks workspace and package license values, `license_file` checks that the configured license file exists at the workspace root, and `required_inherited_fields` requires `[workspace.package]` definitions plus `field.workspace = true` inheritance on every non-exempt package. License compatibility and copyright ownership stay with cargo-deny and review.
- **Re-export-only facade** (`workspace.facade`): when `check_reexports = true`, configured `packages` may contain only attributes, documentation, module declarations and `pub use` re-exports; functions, types, traits, impls, constants, macros, private `use` items and other logic fail. When `require_reexports = true`, every normal workspace dependency is re-exported. Facade API design and whether every re-export is intentional remain review.

Each check is independent and reports the offending manifest or source as `path:line: message`; manifest findings use line 1.

## Other workspace requirements

- The shared repository checks enable the mechanical function ownership rules from `rules/rust/function-ownership.md` by default through `check_function_ownership`; use narrow reviewed `ownership_exempt_prefixes` or an explicit temporary baseline during rollout instead of adding local scanners.
- The shared repository checks enforce the bon builder declaration and call-site rules from [style](style.md#rust-style) by default (`check_builders = true`), including required `#[builder(start_fn = new)]` inputs, direct literal rejection, empty builder chains, derived `Default` rejection and explicit defaults; use narrow reviewed `builder_exempt_prefixes` instead of disabling the check or adding local scanners.
- Run the shared repository check from a root `xtask` crate when the workspace needs project-local checks, generated-reference checks or multiple source roots. Keep project-local API rules there and delegate shared source, documentation and scalability rules to `keel-checks`.
- Add `.cargo/config.toml` with an `xtask` alias for `cargo run --package xtask --` when the workspace uses an `xtask` runner.
- On Linux GNU targets, configure packed relative relocations and the mold linker in `.cargo/config.toml` under `cfg(all(target_os = "linux", target_env = "gnu"))`, using `rustflags = ["-C", "link-arg=-Wl,-z,pack-relative-relocs", "-C", "link-arg=-fuse-ld=mold"]`. Keep `mold` in the development shell. Document the minimum glibc and binutils requirement; do not enable these flags for musl or non-GNU targets.
- Commit a `deny.toml` policy that denies wildcards and unknown registries or git sources, tracks advisories explicitly, and allows only licenses compatible with the repository license. Do not rely on per-developer cargo-deny defaults.
- The verification pipeline splits fast and full checks. The pre-commit hook formats staged files and runs `tools/check.sh --staged`: staged source-file checks plus the shared or `xtask` checks and local hooks, without compile-heavy workspace verification. The pre-push hook runs full `tools/check.sh` — formatting, Python lint, shellcheck, typos, the shared or `xtask` checks, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo deny check` and `cargo machete` — and then `helpers/shell/test.sh`, which runs workspace tests with `cargo nextest` when available and `cargo test --workspace --doc`, plus any `.keel/tests.d/*.sh` hooks. CI runs the full lint and test commands in separate workflows.
- CI lint callers install `cargo-deny` when the check command runs `cargo deny check` and `cargo-machete` when it runs `cargo machete`; keep local and CI tool versions aligned.
- Generated reference files are checked with a stale check in `xtask check` or the shared repository check, not by hand-editing the generated file.
- Manual review covers package family and facade naming decisions, architecture boundaries beyond configured dependency rules, whether a package holds substantive production logic, whether every external dependency belongs to an allowed owner, license compatibility, exemption and baseline justification, and maintainer acceptance of gameplay or runtime behavior.
