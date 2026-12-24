#!/usr/bin/env sh
set -eu

if [ -z "${IN_NIX_SHELL:-}" ] && [ -z "${KEEL_IN_NIX:-}" ] &&
    command -v nix >/dev/null 2>&1 && [ -f flake.nix ]; then
    export KEEL_IN_NIX=1
    exec nix --extra-experimental-features 'nix-command flakes' develop --command "$0" "$@"
fi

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

root=$(git rev-parse --show-toplevel)
cd "$root"

path=docs/keel
if [ -f .keel.toml ]; then
    configured=$(sed -n 's/^submodule_path *= *"\([^"]*\)".*/\1/p' .keel.toml | head -n 1)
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

has_feature() {
    case " $features " in
        *" $1 "*) return 0 ;;
        *) return 1 ;;
    esac
}

features=$(python3 "$path/bin/keel" features)

python_files=$(matching_files '\.py$')
shell_files=$(matching_files '(^|/)\.githooks/|(^|/)helpers/shell/|\.sh$')

python3 "$path/helpers/python/hygiene.py" --config hygiene.toml

if has_feature python && [ -n "$python_files" ]; then
    # shellcheck disable=SC2086
    ruff check $python_files
fi

if has_feature shell && [ -n "$shell_files" ]; then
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

if has_feature c; then
    python3 "$path/helpers/cpp/statement_spacing.py" --root .
    python3 "$path/helpers/cpp/documentation.py" --root .
    python3 "$path/helpers/cpp/style_check.py" --root .
fi

if [ "$staged" -eq 1 ]; then
    python3 "$path/helpers/python/markdown_style.py" --root . --staged
else
    python3 "$path/helpers/python/markdown_style.py" --root . --changed
fi

if has_feature rust; then
    if [ -x tools/check-rust.sh ]; then
        if [ "$staged" -eq 1 ]; then
            tools/check-rust.sh --staged
        else
            tools/check-rust.sh
        fi
    elif [ -x "$path/helpers/shell/check-rust.sh" ]; then
        if [ "$staged" -eq 1 ]; then
            "$path/helpers/shell/check-rust.sh" --staged
        else
            "$path/helpers/shell/check-rust.sh"
        fi
    fi
fi

for hook in .keel/checks.d/*.sh; do
    [ -f "$hook" ] || continue

    if [ -x "$hook" ]; then
        "$hook" "$@"
    else
        sh "$hook" "$@"
    fi
done
