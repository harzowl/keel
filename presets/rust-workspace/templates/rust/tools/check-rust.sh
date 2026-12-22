#!/usr/bin/env sh
set -eu

root=$(git rev-parse --show-toplevel)
exec "$root/{{KEEL_PATH}}/helpers/shell/check-rust.sh" "$@"
