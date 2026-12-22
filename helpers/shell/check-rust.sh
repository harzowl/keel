#!/usr/bin/env sh
set -eu

if [ -z "${IN_NIX_SHELL:-}" ] && [ -z "${REPO_KIT_IN_NIX:-}" ] &&
    command -v nix >/dev/null 2>&1 && [ -f flake.nix ]; then
    export REPO_KIT_IN_NIX=1
    exec nix --extra-experimental-features 'nix-command flakes' develop --command "$0" "$@"
fi

staged=0

if [ "${1:-}" = "--staged" ]; then
    staged=1
    shift
fi

root=$(git rev-parse --show-toplevel)
cd "$root"

path=docs/repo-kit
if [ -f .repo-kit.toml ]; then
    configured=$(sed -n 's/^submodule_path *= *"\([^"]*\)".*/\1/p' .repo-kit.toml | head -n 1)
    if [ -n "$configured" ]; then
        path=$configured
    fi
fi

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"

if [ -f xtask/Cargo.toml ]; then
    cargo run --quiet --manifest-path xtask/Cargo.toml -- check
    if [ "$staged" -eq 0 ]; then
        cargo clippy --manifest-path xtask/Cargo.toml --all-targets -- -D warnings
    fi
else
    cargo run --quiet --manifest-path "$path/helpers/rust/xtask-checks/Cargo.toml" -- check --root src
fi

if [ "$staged" -eq 0 ]; then
    cargo clippy --workspace --all-targets -- -D warnings
    if [ -f deny.toml ] && command -v cargo-deny >/dev/null 2>&1; then
        cargo deny check
    fi
    if [ -f Cargo.toml ] && command -v cargo-machete >/dev/null 2>&1; then
        cargo machete
    fi
fi
