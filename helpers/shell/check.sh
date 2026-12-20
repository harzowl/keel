#!/usr/bin/env sh
set -eu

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

"$path/helpers/shell/agent-reminder.sh"
