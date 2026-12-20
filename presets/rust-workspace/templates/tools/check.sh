#!/usr/bin/env sh
set -eu

root=$(git rev-parse --show-toplevel)
cd "$root"

tools/format.sh --check
python3 docs/repo-kit/helpers/python/hygiene.py --config hygiene.toml
python3 docs/repo-kit/helpers/cpp/statement_spacing.py --root .
python3 docs/repo-kit/helpers/cpp/documentation.py --root .
python3 docs/repo-kit/helpers/cpp/style_check.py --root .

if [ -x tools/check-rust.sh ]; then
    tools/check-rust.sh
fi

docs/repo-kit/helpers/shell/agent-reminder.sh
