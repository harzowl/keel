#!/usr/bin/env sh
set -eu

staged=0

while [ "$#" -gt 0 ]; do
    case "$1" in
        --staged)
            staged=1
            shift
            ;;
        *)
            break
            ;;
    esac
done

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

if [ "$staged" -eq 1 ]; then
    "$path/helpers/shell/format.sh" --check --staged
    files=$(git diff --cached --name-only --diff-filter=ACMR)
else
    "$path/helpers/shell/format.sh" --check
    files=$(git ls-files)
fi

matching_files() {
    printf '%s\n' "$files" | grep -E "$1" || true
}

python_files=$(matching_files '\.py$')
shell_files=$(matching_files '(^|/)\.githooks/|(^|/)helpers/shell/|\.sh$')

python3 "$path/helpers/python/hygiene.py" --config hygiene.toml

if [ -n "$python_files" ]; then
    # shellcheck disable=SC2086
    ruff check $python_files
fi

if [ -n "$shell_files" ]; then
    # shellcheck disable=SC2086
    shellcheck $shell_files
fi

if [ "$staged" -eq 1 ]; then
    if [ -n "$files" ]; then
        # shellcheck disable=SC2086
        typos $files
    fi
else
    typos
fi

python3 "$path/helpers/cpp/statement_spacing.py" --root .
python3 "$path/helpers/cpp/documentation.py" --root .
python3 "$path/helpers/cpp/style_check.py" --root .

if [ -x tools/check-rust.sh ]; then
    if [ "$staged" -eq 1 ]; then
        tools/check-rust.sh --staged
    else
        tools/check-rust.sh
    fi
fi

for hook in .repo-kit/checks.d/*.sh; do
    [ -f "$hook" ] || continue

    if [ -x "$hook" ]; then
        "$hook" "$@"
    else
        sh "$hook" "$@"
    fi
done
