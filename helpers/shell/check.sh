#!/usr/bin/env sh
set -eu

if [ -z "${IN_NIX_SHELL:-}" ] && [ -z "${REPO_KIT_IN_NIX:-}" ] &&
    command -v nix >/dev/null 2>&1 && [ -f flake.nix ]; then
    export REPO_KIT_IN_NIX=1
    exec nix --extra-experimental-features 'nix-command flakes' develop --command "$0" "$@"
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

"$path/helpers/shell/format.sh" --check
python3 "$path/helpers/python/hygiene.py" --config hygiene.toml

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

python3 "$path/helpers/cpp/statement_spacing.py" --root .
python3 "$path/helpers/cpp/documentation.py" --root .
python3 "$path/helpers/cpp/style_check.py" --root .

if [ -x tools/check-rust.sh ]; then
    tools/check-rust.sh
fi

for hook in .repo-kit/checks.d/*.sh; do
    [ -f "$hook" ] || continue

    if [ -x "$hook" ]; then
        "$hook" "$@"
    else
        sh "$hook" "$@"
    fi
done
