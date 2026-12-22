#!/usr/bin/env sh
set -eu

if [ -z "${IN_NIX_SHELL:-}" ] && [ -z "${REPO_KIT_IN_NIX:-}" ] &&
    command -v nix >/dev/null 2>&1 && [ -f flake.nix ]; then
    export REPO_KIT_IN_NIX=1
    exec nix --extra-experimental-features 'nix-command flakes' develop --command "$0" "$@"
fi

root=$(git rev-parse --show-toplevel)
cd "$root"

if [ -f Cargo.toml ] && grep -q '^\[workspace\]' Cargo.toml; then
    if command -v cargo-nextest >/dev/null 2>&1; then
        cargo nextest run --workspace
    else
        cargo test --workspace
    fi
    cargo test --workspace --doc
fi

for hook in .repo-kit/tests.d/*.sh; do
    [ -f "$hook" ] || continue

    if [ -x "$hook" ]; then
        "$hook" "$@"
    else
        sh "$hook" "$@"
    fi
done
