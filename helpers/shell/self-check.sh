#!/usr/bin/env sh
set -eu

root=$(git rev-parse --show-toplevel)
cd "$root"

helpers/shell/format.sh --check
python3 helpers/python/hygiene.py --config hygiene.toml
python3 helpers/python/artifact_policy.py --root . --config artifact_policy.toml
python3 helpers/python/repo_labels.py validate-config --config .github/labels.toml
python3 helpers/python/statement_spacing.py --root .
python3 helpers/python/directory_layout.py --root . --config directory_layout.toml
python3 helpers/cpp/statement_spacing.py --root .
python3 helpers/cpp/documentation.py --root .
python3 helpers/cpp/style_check.py --root .
python3 -m unittest discover -s helpers/python/tests
python3 -m unittest discover -s helpers/cpp/tests
python3 -m unittest discover -s bootstrap/tests

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/xtask-checks}"
rust_manifest=helpers/rust/xtask-checks/Cargo.toml
config_manifest=helpers/rust/repo-tools/Cargo.toml
derive_manifest=helpers/rust/repo-tools-derive/Cargo.toml

cargo fmt --manifest-path "$rust_manifest" -- --check
cargo fmt --manifest-path "$config_manifest" -- --check
cargo fmt --manifest-path "$derive_manifest" -- --check
cargo test --manifest-path "$rust_manifest"
cargo test --manifest-path "$config_manifest"
cargo clippy --manifest-path "$rust_manifest" --all-targets -- -D warnings
cargo clippy --manifest-path "$config_manifest" --all-targets -- -D warnings
cargo clippy --manifest-path "$derive_manifest" --all-targets -- -D warnings
# Repo-kit helper metadata records are reviewed boundary records; inline reasons
# stay local and this invocation deliberately raises the shared exemption cap.
cargo run --quiet --manifest-path "$rust_manifest" -- check \
    --root helpers/rust/xtask-checks/src \
    --root helpers/rust/repo-tools/src \
    --root helpers/rust/repo-tools-derive/src \
    --max-struct-exemptions 30
