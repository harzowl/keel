#!/usr/bin/env sh
set -eu

check=0
staged=0

for argument in "$@"; do
    case "$argument" in
        --check) check=1 ;;
        --staged) staged=1 ;;
        *)
            echo "usage: format.sh [--check] [--staged]" >&2
            exit 2
            ;;
    esac
done

root=$(git rev-parse --show-toplevel)
cd "$root"

if [ "$staged" -eq 1 ]; then
    files=$(git diff --cached --name-only --diff-filter=ACMR)
else
    files=$(git ls-files)
fi

matching_files() {
    printf '%s\n' "$files" | grep -E "$1" || true
}

rust_files=$(matching_files '\.rs$')
toml_files=$(matching_files '\.toml$')
nix_files=$(matching_files '\.nix$')
shell_files=$(matching_files '(^|/)\.githooks/|(^|/)helpers/shell/|\.sh$')
python_files=$(matching_files '\.py$')
prettier_files=$(matching_files '\.(md|yml|yaml|json)$')

if [ -f Cargo.toml ] && [ -n "$rust_files" ]; then
    if [ "$staged" -eq 0 ]; then
        if [ "$check" -eq 1 ]; then
            cargo fmt --all -- --check
        else
            cargo fmt --all
        fi
    else
        edition=$(sed -n 's/^edition *= *"\([0-9][0-9]*\)".*/\1/p' Cargo.toml | head -n 1)

        for file in $rust_files; do
            if [ "$check" -eq 1 ]; then
                rustfmt --edition "${edition:-2021}" --config skip_children=true --check "$file"
            else
                rustfmt --edition "${edition:-2021}" --config skip_children=true "$file"
            fi
        done
    fi
fi

if [ -f taplo.toml ]; then
    if [ "$staged" -eq 1 ]; then
        if [ -n "$toml_files" ]; then
            if [ "$check" -eq 1 ]; then
                # shellcheck disable=SC2086
                taplo fmt --check $toml_files
            else
                # shellcheck disable=SC2086
                taplo fmt $toml_files
            fi
        fi
    elif [ "$check" -eq 1 ]; then
        taplo fmt --check
    else
        taplo fmt
    fi
fi

if [ -n "$nix_files" ]; then
    if [ "$check" -eq 1 ]; then
        # shellcheck disable=SC2086
        nixfmt --check $nix_files
    else
        # shellcheck disable=SC2086
        nixfmt $nix_files
    fi
fi

if [ -n "$shell_files" ]; then
    if [ "$check" -eq 1 ]; then
        # shellcheck disable=SC2086
        shfmt -d -i 4 -ci $shell_files
    else
        # shellcheck disable=SC2086
        shfmt -w -i 4 -ci $shell_files
    fi
fi

if [ -n "$python_files" ]; then
    if [ "$check" -eq 1 ]; then
        # shellcheck disable=SC2086
        ruff format --check $python_files
    else
        # shellcheck disable=SC2086
        ruff format $python_files
    fi
fi

if [ -n "$prettier_files" ]; then
    if [ "$check" -eq 1 ]; then
        # shellcheck disable=SC2086
        prettier --check $prettier_files
    else
        # shellcheck disable=SC2086
        prettier --write $prettier_files
    fi
fi
