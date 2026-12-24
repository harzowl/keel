#!/usr/bin/env sh
set -eu

root=$(git rev-parse --show-toplevel)
cd "$root"

helpers/shell/format.sh --check
python3 helpers/python/hygiene.py --config hygiene.toml
python3 helpers/python/artifact_policy.py --root . --config artifact_policy.toml
python3 helpers/python/repo_labels.py validate-config --config .github/labels.toml

python_files=$(git ls-files '*.py')

if [ -n "$python_files" ]; then
    # shellcheck disable=SC2086
    ruff check $python_files
fi

shell_files=$(git ls-files '*.sh' '.githooks/*' 'helpers/shell/*' 'helpers/shell/hooks/*')

if [ -n "$shell_files" ]; then
    # shellcheck disable=SC2086
    shellcheck $shell_files
fi

typos

python3 helpers/python/statement_spacing.py --root .
python3 helpers/cpp/statement_spacing.py --root .
python3 helpers/cpp/documentation.py --root .
python3 helpers/cpp/style_check.py --root .
python3 helpers/python/markdown_style.py --root . --changed
python3 -m unittest discover -s helpers/python/tests
python3 -m unittest discover -s helpers/cpp/tests
python3 -m unittest discover -s bootstrap/tests

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
rust_manifest=helpers/rust/xtask-checks/Cargo.toml
config_manifest=helpers/rust/keel-tools/Cargo.toml
derive_manifest=helpers/rust/keel-tools-derive/Cargo.toml

cargo fmt --manifest-path "$rust_manifest" -- --check
cargo fmt --manifest-path "$config_manifest" -- --check
cargo fmt --manifest-path "$derive_manifest" -- --check
cargo test --manifest-path "$rust_manifest"
cargo test --manifest-path "$config_manifest"
cargo clippy --manifest-path "$rust_manifest" --all-targets -- -D warnings
cargo clippy --manifest-path "$config_manifest" --all-targets -- -D warnings
cargo clippy --manifest-path "$derive_manifest" --all-targets -- -D warnings
cargo machete helpers/rust/keel-tools helpers/rust/keel-tools-derive helpers/rust/xtask-checks
cargo run --quiet --manifest-path "$rust_manifest" -- check \
    --root helpers/rust/xtask-checks/src \
    --root helpers/rust/keel-tools/src \
    --root helpers/rust/keel-tools-derive/src \
    --cli-args-exempt helpers/rust/keel-tools/src/config \
    --layout-root helpers \
    --layout-root bootstrap \
    --layout-root ci
