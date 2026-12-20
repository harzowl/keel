#!/usr/bin/env sh
set -eu

root=$(git rev-parse --show-toplevel)
exec "$root/{{REPO_KIT_PATH}}/helpers/shell/check-rust.sh" "$@"
