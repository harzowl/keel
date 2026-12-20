#!/usr/bin/env sh
set -eu

root=$(git rev-parse --show-toplevel)
cd "$root"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/repo-kit-checks}"

if [ -f xtask/Cargo.toml ]; then
    cargo run --quiet --manifest-path xtask/Cargo.toml -- check
    cargo clippy --manifest-path xtask/Cargo.toml --all-targets -- -D warnings
else
    cargo run --quiet --manifest-path docs/repo-kit/helpers/rust/xtask-checks/Cargo.toml -- check --root src
fi

cargo clippy --workspace --all-targets -- -D warnings
if [ -f deny.toml ] && command -v cargo-deny >/dev/null 2>&1; then
    cargo deny check
fi
cargo test --workspace --doc
